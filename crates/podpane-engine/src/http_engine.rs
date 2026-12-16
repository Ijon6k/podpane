use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use async_trait::async_trait;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Body as _;
use hyper::client::conn::http1::SendRequest;
use hyper::{Method, Request, StatusCode};
use hyper_util::rt::TokioIo;
use podpane_core::model::{
    AttachedEndpoint, ContainerId, ContainerInspect, ContainerMetricsSample, ContainerState,
    ContainerSummary, DiskUsageCategory, EngineEvent, EventSeverity, ImageId, ImageInspect,
    ImageLayer, ImageSummary, IpamConfig, MountSpec, NetworkDriver, NetworkId, NetworkSummary,
    PortBinding, ProcessEntry, PruneDryRunPlan, RuntimeKind, StorageBreakdown, VolumeSummary,
    WritableDiffEntry, WritableDiffKind,
};
use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;

use crate::client::{
    ContainerEngine, CreateNetworkSpec, EngineHostInfo, LogOptions, PingInfo, RawContainerStat,
};
use crate::error::EngineError;
use crate::transport::StreamConnector;

#[derive(Clone)]
pub struct HttpEngineClient<C: StreamConnector> {
    connector: C,
    runtime_hint: RuntimeKind,
    pooled_sender: Arc<AsyncMutex<Option<SendRequest<Full<Bytes>>>>>,
}

impl<C: StreamConnector> std::fmt::Debug for HttpEngineClient<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpEngineClient")
            .field("connector", &self.connector)
            .field("runtime_hint", &self.runtime_hint)
            .finish_non_exhaustive()
    }
}

impl<C: StreamConnector> HttpEngineClient<C> {
    pub fn new(connector: C, runtime_hint: RuntimeKind) -> Self {
        Self {
            connector,
            runtime_hint,
            pooled_sender: Arc::new(AsyncMutex::new(None)),
        }
    }

    pub fn connector(&self) -> &C {
        &self.connector
    }

    fn build_request(
        method: &Method,
        path: &str,
        body: Option<Bytes>,
    ) -> Result<Request<Full<Bytes>>, EngineError> {
        let full_body = Full::new(body.unwrap_or_default());
        let mut req_builder = Request::builder()
            .method(method.clone())
            .uri(path)
            .header("Host", "localhost");

        if path.contains("create") || !full_body.is_end_stream() {
            req_builder = req_builder.header("Content-Type", "application/json");
        }

        req_builder
            .body(full_body)
            .map_err(|e| EngineError::InvalidInput(format!("failed to build HTTP request: {e}")))
    }

    pub(crate) async fn send_request(
        &self,
        method: Method,
        path: &str,
        body: Option<Bytes>,
    ) -> Result<(StatusCode, BTreeMap<String, String>, Bytes), EngineError> {
        let mut guard = self.pooled_sender.lock().await;
        let mut last_err: Option<EngineError> = None;

        for attempt in 0..2 {
            let mut sender = if let Some(mut existing) = guard.take()
                && existing.ready().await.is_ok()
            {
                existing
            } else {
                let stream = self.connector.connect().await?;
                let io = TokioIo::new(stream);
                let (mut new_sender, conn) = hyper::client::conn::http1::handshake(io)
                    .await
                    .map_err(|e| EngineError::Transport(format!("HTTP handshake failed: {e}")))?;

                tokio::spawn(async move {
                    let _ = conn.await;
                });

                if let Err(e) = new_sender.ready().await {
                    last_err = Some(EngineError::Transport(format!(
                        "HTTP connection closed before ready: {e}"
                    )));
                    continue;
                }
                new_sender
            };

            let req = Self::build_request(&method, path, body.clone())?;
            match sender.send_request(req).await {
                Ok(resp) => {
                    let status = resp.status();
                    let mut headers = BTreeMap::new();
                    for (name, value) in resp.headers() {
                        if let Ok(val) = value.to_str() {
                            headers.insert(name.as_str().to_ascii_lowercase(), val.to_string());
                        }
                    }

                    let collected = resp
                        .into_body()
                        .collect()
                        .await
                        .map_err(|e| {
                            EngineError::Transport(format!("failed to read HTTP body: {e}"))
                        })?
                        .to_bytes();

                    // Return keep-alive sender to pool when connection remains open.
                    let wants_close = headers
                        .get("connection")
                        .is_some_and(|v| v.eq_ignore_ascii_case("close"));
                    if !wants_close {
                        *guard = Some(sender);
                    }

                    if !status.is_success() {
                        let msg = extract_engine_error_message(&collected, status);
                        return Err(EngineError::Http {
                            status: status.as_u16(),
                            message: msg,
                        });
                    }

                    return Ok((status, headers, collected));
                }
                Err(err) => {
                    last_err = Some(EngineError::Transport(format!(
                        "HTTP request failed: {err}"
                    )));
                    if attempt == 0 && (err.is_closed() || err.is_incomplete_message()) {
                        continue;
                    }
                    break;
                }
            }
        }

        Err(last_err.unwrap_or_else(|| EngineError::Transport("HTTP request failed".to_string())))
    }

