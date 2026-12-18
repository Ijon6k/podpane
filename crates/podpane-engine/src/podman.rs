use async_trait::async_trait;
use bytes::Bytes;
use hyper::Method;
use podpane_core::model::{PodId, PodSummary, SystemdScope};
use podpane_core::quadlet::{quadlet_directory, quadlet_to_systemd_service};
use podpane_core::safety::{EngineOperation, WriteLockGuard, WriteLockMode};
use podpane_platform::ssh::{shell_escape, validate_identifier};
use serde_json::{Value, json};

use crate::client::GuardedEngine;
use crate::error::EngineError;
use crate::http_engine::{HttpEngineClient, url_encode_segment};
use crate::transport::StreamConnector;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatePodSpec {
    pub name: String,
    pub publish_ports: Vec<String>,
    pub share_namespaces: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PodAction {
    Start,
    Stop,
    Pause,
    Unpause,
    Restart,
}

impl PodAction {
    const fn endpoint_verb(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Pause => "pause",
            Self::Unpause => "unpause",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemdAction {
    DaemonReload,
    Start,
    Stop,
    Restart,
    Enable,
    Disable,
}

impl SystemdAction {
    const fn cli_verb(self) -> &'static str {
        match self {
            Self::DaemonReload => "daemon-reload",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Enable => "enable",
            Self::Disable => "disable",
        }
    }
}

#[async_trait]
pub trait PodmanEngine: Send + Sync + std::fmt::Debug {
    async fn list_pods(&self) -> Result<Vec<PodSummary>, EngineError>;
    async fn create_pod(&self, spec: CreatePodSpec) -> Result<PodId, EngineError>;
    async fn pod_action(&self, id: &PodId, action: PodAction) -> Result<(), EngineError>;
    async fn remove_pod(&self, id: &PodId, force: bool) -> Result<(), EngineError>;
    async fn generate_kube_yaml(&self, pod_id: &PodId) -> Result<String, EngineError>;
    async fn play_kube_yaml(
        &self,
        yaml: &str,
        replace: bool,
        start: bool,
    ) -> Result<String, EngineError>;
}

#[async_trait]
impl<C: StreamConnector> PodmanEngine for HttpEngineClient<C> {
    async fn list_pods(&self) -> Result<Vec<PodSummary>, EngineError> {
        let value = self.get_json("/v4.0.0/libpod/pods/json").await?;
        let items = value.as_array().cloned().unwrap_or_default();
        Ok(items.iter().filter_map(parse_pod_summary).collect())
    }

    async fn create_pod(&self, spec: CreatePodSpec) -> Result<PodId, EngineError> {
        let mut payload = json!({ "name": spec.name });
        if !spec.share_namespaces.is_empty()
            && let Some(obj) = payload.as_object_mut()
        {
            obj.insert("share_parent".to_string(), Value::Bool(true));
        }
        let val = self
            .post_json_body("/v4.0.0/libpod/pods/create", payload)
            .await?;
        let id = val
            .get("Id")
            .and_then(Value::as_str)
            .unwrap_or(&spec.name)
            .to_string();
        Ok(PodId(id))
    }

    async fn pod_action(&self, id: &PodId, action: PodAction) -> Result<(), EngineError> {
        let path = format!(
            "/v4.0.0/libpod/pods/{}/{}",
            url_encode_segment(&id.0),
            action.endpoint_verb()
        );
        self.post_json_empty(&path).await
    }

    async fn remove_pod(&self, id: &PodId, force: bool) -> Result<(), EngineError> {
        let path = format!(
            "/v4.0.0/libpod/pods/{}?force={force}",
            url_encode_segment(&id.0)
        );
        let _ = self.send_request(Method::DELETE, &path, None).await?;
        Ok(())
    }

    async fn generate_kube_yaml(&self, pod_id: &PodId) -> Result<String, EngineError> {
        let path = format!(
            "/v4.0.0/libpod/generate/kube?names={}",
            url_encode_segment(&pod_id.0)
        );
        let (_, _, bytes) = self.send_request(Method::GET, &path, None).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    async fn play_kube_yaml(
        &self,
        yaml: &str,
        replace: bool,
        start: bool,
    ) -> Result<String, EngineError> {
        let path = format!("/v4.0.0/libpod/play/kube?replace={replace}&start={start}");
        let (_, _, bytes) = self
            .send_request(
                Method::POST,
                &path,
                Some(Bytes::from(yaml.as_bytes().to_vec())),
            )
            .await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

#[async_trait]
impl<E> PodmanEngine for GuardedEngine<E>
where
    E: crate::client::ContainerEngine + PodmanEngine,
{
    async fn list_pods(&self) -> Result<Vec<PodSummary>, EngineError> {
        self.authorize(EngineOperation::ListResources)?;
        self.inner().list_pods().await
    }

    async fn create_pod(&self, spec: CreatePodSpec) -> Result<PodId, EngineError> {
        self.authorize(EngineOperation::PodControl)?;
        self.inner().create_pod(spec).await
    }

    async fn pod_action(&self, id: &PodId, action: PodAction) -> Result<(), EngineError> {
        self.authorize(EngineOperation::PodControl)?;
        self.inner().pod_action(id, action).await
    }

    async fn remove_pod(&self, id: &PodId, force: bool) -> Result<(), EngineError> {
        self.authorize(EngineOperation::PodControl)?;
        self.inner().remove_pod(id, force).await
    }

    async fn generate_kube_yaml(&self, pod_id: &PodId) -> Result<String, EngineError> {
        self.authorize(EngineOperation::Inspect)?;
        self.inner().generate_kube_yaml(pod_id).await
    }

    async fn play_kube_yaml(
        &self,
        yaml: &str,
        replace: bool,
        start: bool,
    ) -> Result<String, EngineError> {
        self.authorize(EngineOperation::PodControl)?;
        self.inner().play_kube_yaml(yaml, replace, start).await
    }
}

pub fn build_systemctl_command(
    scope: SystemdScope,
    action: SystemdAction,
    unit: Option<&str>,
    write_lock: WriteLockMode,
    host_alias: &str,
) -> Result<String, EngineError> {
    WriteLockGuard::new(write_lock).authorize(host_alias, EngineOperation::SystemdControl)?;
    let scope_flag = match scope {
        SystemdScope::UserRootless => " --user",
        SystemdScope::SystemRootful => "",
    };
    let verb = action.cli_verb();
    match (action, unit) {
        (SystemdAction::DaemonReload, _) => Ok(format!("systemctl{scope_flag} {verb}")),
        (_, Some(u)) => {
            validate_identifier(u)
                .map_err(|e| EngineError::InvalidInput(format!("invalid systemd unit: {e}")))?;
            Ok(format!(
                "systemctl{scope_flag} {verb} -- {}",
                shell_escape(u)
            ))
        }
        (_, None) => Err(EngineError::InvalidInput(
            "systemd unit name is required for unit actions".into(),
        )),
    }
}

pub fn build_journalctl_command(
    scope: SystemdScope,
    unit: &str,
    lines: usize,
) -> Result<String, EngineError> {
    validate_identifier(unit)
        .map_err(|e| EngineError::InvalidInput(format!("invalid systemd unit: {e}")))?;
    let scope_flag = match scope {
        SystemdScope::UserRootless => " --user",
        SystemdScope::SystemRootful => "",
    };
    let tail = lines.clamp(10, 5_000);
    Ok(format!(
        "journalctl{scope_flag} -u {} -n {tail} -f -o short-iso",
        shell_escape(unit)
    ))
}

pub fn build_save_quadlet_path(
    scope: SystemdScope,
    file_name: &str,
    write_lock: WriteLockMode,
    host_alias: &str,
) -> Result<String, EngineError> {
    WriteLockGuard::new(write_lock).authorize(host_alias, EngineOperation::QuadletSave)?;
    validate_identifier(file_name)
        .map_err(|e| EngineError::InvalidInput(format!("invalid quadlet filename: {e}")))?;
    if quadlet_to_systemd_service(file_name).is_none() {
        return Err(EngineError::InvalidInput(format!(
            "unsupported quadlet unit filename '{file_name}'"
        )));
    }
    Ok(format!("{}/{file_name}", quadlet_directory(scope)))
}

fn parse_pod_summary(val: &Value) -> Option<PodSummary> {
    let id = val.get("Id").and_then(Value::as_str)?;
    let name = val.get("Name").and_then(Value::as_str).unwrap_or(id);
    let status = val
        .get("Status")
        .and_then(Value::as_str)
        .unwrap_or("Created");

    let mut summary = PodSummary::new(PodId(id.to_string()), name, status);
    summary.infra_id = val
        .get("InfraId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(containers) = val.get("Containers").and_then(Value::as_array) {
        summary.container_count = containers.len();
        for container in containers {
            let name = container
                .as_str()
                .or_else(|| container.get("Name").and_then(Value::as_str))
                .or_else(|| {
                    container
                        .get("Names")
                        .and_then(Value::as_array)
                        .and_then(|names| names.first())
                        .and_then(Value::as_str)
                })
                .or_else(|| container.get("Id").and_then(Value::as_str));
            if let Some(name) = name {
                summary
                    .container_names
                    .push(name.trim_start_matches('/').to_string());
            }
        }
    }
    summary.shared_namespaces = vec!["net".to_string(), "ipc".to_string(), "uts".to_string()];
    Some(summary)
}