    pub(crate) async fn get_json(&self, path: &str) -> Result<Value, EngineError> {
        let (_, _, bytes) = self.send_request(Method::GET, path, None).await?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub(crate) async fn post_json_empty(&self, path: &str) -> Result<(), EngineError> {
        let _ = self.send_request(Method::POST, path, None).await?;
        Ok(())
    }

    pub(crate) async fn post_json_empty_allow_not_modified(
        &self,
        path: &str,
    ) -> Result<(), EngineError> {
        match self.send_request(Method::POST, path, None).await {
            Ok(_) => Ok(()),
            Err(EngineError::Http { status: 304, .. }) => Ok(()),
            Err(err) => Err(err),
        }
    }

    pub(crate) async fn post_json_body(
        &self,
        path: &str,
        payload: Value,
    ) -> Result<Value, EngineError> {
        let raw = Bytes::from(serde_json::to_vec(&payload)?);
        let (_, _, bytes) = self.send_request(Method::POST, path, Some(raw)).await?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }
}

#[async_trait]
impl<C: StreamConnector> ContainerEngine for HttpEngineClient<C> {
    async fn ping(&self) -> Result<PingInfo, EngineError> {
        let started = Instant::now();
        let (_, headers, _) = self.send_request(Method::GET, "/_ping", None).await?;
        let rtt_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);

        let server_header = headers.get("server").cloned();
        let libpod_header = headers.get("libpod-api-version").cloned();
        let api_version = headers
            .get("api-version")
            .cloned()
            .or(libpod_header.clone());

        let is_podman = libpod_header.is_some()
            || server_header
                .as_deref()
                .is_some_and(|s| s.to_ascii_lowercase().contains("libpod"));

        let runtime = if is_podman {
            match self.runtime_hint {
                RuntimeKind::PodmanRootful => RuntimeKind::PodmanRootful,
                _ => RuntimeKind::PodmanRootless,
            }
        } else {
            RuntimeKind::Docker
        };

        Ok(PingInfo {
            runtime,
            api_version,
            server_header,
            rtt_ms,
        })
    }

    async fn engine_info(&self) -> Result<EngineHostInfo, EngineError> {
        let value = self.get_json("/info").await?;
        Ok(parse_engine_host_info(&value))
    }

    async fn list_containers(&self, all: bool) -> Result<Vec<ContainerSummary>, EngineError> {
        let path = if all {
            "/containers/json?all=true"
        } else {
            "/containers/json?all=false"
        };
        let value = self.get_json(path).await?;
        let items = value.as_array().cloned().unwrap_or_default();
        Ok(items.iter().filter_map(parse_container_summary).collect())
    }

    async fn inspect_container(&self, id: &ContainerId) -> Result<ContainerInspect, EngineError> {
        let path = format!("/containers/{}/json", url_encode_segment(id.as_str()));
        let value = self.get_json(&path).await?;
        parse_container_inspect(&value, id)
    }

    async fn container_changes(
        &self,
        id: &ContainerId,
    ) -> Result<Vec<WritableDiffEntry>, EngineError> {
        let path = format!("/containers/{}/changes", url_encode_segment(id.as_str()));
        let value = self.get_json(&path).await?;
        let items = value.as_array().cloned().unwrap_or_default();
        Ok(items.iter().filter_map(parse_diff_entry).collect())
    }

    async fn start_container(&self, id: &ContainerId) -> Result<(), EngineError> {
        let path = format!("/containers/{}/start", url_encode_segment(id.as_str()));
        self.post_json_empty_allow_not_modified(&path).await
    }

    async fn stop_container(
        &self,
        id: &ContainerId,
        timeout_secs: Option<u32>,
    ) -> Result<(), EngineError> {
        let mut path = format!("/containers/{}/stop", url_encode_segment(id.as_str()));
        if let Some(secs) = timeout_secs {
            path.push_str(&format!("?t={secs}"));
        }
        self.post_json_empty_allow_not_modified(&path).await
    }

    async fn kill_container(&self, id: &ContainerId) -> Result<(), EngineError> {
        let path = format!("/containers/{}/kill", url_encode_segment(id.as_str()));
        self.post_json_empty(&path).await
    }

    async fn restart_container(&self, id: &ContainerId) -> Result<(), EngineError> {
        let path = format!("/containers/{}/restart", url_encode_segment(id.as_str()));
        self.post_json_empty(&path).await
    }

    async fn remove_container(
        &self,
        id: &ContainerId,
        force: bool,
        volumes: bool,
        depend: bool,
    ) -> Result<(), EngineError> {
        let encoded = url_encode_segment(id.as_str());
        if depend
            && matches!(
                self.runtime_hint,
                RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful
            )
        {
            let libpod_path = format!(
                "/v4.0.0/libpod/containers/{encoded}?force={force}&v={volumes}&depend=true"
            );
            match self.send_request(Method::DELETE, &libpod_path, None).await {
                Ok(_) => return Ok(()),
                Err(EngineError::Http { status: 404, .. }) => {}
                Err(err) => return Err(err),
            }
        }
        let mut path = format!("/containers/{encoded}?force={force}&v={volumes}");
        if depend {
            path.push_str("&depend=true");
        }
        let _ = self.send_request(Method::DELETE, &path, None).await?;
        Ok(())
    }

    async fn container_logs(
        &self,
        id: &ContainerId,
        opts: LogOptions,
    ) -> Result<Vec<String>, EngineError> {
        let path = format!(
            "/containers/{}/logs?stdout=true&stderr=true&tail={}&timestamps={}",
            url_encode_segment(id.as_str()),
            opts.tail,
            opts.timestamps
        );
        let (_, _, bytes) = self.send_request(Method::GET, &path, None).await?;
        Ok(demux_docker_logs(&bytes))
    }

    async fn container_stats(
        &self,
        id: &ContainerId,
    ) -> Result<ContainerMetricsSample, EngineError> {
        let path = format!(
            "/containers/{}/stats?stream=false",
            url_encode_segment(id.as_str())
        );
        let value = self.get_json(&path).await?;
        Ok(parse_container_stats(id.as_str(), &value))
    }

    async fn bulk_container_stats(&self) -> Result<Option<Vec<RawContainerStat>>, EngineError> {
        if !matches!(
            self.runtime_hint,
            RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful
        ) {
            return Ok(None);
        }
        match self
            .get_json("/v4.0.0/libpod/containers/stats?stream=false")
            .await
        {
            Ok(val) => Ok(Some(parse_libpod_bulk_stats(&val))),
            Err(_) => Ok(None),
        }
    }

    async fn container_top(
        &self,
        id: &ContainerId,
        container_name: &str,
    ) -> Result<Vec<ProcessEntry>, EngineError> {
        let encoded = url_encode_segment(id.as_str());
        if matches!(
            self.runtime_hint,
            RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful
        ) {
            let libpod_path = format!("/v4.0.0/libpod/containers/{encoded}/top");
            if let Ok(value) = self.get_json(&libpod_path).await {
                return Ok(parse_container_top(container_name, &value));
            }
        }
        let path = format!("/containers/{encoded}/top");
        let value = self.get_json(&path).await?;
        Ok(parse_container_top(container_name, &value))
    }

    async fn stream_events(&self, limit: Option<usize>) -> Result<Vec<EngineEvent>, EngineError> {
        let now = current_unix_secs();
        let since = now.saturating_sub(86_400);
        let until = now.saturating_sub(3).max(since);
        let path = if matches!(
            self.runtime_hint,
            RuntimeKind::PodmanRootless | RuntimeKind::PodmanRootful
        ) {
            format!("/events?since={since}&until={until}&stream=false")
        } else {
            format!("/events?since={since}&until={until}")
        };
        let (_, _, bytes) = self.send_request(Method::GET, &path, None).await?;
        let text = String::from_utf8_lossy(&bytes);
        let mut events: Vec<EngineEvent> = text.lines().filter_map(parse_event_line).collect();
        events.sort_by_key(|a| std::cmp::Reverse(a.timestamp_unix));
        if let Some(max) = limit
            && events.len() > max
        {
            events.truncate(max);
        }
        Ok(events)
    }

    async fn list_images(&self) -> Result<Vec<ImageSummary>, EngineError> {
        let value = self.get_json("/images/json").await?;
        let items = value.as_array().cloned().unwrap_or_default();
        Ok(items.iter().filter_map(parse_image_summary).collect())
    }

    async fn inspect_image(&self, id: &ImageId) -> Result<ImageInspect, EngineError> {
        let path = format!("/images/{}/json", url_encode_segment(&id.0));
        let value = self.get_json(&path).await?;
        parse_image_inspect(&value, id)
    }

    async fn image_history(&self, id: &ImageId) -> Result<Vec<ImageLayer>, EngineError> {
        let path = format!("/images/{}/history", url_encode_segment(&id.0));
        let value = self.get_json(&path).await?;
        let items = value.as_array().cloned().unwrap_or_default();
        Ok(items.iter().map(parse_image_layer).collect())
    }

    async fn pull_image(&self, image_ref: &str, platform: Option<&str>) -> Result<(), EngineError> {
        let mut path = format!("/images/create?fromImage={}", url_encode_segment(image_ref));
        if let Some(p) = platform.filter(|s| !s.trim().is_empty()) {
            path.push_str(&format!("&platform={}", url_encode_segment(p.trim())));
        }
        let _ = self.send_request(Method::POST, &path, None).await?;
        Ok(())
    }

    async fn remove_image(&self, id: &ImageId, force: bool) -> Result<(), EngineError> {
        let path = format!("/images/{}?force={force}", url_encode_segment(&id.0));
        let _ = self.send_request(Method::DELETE, &path, None).await?;
        Ok(())
    }

    async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, EngineError> {
        let value = self.get_json("/volumes").await?;
        let items = value
            .get("Volumes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(items.iter().filter_map(parse_volume_summary).collect())
    }

    async fn create_volume(&self, name: &str, driver: &str) -> Result<VolumeSummary, EngineError> {
        let payload = json!({
            "Name": name,
            "Driver": driver,
        });
        let value = self.post_json_body("/volumes/create", payload).await?;
        Ok(parse_volume_summary(&value).unwrap_or_else(|| VolumeSummary::new(name, driver, "")))
    }

    async fn remove_volume(&self, name: &str, force: bool) -> Result<(), EngineError> {
        let path = format!("/volumes/{}?force={force}", url_encode_segment(name));
        let _ = self.send_request(Method::DELETE, &path, None).await?;
        Ok(())
    }

    async fn list_networks(&self) -> Result<Vec<NetworkSummary>, EngineError> {
        let value = self.get_json("/networks").await?;
        let items = value.as_array().cloned().unwrap_or_default();
        Ok(items.iter().filter_map(parse_network_summary).collect())
    }

    async fn create_network(&self, spec: CreateNetworkSpec) -> Result<NetworkId, EngineError> {
        let mut payload = json!({
            "Name": spec.name,
            "Driver": spec.driver,
            "Internal": spec.internal,
            "EnableIPv6": spec.enable_ipv6,
        });
        if spec.subnet.is_some() || spec.gateway.is_some() {
            let mut ipam_entry = serde_json::Map::new();
            if let Some(sub) = spec.subnet.filter(|s| !s.trim().is_empty()) {
                ipam_entry.insert("Subnet".to_string(), Value::String(sub));
            }
            if let Some(gw) = spec.gateway.filter(|s| !s.trim().is_empty()) {
                ipam_entry.insert("Gateway".to_string(), Value::String(gw));
            }
            if !ipam_entry.is_empty()
                && let Some(obj) = payload.as_object_mut()
            {
                obj.insert(
                    "IPAM".to_string(),
                    json!({ "Config": [Value::Object(ipam_entry)] }),
                );
            }
        }
        let value = self.post_json_body("/networks/create", payload).await?;
        let id = value
            .get("Id")
            .and_then(Value::as_str)
            .unwrap_or(&spec.name)
            .to_string();
        Ok(NetworkId(id))
    }

    async fn connect_network(
        &self,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError> {
        let path = format!("/networks/{}/connect", url_encode_segment(&network_id.0));
        let _ = self
            .post_json_body(&path, json!({ "Container": container_id.as_str() }))
            .await?;
        Ok(())
    }

    async fn disconnect_network(
        &self,
        network_id: &NetworkId,
        container_id: &ContainerId,
    ) -> Result<(), EngineError> {
        let path = format!("/networks/{}/disconnect", url_encode_segment(&network_id.0));
        let _ = self
            .post_json_body(
                &path,
                json!({ "Container": container_id.as_str(), "Force": false }),
            )
            .await?;
        Ok(())
    }

    async fn remove_network(&self, id: &NetworkId) -> Result<(), EngineError> {
        let path = format!("/networks/{}", url_encode_segment(&id.0));
        let _ = self.send_request(Method::DELETE, &path, None).await?;
        Ok(())
    }

    async fn disk_usage(&self) -> Result<StorageBreakdown, EngineError> {
        let value = self.get_json("/system/df").await?;
        Ok(parse_disk_usage(&value))
    }

    async fn prune_dry_run(&self) -> Result<PruneDryRunPlan, EngineError> {
        let containers = self.list_containers(true).await?;
        let images = self.list_images().await?;
        let volumes = self.list_volumes().await?;

        let target_containers: Vec<String> = containers
            .iter()
            .filter(|c| {
                matches!(
                    c.state,
                    ContainerState::Exited { .. } | ContainerState::Dead
                )
            })
            .map(|c| c.name.clone())
            .collect();
        let target_images: Vec<String> = images
            .iter()
            .filter(|img| img.dangling || !img.in_use)
            .map(|img| {
                if img.repository == "<none>" {
                    img.id.0.clone()
                } else {
                    format!("{}:{}", img.repository, img.tag)
                }
            })
            .collect();
        let target_volumes: Vec<String> = volumes
            .iter()
            .filter(|v| v.attached_to.is_empty())
            .map(|v| v.name.clone())
            .collect();

        let reclaimable_bytes: u64 = images
            .iter()
            .filter(|img| img.dangling || !img.in_use)
            .map(|img| img.size_bytes)
            .sum::<u64>()
            .saturating_add(
                volumes
                    .iter()
                    .filter(|v| v.attached_to.is_empty())
                    .filter_map(|v| v.size_bytes)
                    .sum(),
            );

        let mut plan = PruneDryRunPlan::default();
        plan.reclaimable_bytes = reclaimable_bytes;
        plan.target_containers = target_containers;
        plan.target_images = target_images;
        plan.target_volumes = target_volumes;
        Ok(plan)
    }

    async fn execute_prune(&self) -> Result<u64, EngineError> {
        let mut reclaimed = 0_u64;
        for path in ["/containers/prune", "/images/prune", "/volumes/prune"] {
            let (_, _, bytes) = self.send_request(Method::POST, path, None).await?;
            if let Ok(val) = serde_json::from_slice::<Value>(&bytes) {
                reclaimed = reclaimed.saturating_add(
                    val.get("SpaceReclaimed")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                );
            }
        }
        Ok(reclaimed)
    }
}

pub fn demux_docker_logs(raw: &[u8]) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }

    let mut pos = 0_usize;
    let mut frames_decoded = 0_usize;
    let mut out = String::new();

    while pos + 8 <= raw.len() {
        let stream_type = raw[pos];
        let zero_pad = &raw[pos + 1..pos + 4];
        let frame_len =
            u32::from_be_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;

        if matches!(stream_type, 1 | 2) && zero_pad == [0, 0, 0] && pos + 8 + frame_len <= raw.len()
        {
            let slice = &raw[pos + 8..pos + 8 + frame_len];
            out.push_str(&String::from_utf8_lossy(slice));
            pos += 8 + frame_len;
            frames_decoded += 1;
        } else {
            break;
        }
    }

    let text = if frames_decoded > 0 && pos == raw.len() {
        out
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };

    text.lines()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect()
}

pub fn parse_event_line(line: &str) -> Option<EngineEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: Value = serde_json::from_str(trimmed).ok()?;
    let resource_type = val
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or("container")
        .to_string();
    let action = val
        .get("Action")
        .or_else(|| val.get("status"))
        .and_then(Value::as_str)
        .unwrap_or("event")
        .to_string();
    let timestamp_unix = val.get("time").and_then(Value::as_i64).unwrap_or(0);
    let actor = val.get("Actor");
    let actor_id = actor
        .and_then(|a| a.get("ID"))
        .or_else(|| val.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let actor_name = actor
        .and_then(|a| a.get("Attributes"))
        .and_then(|attrs| attrs.get("name").or_else(|| attrs.get("image")))
        .and_then(Value::as_str)
        .unwrap_or(&actor_id)
        .to_string();

    let severity = match action.as_str() {
        "die" | "oom" | "kill" => EventSeverity::Error,
        "stop" | "destroy" | "delete" | "prune" => EventSeverity::Warning,
        _ => EventSeverity::Info,
    };

    Some(EngineEvent {
        timestamp_unix,
        resource_type,
        action,
        actor_name,
        actor_id,
        severity,
    })
}

fn parse_container_summary(val: &Value) -> Option<ContainerSummary> {
    let id = val.get("Id").and_then(Value::as_str)?;
    let raw_name = val
        .get("Names")
        .and_then(Value::as_array)
        .and_then(|names| names.first())
        .and_then(Value::as_str)
        .unwrap_or(id);
    let name = raw_name.trim_start_matches('/').to_string();
    let image = val
        .get("Image")
        .and_then(Value::as_str)
        .unwrap_or("<unknown>")
        .to_string();

    let state_str = val
        .get("State")
        .and_then(Value::as_str)
        .unwrap_or("created")
        .to_ascii_lowercase();
    let status_text = val
        .get("Status")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    let state = match state_str.as_str() {
        "running" => ContainerState::Running,
        "paused" => ContainerState::Paused,
        "restarting" => ContainerState::Restarting,
        "dead" => ContainerState::Dead,
        "exited" => ContainerState::Exited {
            exit_code: if status_text.contains("(0)") { 0 } else { 1 },
            oom_killed: status_text.contains("oom"),
        },
        _ => ContainerState::Created,
    };

    let mut summary = ContainerSummary::new(ContainerId::new(id), name, image, state);
    summary.created_unix = val.get("Created").and_then(Value::as_i64).unwrap_or(0);
    summary.stack = val
        .get("Labels")
        .and_then(|labels| {
            labels
                .get("com.docker.compose.project")
                .or_else(|| labels.get("io.podman.compose.project"))
        })
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    summary.compose_working_dir = val
        .get("Labels")
        .and_then(|labels| {
            labels
                .get("com.docker.compose.project.working_dir")
                .or_else(|| labels.get("io.podman.compose.project.working_dir"))
        })
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);

    if let Some(ports) = val.get("Ports").and_then(Value::as_array) {
        for p in ports {
            let container_port = p
                .get("PrivatePort")
                .and_then(Value::as_u64)
                .and_then(|v| u16::try_from(v).ok())
                .unwrap_or(0);
            let host_port = p
                .get("PublicPort")
                .and_then(Value::as_u64)
                .and_then(|v| u16::try_from(v).ok())
                .unwrap_or(0);
            if container_port > 0 {
                let proto = p.get("Type").and_then(Value::as_str).unwrap_or("tcp");
                let mut binding = PortBinding::new(host_port, container_port, proto);
                binding.host_ip = p.get("IP").and_then(Value::as_str).map(str::to_string);
                summary.ports.push(binding);
            }
        }
    }

    Some(summary)
}

fn parse_container_inspect(val: &Value, id: &ContainerId) -> Result<ContainerInspect, EngineError> {
    let raw_id = val
        .get("Id")
        .and_then(Value::as_str)
        .unwrap_or_else(|| id.as_str());
    let name = val
        .get("Name")
        .and_then(Value::as_str)
        .unwrap_or(raw_id)
        .trim_start_matches('/')
        .to_string();
    let config = val.get("Config");
    let image = config
        .and_then(|c| c.get("Image"))
        .and_then(Value::as_str)
        .unwrap_or("<unknown>")
        .to_string();

    let state_obj = val.get("State");
    let running = state_obj
        .and_then(|s| s.get("Running"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let paused = state_obj
        .and_then(|s| s.get("Paused"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let restarting = state_obj
        .and_then(|s| s.get("Restarting"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let exit_code = state_obj
        .and_then(|s| s.get("ExitCode"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let oom_killed = state_obj
        .and_then(|s| s.get("OOMKilled"))
        .and_then(Value::as_bool)
        .unwrap_or(false);

    let state = if running {
        ContainerState::Running
    } else if paused {
        ContainerState::Paused
    } else if restarting {
        ContainerState::Restarting
    } else {
        ContainerState::Exited {
            exit_code,
            oom_killed,
        }
    };

    let summary = ContainerSummary::new(ContainerId::new(raw_id), name, image, state);
    let mut inspect = ContainerInspect::new(summary);

    if let Some(cfg) = config {
        inspect.working_dir = cfg
            .get("WorkingDir")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(cmd) = cfg.get("Cmd").and_then(Value::as_array) {
            inspect.command = cmd
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(ep) = cfg.get("Entrypoint").and_then(Value::as_array) {
            inspect.entrypoint = ep
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(env_list) = cfg.get("Env").and_then(Value::as_array) {
            for item in env_list.iter().filter_map(Value::as_str) {
                if let Some((k, v)) = item.split_once('=') {
                    inspect.env.insert(k.to_string(), v.to_string());
                } else {
                    inspect.env.insert(item.to_string(), String::new());
                }
            }
        }
        if let Some(labels) = cfg.get("Labels").and_then(Value::as_object) {
            for (k, v) in labels {
                if let Some(val_str) = v.as_str() {
                    inspect.labels.insert(k.clone(), val_str.to_string());
                }
            }
        }
    }

    inspect.restart_policy = val
        .get("HostConfig")
        .and_then(|hc| hc.get("RestartPolicy"))
        .and_then(|rp| rp.get("Name"))
        .and_then(Value::as_str)
        .unwrap_or("no")
        .to_string();

    if let Some(mounts) = val.get("Mounts").and_then(Value::as_array) {
        for m in mounts {
            let source = m.get("Source").and_then(Value::as_str).unwrap_or("");
            let destination = m.get("Destination").and_then(Value::as_str).unwrap_or("");
            let rw = m.get("RW").and_then(Value::as_bool).unwrap_or(true);
            inspect
                .mounts
                .push(MountSpec::new(source, destination, !rw));
        }
    }

    if let Some(nets) = val
        .get("NetworkSettings")
        .and_then(|ns| ns.get("Networks"))
        .and_then(Value::as_object)
    {
        for (net_name, info) in nets {
            if let Some(ip) = info.get("IPAddress").and_then(Value::as_str) {
                inspect.network_ips.insert(net_name.clone(), ip.to_string());
            }
        }
    }

    Ok(inspect)
}

fn parse_container_stats(container_id: &str, val: &Value) -> ContainerMetricsSample {
    let cpu_total = val
        .pointer("/cpu_stats/cpu_usage/total_usage")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let pre_cpu_total = val
        .pointer("/precpu_stats/cpu_usage/total_usage")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let sys_cpu = val
        .pointer("/cpu_stats/system_cpu_usage")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let pre_sys_cpu = val
        .pointer("/precpu_stats/system_cpu_usage")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let online_cpus = val
        .pointer("/cpu_stats/online_cpus")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1);

    let cpu_delta = cpu_total.saturating_sub(pre_cpu_total) as f64;
    let sys_delta = sys_cpu.saturating_sub(pre_sys_cpu) as f64;
    let cpu_percent = if sys_delta > 0.0 && cpu_delta > 0.0 {
        (cpu_delta / sys_delta) * (online_cpus as f64) * 100.0
    } else {
        0.0
    };

    let memory_bytes = val
        .pointer("/memory_stats/usage")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let pids = val
        .pointer("/pids_stats/current")
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let (mut net_rx, mut net_tx) = (0_u64, 0_u64);
    if let Some(nets) = val.get("networks").and_then(Value::as_object) {
        for iface in nets.values() {
            net_rx =
                net_rx.saturating_add(iface.get("rx_bytes").and_then(Value::as_u64).unwrap_or(0));
            net_tx =
                net_tx.saturating_add(iface.get("tx_bytes").and_then(Value::as_u64).unwrap_or(0));
        }
    }

    ContainerMetricsSample {
        container_id: container_id.to_string(),
        timestamp_unix: current_unix_secs(),
        cpu_percent,
        memory_bytes,
        net_rx_bytes: net_rx,
        net_tx_bytes: net_tx,
        pids,
    }
}

fn parse_image_summary(val: &Value) -> Option<ImageSummary> {
    let id = val.get("Id").and_then(Value::as_str)?;
    let repo_tags: Vec<String> = val
        .get("RepoTags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let dangling = repo_tags.is_empty() || repo_tags.iter().all(|t| t == "<none>:<none>");
    let first_tag = repo_tags
        .first()
        .map(String::as_str)
        .unwrap_or("<none>:<none>");
    let (repo, tag) = first_tag.rsplit_once(':').unwrap_or((first_tag, "latest"));
    let size_bytes = val.get("Size").and_then(Value::as_u64).unwrap_or(0);

    let mut summary = ImageSummary::new(ImageId(id.to_string()), repo, tag, size_bytes);
    summary.created_unix = val.get("Created").and_then(Value::as_i64).unwrap_or(0);
    summary.in_use = val
        .get("Containers")
        .and_then(Value::as_i64)
        .is_some_and(|c| c > 0);
    summary.dangling = dangling;
    Some(summary)
}

fn parse_volume_summary(val: &Value) -> Option<VolumeSummary> {
    let name = val.get("Name").and_then(Value::as_str)?;
    let driver = val.get("Driver").and_then(Value::as_str).unwrap_or("local");
    let mountpoint = val.get("Mountpoint").and_then(Value::as_str).unwrap_or("");
    let mut summary = VolumeSummary::new(name, driver, mountpoint);
    if let Some(usage) = val.get("UsageData") {
        let size = usage.get("Size").and_then(Value::as_i64).unwrap_or(0);
        let ref_count = usage.get("RefCount").and_then(Value::as_i64).unwrap_or(0);
        summary.size_bytes = Some(u64::try_from(size.max(0)).unwrap_or(0));
        if ref_count > 0 {
            summary.attached_to = (0..ref_count).map(|i| format!("ref-{i}")).collect();
        }
    }
    Some(summary)
}

fn parse_network_summary(val: &Value) -> Option<NetworkSummary> {
    let id = val.get("Id").and_then(Value::as_str)?;
    let name = val.get("Name").and_then(Value::as_str).unwrap_or(id);
    let driver_str = val
        .get("Driver")
        .and_then(Value::as_str)
        .unwrap_or("bridge");
    let driver = match driver_str {
        "bridge" => NetworkDriver::Bridge,
        "overlay" => NetworkDriver::Overlay,
        "macvlan" => NetworkDriver::Macvlan,
        "host" => NetworkDriver::Host,
        "none" => NetworkDriver::None,
        other => NetworkDriver::Custom(other.to_string()),
    };

    let mut net = NetworkSummary::new(NetworkId(id.to_string()), name, driver);
    net.internal = val
        .get("Internal")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if let Some(configs) = val
        .get("IPAM")
        .and_then(|ipam| ipam.get("Config"))
        .and_then(Value::as_array)
    {
        for cfg in configs {
            net.ipam.push(IpamConfig {
                subnet: cfg
                    .get("Subnet")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                gateway: cfg
                    .get("Gateway")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                ip_range: cfg
                    .get("IPRange")
                    .and_then(Value::as_str)
                    .map(str::to_string),
            });
        }
    }
    if let Some(containers) = val.get("Containers").and_then(Value::as_object) {
        for (cid, info) in containers {
            net.attached.push(AttachedEndpoint {
                container_id: cid.clone(),
                container_name: info
                    .get("Name")
                    .and_then(Value::as_str)
                    .unwrap_or(cid)
                    .to_string(),
                ipv4_address: info
                    .get("IPv4Address")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                ipv6_address: info
                    .get("IPv6Address")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                mac_address: info
                    .get("MacAddress")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
            });
        }
    }
    Some(net)
}

fn parse_diff_entry(val: &Value) -> Option<WritableDiffEntry> {
    let path = val.get("Path").and_then(Value::as_str)?.to_string();
    let kind = match val.get("Kind").and_then(Value::as_u64).unwrap_or(0) {
        1 => WritableDiffKind::Added,
        2 => WritableDiffKind::Deleted,
        _ => WritableDiffKind::Modified,
    };
    Some(WritableDiffEntry { kind, path })
}

fn parse_image_inspect(val: &Value, id: &ImageId) -> Result<ImageInspect, EngineError> {
    let summary = parse_image_summary(val)
        .unwrap_or_else(|| ImageSummary::new(id.clone(), "<none>", "<none>", 0));
    let mut inspect = ImageInspect::new(summary);
    inspect.digest = val
        .get("RepoDigests")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    inspect.os = val
        .get("Os")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    inspect.architecture = val
        .get("Architecture")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    inspect.author = val
        .get("Author")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(cfg) = val.get("Config") {
        inspect.working_dir = cfg
            .get("WorkingDir")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if let Some(ep) = cfg.get("Entrypoint").and_then(Value::as_array) {
            inspect.entrypoint = ep
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(cmd) = cfg.get("Cmd").and_then(Value::as_array) {
            inspect.cmd = cmd
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(env) = cfg.get("Env").and_then(Value::as_array) {
            inspect.env = env
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
        }
        if let Some(ports) = cfg.get("ExposedPorts").and_then(Value::as_object) {
            inspect.exposed_ports = ports.keys().cloned().collect();
        }
        if let Some(labels) = cfg.get("Labels").and_then(Value::as_object) {
            for (k, v) in labels {
                if let Some(vs) = v.as_str() {
                    inspect.labels.insert(k.clone(), vs.to_string());
                }
            }
        }
    }
    Ok(inspect)
}

fn parse_image_layer(val: &Value) -> ImageLayer {
    ImageLayer {
        digest: val
            .get("Id")
            .and_then(Value::as_str)
            .unwrap_or("<missing>")
            .to_string(),
        instruction: val
            .get("CreatedBy")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        size_bytes: val.get("Size").and_then(Value::as_u64).unwrap_or(0),
        created_unix: val.get("Created").and_then(Value::as_i64).unwrap_or(0),
    }
}

fn parse_disk_usage(val: &Value) -> StorageBreakdown {
    let mut breakdown = StorageBreakdown::default();

    let images = val.get("Images").and_then(Value::as_array);
    let containers = val.get("Containers").and_then(Value::as_array);
    let volumes = val.get("Volumes").and_then(Value::as_array);

    if let Some(imgs) = images {
        let size_bytes: u64 = imgs
            .iter()
            .filter_map(|v| v.get("Size").and_then(Value::as_u64))
            .sum();
        let active_count = imgs
            .iter()
            .filter(|v| v.get("Containers").and_then(Value::as_i64).unwrap_or(0) > 0)
            .count();
        let reclaimable_bytes: u64 = imgs
            .iter()
            .filter(|v| v.get("Containers").and_then(Value::as_i64).unwrap_or(0) <= 0)
            .filter_map(|v| v.get("Size").and_then(Value::as_u64))
            .sum();
        breakdown.categories.push(DiskUsageCategory {
            label: "Images".to_string(),
            total_count: imgs.len(),
            active_count,
            size_bytes,
            reclaimable_bytes,
        });
    }

    if let Some(ctrs) = containers {
        let size_bytes: u64 = ctrs
            .iter()
            .filter_map(|v| v.get("SizeRw").and_then(Value::as_u64))
            .sum();
        let active_count = ctrs
            .iter()
            .filter(|v| v.get("State").and_then(Value::as_str) == Some("running"))
            .count();
        breakdown.categories.push(DiskUsageCategory {
            label: "Containers".to_string(),
            total_count: ctrs.len(),
            active_count,
            size_bytes,
            reclaimable_bytes: 0,
        });
    }

    if let Some(vols) = volumes {
        let size_bytes: u64 = vols
            .iter()
            .filter_map(|v| v.pointer("/UsageData/Size").and_then(Value::as_i64))
            .map(|n| u64::try_from(n.max(0)).unwrap_or(0))
            .sum();
        let active_count = vols
            .iter()
            .filter(|v| {
                v.pointer("/UsageData/RefCount")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    > 0
            })
            .count();
        let reclaimable_bytes: u64 = vols
            .iter()
            .filter(|v| {
                v.pointer("/UsageData/RefCount")
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    <= 0
            })
            .filter_map(|v| v.pointer("/UsageData/Size").and_then(Value::as_i64))
            .map(|n| u64::try_from(n.max(0)).unwrap_or(0))
            .sum();
        breakdown.categories.push(DiskUsageCategory {
            label: "Volumes".to_string(),
            total_count: vols.len(),
            active_count,
            size_bytes,
            reclaimable_bytes,
        });
    }

    if let Some(caches) = val.get("BuildCache").and_then(Value::as_array)
        && !caches.is_empty()
    {
        let size_bytes: u64 = caches
            .iter()
            .filter_map(|v| v.get("Size").and_then(Value::as_u64))
            .sum();
        let active_count = caches
            .iter()
            .filter(|v| v.get("InUse").and_then(Value::as_bool).unwrap_or(false))
            .count();
        let reclaimable_bytes: u64 = caches
            .iter()
            .filter(|v| !v.get("InUse").and_then(Value::as_bool).unwrap_or(false))
            .filter_map(|v| v.get("Size").and_then(Value::as_u64))
            .sum();
        breakdown.categories.push(DiskUsageCategory {
            label: "Build Cache".to_string(),
            total_count: caches.len(),
            active_count,
            size_bytes,
            reclaimable_bytes,
        });
    }

    breakdown
}

pub fn parse_engine_host_info(val: &Value) -> EngineHostInfo {
    let mem_total_bytes = val
        .get("MemTotal")
        .and_then(Value::as_u64)
        .or_else(|| val.pointer("/host/memTotal").and_then(Value::as_u64))
        .unwrap_or(0);
    let cpus = val
        .get("NCPU")
        .and_then(Value::as_u64)
        .or_else(|| val.pointer("/host/cpus").and_then(Value::as_u64))
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0);
    EngineHostInfo {
        mem_total_bytes,
        cpus,
    }
}

pub fn parse_libpod_bulk_stats(val: &Value) -> Vec<RawContainerStat> {
    let Some(items) = val.get("Stats").and_then(Value::as_array) else {
        return Vec::new();
    };
    let ts = current_unix_secs();
    items
        .iter()
        .filter_map(|entry| {
            let cid = entry
                .get("ContainerID")
                .or_else(|| entry.get("Id"))
                .and_then(Value::as_str)?;
            let cpu_percent = entry
                .get("CPU")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .max(0.0);
            let memory_bytes = entry.get("MemUsage").and_then(Value::as_u64).unwrap_or(0);
            let pids = entry.get("PIDs").and_then(Value::as_u64).unwrap_or(0);
            let cpu_nano = entry.get("CPUNano").and_then(Value::as_u64);
            let system_nano = entry.get("SystemNano").and_then(Value::as_u64);

            let (mut net_rx, mut net_tx) = (0_u64, 0_u64);
            if let Some(nets) = entry.get("Network").and_then(Value::as_object) {
                for iface in nets.values() {
                    net_rx = net_rx.saturating_add(
                        iface
                            .get("RxBytes")
                            .or_else(|| iface.get("rx_bytes"))
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                    );
                    net_tx = net_tx.saturating_add(
                        iface
                            .get("TxBytes")
                            .or_else(|| iface.get("tx_bytes"))
                            .and_then(Value::as_u64)
                            .unwrap_or(0),
                    );
                }
            } else {
                net_rx = entry.get("NetInput").and_then(Value::as_u64).unwrap_or(0);
                net_tx = entry.get("NetOutput").and_then(Value::as_u64).unwrap_or(0);
            }

            Some(RawContainerStat {
                sample: ContainerMetricsSample {
                    container_id: cid.to_string(),
                    timestamp_unix: ts,
                    cpu_percent,
                    memory_bytes,
                    net_rx_bytes: net_rx,
                    net_tx_bytes: net_tx,
                    pids,
                },
                cpu_nano,
                system_nano,
            })
        })
        .collect()
}

fn parse_container_top(container_name: &str, val: &Value) -> Vec<ProcessEntry> {
    let titles: Vec<String> = val
        .get("Titles")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .collect()
        })
        .unwrap_or_default();

    let Some(rows) = val.get("Processes").and_then(Value::as_array) else {
        return Vec::new();
    };

    let find_col = |candidates: &[&str]| -> Option<usize> {
        titles
            .iter()
            .position(|title| candidates.iter().any(|c| title == c))
    };

    let pid_col = find_col(&["pid"]);
    let user_col = find_col(&["user", "uid"]);
    let cpu_col = find_col(&["%cpu", "cpu", "c"]);
    let mem_col = find_col(&["%mem", "mem", "rss"]);
    let cmd_col = find_col(&["cmd", "command"]);

    rows.iter()
        .filter_map(Value::as_array)
        .map(|cols| {
            let cell = |idx: Option<usize>| -> String {
                idx.and_then(|i| cols.get(i))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or_default()
                    .to_string()
            };
            let pid = {
                let v = cell(pid_col);
                if v.is_empty() {
                    cell(cols.get(1).map(|_| 1))
                } else {
                    v
                }
            };
            let user = {
                let v = cell(user_col);
                if v.is_empty() {
                    cell(cols.first().map(|_| 0))
                } else {
                    v
                }
            };
            let cpu = {
                let v = cell(cpu_col);
                if v.is_empty() { "—".to_string() } else { v }
            };
            let memory = {
                let v = cell(mem_col);
                if v.is_empty() { "—".to_string() } else { v }
            };
            let command = {
                let v = cell(cmd_col);
                if v.is_empty() {
                    cols.last()
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string()
                } else {
                    v
                }
            };

            ProcessEntry {
                container_name: container_name.to_string(),
                pid,
                user,
                cpu,
                memory,
                command,
            }
        })
        .collect()
}

pub(crate) fn url_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            other => {
                out.push('%');
                out.push_str(&format!("{other:02X}"));
            }
        }
    }
    out
}

pub fn extract_engine_error_message(body: &[u8], status: StatusCode) -> String {
    let raw = String::from_utf8_lossy(body).trim().to_string();
    if raw.is_empty() {
        return status.to_string();
    }
    if let Ok(json) = serde_json::from_str::<Value>(&raw) {
        let msg = json
            .get("message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let cause = json
            .get("cause")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(m) = msg {
            return m.to_string();
        }
        if let Some(c) = cause {
            return c.to_string();
        }
    }
    raw
}

fn current_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(0))
        .unwrap_or(0)
}
