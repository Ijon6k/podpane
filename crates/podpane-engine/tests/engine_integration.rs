#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use podpane_core::model::{
    ContainerId, ContainerState, ContainerSummary, HostId, HostStatus, HostTelemetry, ImageId,
    ImageSummary, LingerStatus, NetworkDriver, NetworkId, NetworkSummary, PodId, PodSummary,
    PortBinding, QuadletKind, QuadletUnit, RuntimeKind, SystemdActiveState, SystemdScope,
    VolumeSummary, WritableDiffKind,
};
use podpane_core::safety::{WriteLockGuard, WriteLockMode};
use podpane_engine::ssh::known_hosts::{
    HostKeyStatus, trust_and_save_host_key, verify_known_hosts_file, verify_known_hosts_str,
};
use podpane_engine::{
    ComposeAction, ContainerEngine, CreateNetworkSpec, CreatePodSpec, EngineError, EnvEntry,
    FileEditability, GuardedEngine, HostSnapshot, HttpEngineClient, LogOptions,
    MAX_EDITABLE_FILE_BYTES, PodAction, PodmanEngine, PruneFilterOptions, SessionKey, SessionKind,
    SessionMultiplexer, StaticRuntime, StaticSiteSpec, SystemdAction, TopologyColumn, TopologyMode,
    build_compose_command, build_container_exec_shell_cmd, build_git_clone_command,
    build_git_pull_rebuild_command, build_host_shell_cmd, build_journalctl_command,
    build_save_quadlet_path, build_systemctl_command, build_topology_graph,
    calculate_dry_run_prune, check_stack_file_editable, diagnose_error,
    extract_engine_error_message, generate_static_dockerfile, parse_docker_stats_tsv,
    parse_human_size_bytes, reconstruct_run_command, ssh_port_forward_command,
    validate_zip_entry_path,
};
use podpane_platform::wsl::WslProbeResult;
use sha1::Sha1;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;

static PIPE_COUNTER: AtomicUsize = AtomicUsize::new(1);

async fn write_http_response(
    stream: &mut (impl AsyncWriteExt + Unpin),
    status_line: &str,
    extra_headers: &str,
    body: &[u8],
) {
    let header = format!(
        "HTTP/1.1 {status_line}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes()).await;
    let _ = stream.write_all(body).await;
    let _ = stream.flush().await;
}

fn mock_http_payload(req_line: &str) -> (&'static str, &'static str, Vec<u8>) {
    if req_line.starts_with("GET /_ping") {
        (
            "200 OK",
            "Server: Libpod/5.3.0\r\nLibpod-Api-Version: 5.3.0\r\n",
            b"OK".to_vec(),
        )
    } else if req_line.starts_with("GET /containers/json") {
        let json = r#"[
            {
                "Id": "abc123def456",
                "Names": ["/api-gateway"],
                "Image": "ghcr.io/podpane/api:1.2.0",
                "State": "running",
                "Status": "Up 2 hours",
                "Created": 1700000000,
                "Labels": { "com.docker.compose.project": "web-stack" },
                "Ports": [{ "IP": "127.0.0.1", "PrivatePort": 8080, "PublicPort": 8080, "Type": "tcp" }]
            }
        ]"#;
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("GET /containers/abc123def456/json") {
        let json = r#"{
            "Id": "abc123def456",
            "Name": "/api-gateway",
            "State": { "Running": true, "Paused": false, "Restarting": false, "ExitCode": 0, "OOMKilled": false },
            "Config": {
                "Image": "ghcr.io/podpane/api:1.2.0",
                "WorkingDir": "/app",
                "Cmd": ["node", "server.js"],
                "Entrypoint": ["/docker-entrypoint.sh"],
                "Env": ["PORT=8080", "API_SECRET=super-secret"],
                "Labels": { "com.docker.compose.project": "web-stack" }
            },
            "HostConfig": { "RestartPolicy": { "Name": "unless-stopped" } },
            "Mounts": [{ "Source": "/data", "Destination": "/app/data", "RW": true }],
            "NetworkSettings": { "Networks": { "web_net": { "IPAddress": "172.18.0.2" } } }
        }"#;
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("GET /containers/abc123def456/logs") {
        let mut frame = Vec::new();
        let line1 = b"listening on :8080\n";
        frame.push(1);
        frame.extend_from_slice(&[0, 0, 0]);
        frame.extend_from_slice(&(line1.len() as u32).to_be_bytes());
        frame.extend_from_slice(line1);

        let line2 = b"warn: high latency\n";
        frame.push(2);
        frame.extend_from_slice(&[0, 0, 0]);
        frame.extend_from_slice(&(line2.len() as u32).to_be_bytes());
        frame.extend_from_slice(line2);
        (
            "200 OK",
            "Content-Type: application/vnd.docker.raw-stream\r\n",
            frame,
        )
    } else if req_line.starts_with("GET /events") {
        let ndjson = concat!(
            r#"{"Type":"container","Action":"start","time":1700000100,"Actor":{"ID":"abc123","Attributes":{"name":"api-gateway"}}}"#,
            "\n",
            r#"{"Type":"container","Action":"die","time":1700000120,"Actor":{"ID":"def456","Attributes":{"name":"worker"}}}"#,
            "\n"
        );
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            ndjson.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("POST /containers/abc123def456/stop") {
        ("204 No Content", "", Vec::new())
    } else if req_line.starts_with("POST /containers/already_stopped/stop")
        || req_line.starts_with("POST /containers/already_running/start")
    {
        ("304 Not Modified", "", Vec::new())
    } else if req_line
        .starts_with("DELETE /v4.0.0/libpod/containers/db_dep?force=true&v=false&depend=true")
    {
        ("204 No Content", "", Vec::new())
    } else if req_line.starts_with("DELETE /containers/fail_dep?") {
        let json = r#"{"cause":"container already exists","message":"container db has dependent containers which must be removed before it: app"}"#;
        (
            "500 Internal Server Error",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("GET /containers/abc123def456/changes") {
        let json = r#"[
            {"Path": "/tmp/added.txt", "Kind": 1},
            {"Path": "/etc/hosts", "Kind": 0},
            {"Path": "/tmp/old.log", "Kind": 2}
        ]"#;
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("GET /images/sha256%3Aapi/json")
        || req_line.starts_with("GET /images/sha256:api/json")
    {
        let json = r#"{
            "Id": "sha256:api",
            "RepoTags": ["ghcr.io/podpane/api:1.2.0"],
            "Size": 14000000,
            "Os": "linux",
            "Architecture": "amd64",
            "Config": { "WorkingDir": "/app", "Cmd": ["node", "server.js"] }
        }"#;
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("GET /images/sha256%3Aapi/history")
        || req_line.starts_with("GET /images/sha256:api/history")
    {
        let json = r#"[
            {"Id": "sha256:l1", "Created": 1700000000, "CreatedBy": "COPY dist /app", "Size": 10000000},
            {"Id": "sha256:l0", "Created": 1699999000, "CreatedBy": "ADD rootfs /", "Size": 4000000}
        ]"#;
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("POST /images/create") {
        ("200 OK", "", b"{\"status\":\"Pull complete\"}".to_vec())
    } else if req_line.starts_with("POST /volumes/create") {
        let json =
            r#"{"Name": "app_data", "Driver": "local", "Mountpoint": "/var/lib/volumes/app_data"}"#;
        (
            "201 Created",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("POST /networks/create") {
        (
            "201 Created",
            "Content-Type: application/json\r\n",
            br#"{"Id":"net-custom-1"}"#.to_vec(),
        )
    } else if req_line.starts_with("POST /networks/net-custom-1/connect")
        || req_line.starts_with("POST /networks/net-custom-1/disconnect")
    {
        ("200 OK", "", Vec::new())
    } else if req_line.starts_with("GET /v4.0.0/libpod/pods/json") {
        let json = r#"[
            {"Id": "pod-web", "Name": "web-pod", "Status": "Running", "InfraId": "infra-web", "Containers": [{"Id": "c1"}, {"Id": "c2"}]}
        ]"#;
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            json.as_bytes().to_vec(),
        )
    } else if req_line.starts_with("POST /v4.0.0/libpod/pods/create") {
        (
            "201 Created",
            "Content-Type: application/json\r\n",
            br#"{"Id":"pod-new-1"}"#.to_vec(),
        )
    } else if req_line.starts_with("POST /v4.0.0/libpod/pods/pod-new-1/")
        || req_line.starts_with("DELETE /v4.0.0/libpod/pods/pod-new-1")
    {
        ("204 No Content", "", Vec::new())
    } else if req_line.starts_with("GET /v4.0.0/libpod/generate/kube") {
        (
            "200 OK",
            "Content-Type: text/yaml\r\n",
            b"apiVersion: v1\nkind: Pod\nmetadata:\n  name: web-pod\n".to_vec(),
        )
    } else if req_line.starts_with("POST /v4.0.0/libpod/play/kube") {
        (
            "200 OK",
            "Content-Type: application/json\r\n",
            br#"{"Pods":[{"ID":"pod-web"}]}"#.to_vec(),
        )
    } else {
        ("404 Not Found", "", b"not found".to_vec())
    }
}

#[cfg(windows)]
fn spawn_mock_engine_server() -> (
    podpane_engine::transport::NamedPipeConnector,
    Arc<AtomicUsize>,
    oneshot::Sender<()>,
) {
    use tokio::net::windows::named_pipe::ServerOptions;

    let id = PIPE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pipe_name = format!(r"\\.\pipe\podpane-engine-test-{}-{id}", std::process::id());
    let requests = Arc::new(AtomicUsize::new(0));
    let requests_bg = Arc::clone(&requests);
    let pipe_for_srv = pipe_name.clone();
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();

    let server_ready = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&pipe_for_srv)
        .unwrap();

    tokio::spawn(async move {
        let mut server = server_ready;
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                res = server.connect() => {
                    if res.is_err() {
                        break;
                    }
                    let mut conn = server;
                    server = match ServerOptions::new().create(&pipe_for_srv) {
                        Ok(next) => next,
                        Err(_) => break,
                    };
                    let req_counter = Arc::clone(&requests_bg);
                    tokio::spawn(async move {
                        let mut buf = vec![0_u8; 4096];
                        if let Ok(n) = conn.read(&mut buf).await
                            && n > 0
                        {
                            req_counter.fetch_add(1, Ordering::SeqCst);
                            let raw = String::from_utf8_lossy(&buf[..n]);
                            let first_line = raw.lines().next().unwrap_or("");
                            let (status, headers, body) = mock_http_payload(first_line);
                            write_http_response(&mut conn, status, headers, &body).await;
                        }
                    });
                }
            }
        }
    });

    (
        podpane_engine::transport::NamedPipeConnector::new(pipe_name),
        requests,
        shutdown_tx,
    )
}

#[cfg(unix)]
fn spawn_mock_engine_server() -> (
    podpane_engine::transport::UnixSocketConnector,
    Arc<AtomicUsize>,
    oneshot::Sender<()>,
) {
    use tokio::net::UnixListener;

    let id = PIPE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let sock_path =
        std::env::temp_dir().join(format!("podpane-test-{}-{id}.sock", std::process::id()));
    let _ = std::fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path).unwrap();
    let requests = Arc::new(AtomicUsize::new(0));
    let requests_bg = Arc::clone(&requests);
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let cleanup_path = sock_path.clone();

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                res = listener.accept() => {
                    if let Ok((mut conn, _)) = res {
                        let req_counter = Arc::clone(&requests_bg);
                        tokio::spawn(async move {
                            let mut buf = vec![0_u8; 4096];
                            if let Ok(n) = conn.read(&mut buf).await
                                && n > 0
                            {
                                req_counter.fetch_add(1, Ordering::SeqCst);
                                let raw = String::from_utf8_lossy(&buf[..n]);
                                let first_line = raw.lines().next().unwrap_or("");
                                let (status, headers, body) = mock_http_payload(first_line);
                                write_http_response(&mut conn, status, headers, &body).await;
                            }
                        });
                    }
                }
            }
        }
        let _ = std::fs::remove_file(cleanup_path);
    });

    (
        podpane_engine::transport::UnixSocketConnector::new(sock_path),
        requests,
        shutdown_tx,
    )
}

#[tokio::test]
async fn http_engine_decodes_containers_inspect_logs_and_events() {
    let (connector, _requests, shutdown) = spawn_mock_engine_server();
    let client = HttpEngineClient::new(connector, RuntimeKind::Docker);
    let engine = GuardedEngine::new(client, "local-test", WriteLockMode::UnlockedSession);

    let ping = engine.ping().await.unwrap();
    assert_eq!(ping.runtime, RuntimeKind::PodmanRootless);
    assert_eq!(ping.api_version.as_deref(), Some("5.3.0"));

    let containers = engine.list_containers(true).await.unwrap();
    assert_eq!(containers.len(), 1);
    assert_eq!(containers[0].name, "api-gateway");
    assert_eq!(containers[0].stack.as_deref(), Some("web-stack"));
    assert_eq!(containers[0].state, ContainerState::Running);

    let inspect = engine
        .inspect_container(&ContainerId::new("abc123def456"))
        .await
        .unwrap();
    assert_eq!(inspect.working_dir, "/app");
    assert_eq!(
        inspect.env.get("API_SECRET").map(String::as_str),
        Some("super-secret")
    );

    let logs = engine
        .container_logs(&ContainerId::new("abc123def456"), LogOptions::default())
        .await
        .unwrap();
    assert_eq!(logs, vec!["listening on :8080", "warn: high latency"]);

    let events = engine.stream_events(Some(10)).await.unwrap();
    assert_eq!(events.len(), 2);
    // Events are sorted newest-first (t=1700000120 before t=1700000100).
    assert_eq!(events[0].actor_name, "worker");
    assert_eq!(events[0].action, "die");
    assert_eq!(events[1].actor_name, "api-gateway");
    assert_eq!(events[1].action, "start");

    let _ = shutdown.send(());
}

#[tokio::test]
async fn guarded_engine_blocks_mutations_with_zero_requests_in_safe_mode() {
    let (connector, requests, shutdown) = spawn_mock_engine_server();
    let client = HttpEngineClient::new(connector, RuntimeKind::Docker);
    let engine = GuardedEngine::new(client, "prod-sgp-01", WriteLockMode::ReadOnly);

    let cid = ContainerId::new("abc123def456");
    let stop_err = engine.stop_container(&cid, Some(10)).await.unwrap_err();
    assert!(matches!(stop_err, EngineError::WriteLocked { .. }));
    let rm_err = engine
        .remove_container(&cid, true, false, false)
        .await
        .unwrap_err();
    assert!(matches!(rm_err, EngineError::WriteLocked { .. }));
    assert_eq!(requests.load(Ordering::SeqCst), 0);

    engine.unlock_session();
    engine.stop_container(&cid, Some(10)).await.unwrap();
    assert_eq!(requests.load(Ordering::SeqCst), 1);

    let _ = shutdown.send(());
}

#[test]
fn doctor_classifies_all_six_failure_conditions() {
    let d1 = diagnose_error(
        "Local Docker",
        "/var/run/docker.sock",
        "Permission denied (os error 13)",
        None,
        None,
    );
    assert_eq!(d1.code, "DOCKER_SOCKET_PERMISSION");
    assert_eq!(
        d1.suggested_fix.as_deref(),
        Some("sudo usermod -aG docker $USER && newgrp docker")
    );

    let wsl_podman = WslProbeResult::new("Fedora-41", true, false, None);
    let d2 = diagnose_error(
        "Fedora 41",
        "wsl://Fedora-41/run/user/1000/podman/podman.sock",
        "ENOENT: podman socket missing",
        Some(&wsl_podman),
        None,
    );
    assert_eq!(d2.code, "WSL_PODMAN_SOCKET_INACTIVE");
    assert_eq!(
        d2.suggested_fix.as_deref(),
        Some("systemctl --user enable --now podman.socket")
    );

    let wsl_no_systemd = WslProbeResult::new("Ubuntu-24.04", false, false, None);
    let d3 = diagnose_error(
        "Ubuntu 24.04",
        "wsl://Ubuntu-24.04/var/run/docker.sock",
        "connection refused",
        Some(&wsl_no_systemd),
        None,
    );
    assert_eq!(d3.code, "WSL_SYSTEMD_DISABLED");
    assert!(
        d3.suggested_fix
            .as_deref()
            .unwrap()
            .contains("systemd=true")
    );

    let d4 = diagnose_error(
        "Ubuntu-24.04",
        "wsl://Ubuntu-24.04/var/run/docker.sock",
        "WSL distro is stopped",
        None,
        None,
    );
    assert_eq!(d4.code, "WSL_DISTRO_STOPPED");

    let d5 = diagnose_error(
        "prod-sgp-01",
        "ssh://deploy@198.51.100.10:22/var/run/docker.sock",
        "EACCES: permission denied",
        None,
        Some("deploy"),
    );
    assert_eq!(d5.code, "SSH_SOCKET_PERMISSION");
    assert_eq!(
        d5.suggested_fix.as_deref(),
        Some("sudo usermod -aG docker deploy")
    );

    let d6 = diagnose_error(
        "prod-sgp-01",
        "ssh://deploy@198.51.100.10:22/var/run/docker.sock",
        "AuthenticationFailed: publickey rejected",
        None,
        Some("deploy"),
    );
    assert_eq!(d6.code, "SSH_AUTH_FAILED");
}

#[test]
fn known_hosts_verifies_plaintext_hashed_tofu_and_mismatch() {
    let key_b64 = STANDARD.encode(b"ssh-ed25519-sample-key-material-01");
    let other_b64 = STANDARD.encode(b"ssh-ed25519-tampered-key-material-99");

    // Plaintext + custom port
    let contents = format!(
        "example.internal ssh-ed25519 {key_b64}\n[bastion.internal]:2222 ssh-ed25519 {key_b64}\n"
    );
    assert_eq!(
        verify_known_hosts_str(&contents, "example.internal", 22, "ssh-ed25519", &key_b64).unwrap(),
        HostKeyStatus::Trusted
    );
    assert_eq!(
        verify_known_hosts_str(&contents, "bastion.internal", 2222, "ssh-ed25519", &key_b64)
            .unwrap(),
        HostKeyStatus::Trusted
    );

    // OpenSSH |1| hashed entry
    let salt = b"random-salt-value-20";
    let mut mac = Hmac::<Sha1>::new_from_slice(salt).unwrap();
    mac.update(b"hashed.example.org");
    let hashed_host = format!(
        "|1|{}|{}",
        STANDARD.encode(salt),
        STANDARD.encode(mac.finalize().into_bytes())
    );
    let hashed_contents = format!("{hashed_host} ssh-ed25519 {key_b64}\n");
    assert_eq!(
        verify_known_hosts_str(
            &hashed_contents,
            "hashed.example.org",
            22,
            "ssh-ed25519",
            &key_b64
        )
        .unwrap(),
        HostKeyStatus::Trusted
    );

    // Unknown -> Mismatch -> Save round-trip
    assert!(matches!(
        verify_known_hosts_str(&contents, "new-host.internal", 22, "ssh-ed25519", &key_b64)
            .unwrap(),
        HostKeyStatus::Unknown { .. }
    ));
    assert!(matches!(
        verify_known_hosts_str(&contents, "example.internal", 22, "ssh-ed25519", &other_b64)
            .unwrap(),
        HostKeyStatus::Mismatch { line: 1, .. }
    ));

    let temp_dir = std::env::temp_dir().join(format!("podpane-kh-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    let kh_path = temp_dir.join("known_hosts");
    trust_and_save_host_key(&kh_path, "new-host.internal", 2222, "ssh-ed25519", &key_b64).unwrap();
    assert_eq!(
        verify_known_hosts_file(&kh_path, "new-host.internal", 2222, "ssh-ed25519", &key_b64)
            .unwrap(),
        HostKeyStatus::Trusted
    );
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn pty_multiplexer_persists_sessions_and_masks_secrets() {
    let host = HostId::new("local");
    let mut mux = SessionMultiplexer::new(100);

    let shell = SessionKey::new(host.clone(), SessionKind::ContainerShell, "api");
    let logs = SessionKey::new(host.clone(), SessionKind::ContainerLogs, "api");
    let env = SessionKey::new(host, SessionKind::EnvInspector, "api");

    mux.open_or_focus(shell.clone(), "api (sh)");
    for i in 0..120 {
        mux.push_line(&shell, format!("line-{i}"));
    }
    mux.open_or_focus(logs.clone(), "Logs · api");
    mux.open_or_focus(env.clone(), "Env · api");
    mux.set_env_entries(
        &env,
        vec![
            EnvEntry::new("PORT", "8080"),
            EnvEntry::new("DATABASE_PASSWORD", "s3cr3t-value"),
        ],
    );

    assert_eq!(mux.sessions().len(), 3);
    assert_eq!(mux.sessions()[0].scrollback.len(), 100);
    assert_eq!(
        mux.sessions()[0].scrollback.front().map(String::as_str),
        Some("line-20")
    );

    assert_eq!(mux.sessions()[2].env_entries[0].display_value(), "8080");
    assert_eq!(mux.sessions()[2].env_entries[1].display_value(), "••••••••");
    mux.toggle_env_reveal(&env, "DATABASE_PASSWORD");
    assert_eq!(
        mux.sessions()[2].env_entries[1].display_value(),
        "s3cr3t-value"
    );

    assert!(mux.close(&logs));
    assert_eq!(mux.sessions().len(), 2);
    mux.close_all();
    assert!(mux.sessions().is_empty());
}

#[tokio::test]
async fn phase4_crud_inspect_diff_and_cli_interop() {
    let (connector, requests, shutdown) = spawn_mock_engine_server();
    let client = HttpEngineClient::new(connector, RuntimeKind::Docker);
    let guarded = GuardedEngine::new(client, "prod-host", WriteLockMode::ReadOnly);

    let cid = ContainerId::new("abc123def456");
    let img_id = ImageId("sha256:api".to_string());

    // Read-only inspect works in Safe Mode, while mutations send 0 HTTP requests.
    let diff = guarded.container_changes(&cid).await.unwrap();
    assert_eq!(diff.len(), 3);
    assert_eq!(diff[0].kind, WritableDiffKind::Added);
    assert_eq!(diff[1].kind, WritableDiffKind::Modified);
    assert_eq!(diff[2].kind, WritableDiffKind::Deleted);

    let img_inspect = guarded.inspect_image(&img_id).await.unwrap();
    assert_eq!(img_inspect.os, "linux");
    let layers = guarded.image_history(&img_id).await.unwrap();
    assert_eq!(layers.len(), 2);

    let baseline = requests.load(Ordering::SeqCst);
    assert!(matches!(
        guarded.pull_image("nginx:alpine", None).await.unwrap_err(),
        EngineError::WriteLocked { .. }
    ));
    assert!(matches!(
        guarded
            .create_volume("app_data", "local")
            .await
            .unwrap_err(),
        EngineError::WriteLocked { .. }
    ));
    assert!(matches!(
        guarded
            .create_network(CreateNetworkSpec {
                name: "app_net".to_string(),
                driver: "bridge".to_string(),
                subnet: Some("172.24.0.0/16".to_string()),
                gateway: Some("172.24.0.1".to_string()),
                internal: true,
                enable_ipv6: false,
            })
            .await
            .unwrap_err(),
        EngineError::WriteLocked { .. }
    ));
    assert_eq!(requests.load(Ordering::SeqCst), baseline);

    guarded.unlock_session();
    guarded
        .pull_image("nginx:alpine", Some("linux/amd64"))
        .await
        .unwrap();
    let vol = guarded.create_volume("app_data", "local").await.unwrap();
    assert_eq!(vol.name, "app_data");
    let nid = guarded
        .create_network(CreateNetworkSpec {
            name: "app_net".to_string(),
            driver: "bridge".to_string(),
            subnet: None,
            gateway: None,
            internal: false,
            enable_ipv6: false,
        })
        .await
        .unwrap();
    assert_eq!(nid, NetworkId("net-custom-1".to_string()));
    guarded.connect_network(&nid, &cid).await.unwrap();
    guarded.disconnect_network(&nid, &cid).await.unwrap();

    let inspect = guarded.inspect_container(&cid).await.unwrap();
    let cli = reconstruct_run_command(&inspect, RuntimeKind::PodmanRootless);
    assert!(cli.starts_with("podman run -d --name"));
    assert!(cli.contains("ghcr.io/podpane/api:1.2.0"));
    assert_eq!(
        ssh_port_forward_command("deploy", "198.51.100.10", 22, 5432, 5432),
        "ssh -N -L 127.0.0.1:5432:127.0.0.1:5432 'deploy@198.51.100.10'"
    );

    let _ = shutdown.send(());
}

#[tokio::test]
async fn phase5_podman_pods_kube_and_systemd_safe_mode() {
    let (connector, requests, shutdown) = spawn_mock_engine_server();
    let client = HttpEngineClient::new(connector, RuntimeKind::PodmanRootless);
    let guarded = GuardedEngine::new(client, "prod-podman", WriteLockMode::ReadOnly);

    let pods = guarded.list_pods().await.unwrap();
    assert_eq!(pods.len(), 1);
    assert_eq!(pods[0].name, "web-pod");
    let kube = guarded
        .generate_kube_yaml(&PodId("pod-web".to_string()))
        .await
        .unwrap();
    assert!(kube.contains("kind: Pod"));

    let baseline = requests.load(Ordering::SeqCst);
    assert!(matches!(
        guarded
            .create_pod(CreatePodSpec {
                name: "new-pod".to_string(),
                publish_ports: vec![],
                share_namespaces: vec!["net".to_string()],
            })
            .await
            .unwrap_err(),
        EngineError::WriteLocked { .. }
    ));
    assert!(matches!(
        guarded
            .play_kube_yaml("apiVersion: v1\nkind: Pod\n", false, true)
            .await
            .unwrap_err(),
        EngineError::WriteLocked { .. }
    ));
    assert_eq!(requests.load(Ordering::SeqCst), baseline);

    assert!(matches!(
        build_systemctl_command(
            SystemdScope::UserRootless,
            SystemdAction::Start,
            Some("api.service"),
            WriteLockMode::ReadOnly,
            "prod-podman",
        )
        .unwrap_err(),
        EngineError::WriteLocked { .. }
    ));
    assert!(matches!(
        build_save_quadlet_path(
            SystemdScope::UserRootless,
            "api.container",
            WriteLockMode::ReadOnly,
            "prod-podman",
        )
        .unwrap_err(),
        EngineError::WriteLocked { .. }
    ));

    guarded.unlock_session();
    let created = guarded
        .create_pod(CreatePodSpec {
            name: "new-pod".to_string(),
            publish_ports: vec![],
            share_namespaces: vec!["net".to_string()],
        })
        .await
        .unwrap();
    assert_eq!(created, PodId("pod-new-1".to_string()));
    guarded
        .pod_action(&created, PodAction::Start)
        .await
        .unwrap();
    guarded.remove_pod(&created, true).await.unwrap();

    let cmd = build_systemctl_command(
        SystemdScope::UserRootless,
        SystemdAction::Start,
        Some("api.service"),
        WriteLockMode::UnlockedSession,
        "prod-podman",
    )
    .unwrap();
    assert_eq!(cmd, "systemctl --user start -- 'api.service'");
    let jnl = build_journalctl_command(SystemdScope::SystemRootful, "web.service", 200).unwrap();
    assert_eq!(jnl, "journalctl -u 'web.service' -n 200 -f -o short-iso");

    let _ = shutdown.send(());
}

#[test]
fn phase6_zip_security_file_policy_prune_and_topology() {
    assert_eq!(
        validate_zip_entry_path("dist/assets/app.js").unwrap(),
        "dist/assets/app.js"
    );
    assert!(validate_zip_entry_path("../../etc/passwd").is_err());
    assert!(validate_zip_entry_path("/etc/shadow").is_err());
    assert!(validate_zip_entry_path("C:\\Windows\\system32\\cmd.exe").is_err());

    let nginx_df = generate_static_dockerfile(&StaticSiteSpec::default());
    assert!(nginx_df.contains("FROM nginx:1.27-alpine"));
    assert!(nginx_df.contains("try_files $uri $uri/ /index.html;"));

    let caddy_df = generate_static_dockerfile(&StaticSiteSpec {
        runtime: StaticRuntime::CaddyAlpine,
        app_port: 80,
        spa_fallback: false,
        gzip_enabled: false,
    });
    assert!(caddy_df.contains("FROM caddy:2-alpine"));
    assert!(caddy_df.contains("EXPOSE 80"));

    assert_eq!(
        check_stack_file_editable(b"services:\n  api:\n"),
        FileEditability::Editable
    );
    let oversized = vec![b'a'; MAX_EDITABLE_FILE_BYTES + 1];
    assert!(matches!(
        check_stack_file_editable(&oversized),
        FileEditability::TooLarge { .. }
    ));
    assert_eq!(
        check_stack_file_editable(b"ELF\0binary"),
        FileEditability::BinaryOrInvalidUtf8
    );

    let locked = WriteLockGuard::new(WriteLockMode::ReadOnly);
    assert!(matches!(
        build_compose_command(
            locked,
            "prod-01",
            RuntimeKind::Docker,
            "/srv/web",
            "web-stack",
            ComposeAction::Up,
        ),
        Err(EngineError::WriteLocked { .. })
    ));
    assert!(
        build_compose_command(
            locked,
            "prod-01",
            RuntimeKind::Docker,
            "/srv/web",
            "web-stack",
            ComposeAction::Ps,
        )
        .is_ok()
    );
    assert!(matches!(
        build_git_clone_command(
            locked,
            "prod-01",
            "https://github.com/podpane/stack.git",
            Some("main"),
            "/srv/stack",
        ),
        Err(EngineError::WriteLocked { .. })
    ));

    let unlocked = WriteLockGuard::new(WriteLockMode::UnlockedSession);
    let up_cmd = build_compose_command(
        unlocked,
        "prod-01",
        RuntimeKind::PodmanRootless,
        "/srv/web's",
        "web_stack",
        ComposeAction::Up,
    )
    .unwrap();
    assert!(up_cmd.contains("podman compose"));
    assert!(up_cmd.contains("up -d --remove-orphans"));

    let clone_cmd = build_git_clone_command(
        unlocked,
        "prod-01",
        "https://github.com/podpane/stack.git",
        Some("main"),
        "/srv/stack",
    )
    .unwrap();
    assert!(clone_cmd.contains("git clone --branch 'main' --single-branch"));
    assert!(
        build_git_clone_command(unlocked, "prod-01", "file:///etc/passwd", None, "/tmp/x").is_err()
    );

    let rebuild_cmd = build_git_pull_rebuild_command(
        unlocked,
        "prod-01",
        RuntimeKind::Docker,
        "/srv/stack",
        Some("main"),
        "web_stack",
    )
    .unwrap();
    assert!(rebuild_cmd.contains("git pull --ff-only origin 'main'"));
    assert!(rebuild_cmd.contains("docker compose -p 'web_stack' up -d --build"));

    let mut api = ContainerSummary::new(
        ContainerId::new("c1"),
        "api",
        "ghcr.io/podpane/api:1.4.2",
        ContainerState::Running,
    );
    api.stack = Some("web-stack".to_string());
    api.ports.push(PortBinding::new(8080, 8080, "tcp"));

    let stopped = ContainerSummary::new(
        ContainerId::new("c2"),
        "migrator",
        "alpine:latest",
        ContainerState::Exited {
            exit_code: 0,
            oom_killed: false,
        },
    );

    let mut dangling =
        ImageSummary::new(ImageId("img1".to_string()), "<none>", "<none>", 150_000_000);
    dangling.dangling = true;

    let mut unused_vol = VolumeSummary::new("orphan_data", "local", "/var/lib/volumes/orphan_data");
    unused_vol.size_bytes = Some(40_000_000);

    let mut used_vol = VolumeSummary::new("db_data", "local", "/var/lib/volumes/db_data");
    used_vol.attached_to = vec!["api".to_string()];

    let mut net = NetworkSummary::new(
        NetworkId("net1".to_string()),
        "web_net",
        NetworkDriver::Bridge,
    );
    net.attached.push(podpane_core::model::AttachedEndpoint {
        container_id: "c1".to_string(),
        container_name: "api".to_string(),
        ipv4_address: Some("172.18.0.2".to_string()),
        ipv6_address: None,
        mac_address: None,
    });

    let mut pod = PodSummary::new(PodId("pod1".to_string()), "web-pod", "Running");
    pod.ports = vec!["127.0.0.1:8080:8080".to_string()];
    pod.container_count = 2;

    let mut q1 = QuadletUnit::new(
        "api.container",
        QuadletKind::Container,
        "api.service",
        SystemdScope::UserRootless,
    );
    q1.active_state = SystemdActiveState::ActiveRunning;
    let q2 = QuadletUnit::new(
        "web.network",
        QuadletKind::Network,
        "web-network.service",
        SystemdScope::UserRootless,
    );

    let snapshot = HostSnapshot {
        host_id: HostId::new("h1"),
        status: HostStatus::Connected { rtt_ms: Some(1) },
        runtime: RuntimeKind::PodmanRootless,
        runtime_version: Some("Podman 5.3".to_string()),
        containers: vec![api, stopped],
        images: vec![dangling],
        volumes: vec![unused_vol, used_vol],
        networks: vec![net],
        pods: vec![pod],
        quadlets: vec![q1, q2],
        linger_status: LingerStatus::Enabled,
        telemetry: HostTelemetry::default(),
        diagnostic: None,
        resolved_socket_path: None,
        storage_breakdown: Default::default(),
        top_processes: Vec::new(),
        engine_events: Vec::new(),
    };

    let plan = calculate_dry_run_prune(
        &snapshot,
        PruneFilterOptions {
            dangling_images: true,
            unused_images: false,
            stopped_containers: true,
            unused_volumes: true,
            build_cache_bytes: 10_000_000,
        },
    );
    assert_eq!(plan.reclaimable_bytes, 200_000_000);
    assert_eq!(plan.target_images, vec!["<none>:<none>"]);
    assert_eq!(plan.target_containers, vec!["migrator"]);
    assert_eq!(plan.target_volumes, vec!["orphan_data"]);

    for mode in [
        TopologyMode::Compose,
        TopologyMode::Pod,
        TopologyMode::Quadlet,
    ] {
        let graph = build_topology_graph(mode, &snapshot);
        assert!(!graph.nodes.is_empty());
        assert!(!graph.edges.is_empty());
        for col in [
            TopologyColumn::Entry,
            TopologyColumn::Compute,
            TopologyColumn::Infra,
        ] {
            let mut col_nodes: Vec<_> = graph.nodes.iter().filter(|n| n.column == col).collect();
            col_nodes.sort_by(|a, b| a.y.total_cmp(&b.y));
            for pair in col_nodes.windows(2) {
                assert!(pair[0].y + pair[0].height <= pair[1].y);
            }
        }
    }

    let compose_graph = build_topology_graph(TopologyMode::Compose, &snapshot);
    let connected = compose_graph.connected_node_ids("svc:api");
    assert!(connected.contains("ingress:api"));
    assert!(connected.contains("net:web_net"));
    assert!(connected.contains("vol:db_data"));
}

#[test]
fn engine_manager_missing_socket_and_timeout_diagnostic() {
    let manager = podpane_engine::EngineManager::new().unwrap();
    assert!(manager.op_timeout_secs >= 3);

    let missing_host = podpane_core::model::HostProfile::new(
        HostId::new("missing-local"),
        "Missing Socket",
        RuntimeKind::Docker,
        podpane_core::model::HostTransport::LocalUnixSocket {
            path: std::path::PathBuf::from("/nonexistent/podpane-missing-docker.sock"),
        },
    );
    let snap = manager.probe_and_snapshot(&missing_host);
    assert!(matches!(snap.status, HostStatus::Error(_)));
    assert!(snap.diagnostic.is_some());

    let timeout_diag = diagnose_error(
        "prod-ssh",
        "ssh://deploy@198.51.100.10:22",
        "Engine connection timed out after 10s; check daemon socket, WSL distro, or SSH host reachability.",
        None,
        Some("deploy"),
    );
    assert!(!timeout_diag.title.is_empty());
    assert!(!timeout_diag.raw_message.is_empty());
}

#[test]
fn updater_compares_semver_and_handles_github_payload() {
    use podpane_engine::{
        GITHUB_RELEASES_LATEST_URL, UpdateCheckOutcome, compare_release_version, parse_semver,
    };

    assert_eq!(
        GITHUB_RELEASES_LATEST_URL,
        "https://api.github.com/repos/ijon6k/podpane/releases/latest"
    );
    assert_eq!(parse_semver("0.1.0"), Some((0, 1, 0)));
    assert_eq!(parse_semver("v1.2.3-rc.1"), Some((1, 2, 3)));
    assert_eq!(parse_semver("invalid"), None);

    assert_eq!(
        compare_release_version("0.1.0", "v0.1.0", None).unwrap(),
        UpdateCheckOutcome::UpToDate {
            current: "0.1.0".to_string(),
            latest: "0.1.0".to_string(),
        }
    );
    assert_eq!(
        compare_release_version(
            "0.1.0",
            "v0.2.0",
            Some("https://github.com/ijon6k/podpane/releases/tag/v0.2.0".to_string()),
        )
        .unwrap(),
        UpdateCheckOutcome::UpdateAvailable {
            current: "0.1.0".to_string(),
            latest: "0.2.0".to_string(),
            release_url: "https://github.com/ijon6k/podpane/releases/tag/v0.2.0".to_string(),
        }
    );
    assert!(compare_release_version("0.1.0", "not-a-tag", None).is_err());
}

#[test]
fn ssh_runtime_credentials_debug_redacts_secrets() {
    use podpane_core::model::SshAuthMethod;
    use podpane_engine::SshRuntimeCredentials;
    use zeroize::Zeroizing;

    let creds = SshRuntimeCredentials {
        method: SshAuthMethod::Password,
        passphrase: Some(Zeroizing::new("super-secret-passphrase".to_string())),
        password: Some(Zeroizing::new("super-secret-password".to_string())),
    };
    let rendered = format!("{creds:?}");
    assert!(rendered.contains("[REDACTED]"));
    assert!(!rendered.contains("super-secret-passphrase"));
    assert!(!rendered.contains("super-secret-password"));
}

#[test]
fn ssh_classify_key_load_error_messages() {
    use std::path::Path;

    use podpane_engine::ssh::session::classify_key_load_error;

    let key = Path::new("/home/deploy/.ssh/id_ed25519");

    let missing = classify_key_load_error(key, false, "No such file or directory (os error 2)");
    assert!(missing.to_string().contains("not found"));

    let needs_pp = classify_key_load_error(key, false, "KeyIsEncrypted");
    assert!(needs_pp.to_string().contains("requires a passphrase"));

    let bad_pp = classify_key_load_error(key, true, "failed to decrypt private key cipher");
    assert!(bad_pp.to_string().contains("incorrect passphrase"));
}

#[test]
fn engine_manager_stores_ephemeral_ssh_credentials_in_memory() {
    use podpane_core::model::SshAuthMethod;
    use podpane_engine::{EngineManager, SshRuntimeCredentials};
    use zeroize::Zeroizing;

    let manager = EngineManager::new().unwrap();
    let host_id = HostId::new("ssh:home-srv");
    let creds = SshRuntimeCredentials {
        method: SshAuthMethod::Password,
        passphrase: None,
        password: Some(Zeroizing::new("ephemeral-only-secret".to_string())),
    };
    manager
        .set_ssh_credentials(&host_id, "home-srv", None, creds, false)
        .unwrap();
    assert!(manager.has_ephemeral_credentials(&host_id));
}

#[test]
fn ssh_default_auto_key_candidates_returns_ed25519_then_rsa() {
    use podpane_engine::ssh::session::default_auto_key_candidates;
    use podpane_platform::ssh::default_ssh_dir;

    if default_ssh_dir().is_some() {
        let candidates = default_auto_key_candidates();
        assert_eq!(candidates.len(), 2);
        assert!(candidates[0].ends_with("id_ed25519"));
        assert!(candidates[1].ends_with("id_rsa"));
    }
}

#[test]
fn wsl_and_ssh_fallback_chains_and_diagnostics() {
    use podpane_engine::ssh::{HostKeyStatus, verify_known_hosts_str};
    use podpane_engine::transport::ssh::{
        RemoteSocketProbe, dial_stdio_fallback_commands, parse_remote_socket_probe_output,
    };
    use podpane_engine::transport::wsl::build_wsl_relay_command;

    let podman_relay = build_wsl_relay_command("/run/user/1000/podman/podman.sock");
    assert!(podman_relay.contains("socat STDIO"));
    assert!(podman_relay.contains("python3"));
    assert!(podman_relay.contains("podman system dial-stdio"));
    assert!(podman_relay.contains("docker system dial-stdio"));

    assert_eq!(
        parse_remote_socket_probe_output(
            "PODMAN_UID=/run/user/1000/podman/podman.sock\nDOCKER_ROOTFUL=/var/run/docker.sock\n"
        ),
        RemoteSocketProbe::Accessible {
            path: "/run/user/1000/podman/podman.sock".to_string(),
            runtime: RuntimeKind::PodmanRootless,
        }
    );
    assert_eq!(
        parse_remote_socket_probe_output("DOCKER_ROOTFUL=/var/run/docker.sock\n"),
        RemoteSocketProbe::Accessible {
            path: "/var/run/docker.sock".to_string(),
            runtime: RuntimeKind::Docker,
        }
    );
    assert_eq!(
        parse_remote_socket_probe_output("DOCKER_PERM_DENIED=/var/run/docker.sock\n"),
        RemoteSocketProbe::PermissionDenied {
            path: "/var/run/docker.sock".to_string(),
            runtime: RuntimeKind::Docker,
        }
    );
    assert_eq!(
        parse_remote_socket_probe_output(""),
        RemoteSocketProbe::NotFound
    );

    let kh = "192.168.1.44 ssh-rsa AAAA";
    assert_eq!(
        verify_known_hosts_str(kh, "192.168.1.44", 22, "rsa-sha2-512", "AAAA").unwrap(),
        HostKeyStatus::Trusted
    );

    assert_eq!(
        dial_stdio_fallback_commands(true),
        ["podman system dial-stdio", "docker system dial-stdio"]
    );
    assert_eq!(
        dial_stdio_fallback_commands(false),
        ["docker system dial-stdio", "podman system dial-stdio"]
    );

    let probe = WslProbeResult::new("FedoraLinux-44", true, false, None).with_details(None, true);
    let diag = diagnose_error(
        "FedoraLinux-44",
        "wsl://FedoraLinux-44/var/run/docker.sock",
        "No accessible container socket found; podman user socket is inactive",
        Some(&probe),
        None,
    );
    assert_eq!(diag.code, "WSL_PODMAN_SOCKET_INACTIVE");
    assert_eq!(
        diag.suggested_fix.as_deref(),
        Some("systemctl --user enable --now podman.socket")
    );
}

#[derive(Debug)]
struct MockKeepAliveConnector {
    connect_calls: Arc<AtomicUsize>,
    stream: tokio::sync::Mutex<Option<tokio::io::DuplexStream>>,
}

#[async_trait::async_trait]
impl podpane_engine::transport::StreamConnector for MockKeepAliveConnector {
    async fn connect(
        &self,
    ) -> Result<Box<dyn podpane_engine::transport::AsyncEngineStream>, EngineError> {
        self.connect_calls.fetch_add(1, Ordering::SeqCst);
        let stream = self
            .stream
            .lock()
            .await
            .take()
            .ok_or_else(|| EngineError::Transport("mock stream exhausted".to_string()))?;
        Ok(Box::new(stream))
    }

    fn endpoint_label(&self) -> String {
        "mock://keepalive".to_string()
    }
}

#[tokio::test]
async fn http_client_reuses_keep_alive_connection_and_decodes_container_top() {
    let (client_stream, mut server_stream) = tokio::io::duplex(8192);
    let connect_calls = Arc::new(AtomicUsize::new(0));
    let connector = MockKeepAliveConnector {
        connect_calls: Arc::clone(&connect_calls),
        stream: tokio::sync::Mutex::new(Some(client_stream)),
    };

    let server_task = tokio::spawn(async move {
        let mut buf = [0_u8; 4096];
        let mut pending = String::new();
        for _ in 0..2 {
            while !pending.contains("\r\n\r\n") {
                let n = server_stream.read(&mut buf).await.unwrap();
                if n == 0 {
                    return;
                }
                pending.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
            let end_idx = pending.find("\r\n\r\n").unwrap() + 4;
            let req = pending[..end_idx].to_string();
            pending.drain(..end_idx);

            let first_line = req.lines().next().unwrap_or("");
            let (status, extra_headers, body) = if first_line.starts_with("GET /_ping") {
                ("200 OK", "Server: Libpod/5.8.9\r\n", b"OK".to_vec())
            } else if first_line.starts_with("GET /v4.0.0/libpod/containers/c1/top")
                || first_line.starts_with("GET /containers/c1/top")
            {
                let json = r#"{"Titles":["USER","PID","%CPU","%MEM","COMMAND"],"Processes":[["root","42","1.5","0.8","nginx -g daemon off;"]]}"#;
                (
                    "200 OK",
                    "Content-Type: application/json\r\n",
                    json.as_bytes().to_vec(),
                )
            } else {
                ("404 Not Found", "", b"not found".to_vec())
            };

            let resp = format!(
                "HTTP/1.1 {status}\r\n{extra_headers}Content-Length: {}\r\nConnection: keep-alive\r\n\r\n",
                body.len()
            );
            server_stream.write_all(resp.as_bytes()).await.unwrap();
            server_stream.write_all(&body).await.unwrap();
            server_stream.flush().await.unwrap();
        }
    });

    let client = HttpEngineClient::new(connector, RuntimeKind::PodmanRootless);
    let ping = client.ping().await.unwrap();
    assert_eq!(ping.runtime, RuntimeKind::PodmanRootless);

    let procs = client
        .container_top(&ContainerId::new("c1"), "web")
        .await
        .unwrap();
    assert_eq!(procs.len(), 1);
    assert_eq!(procs[0].container_name, "web");
    assert_eq!(procs[0].pid, "42");
    assert_eq!(procs[0].user, "root");
    assert_eq!(procs[0].cpu, "1.5");
    assert_eq!(procs[0].memory, "0.8");
    assert_eq!(procs[0].command, "nginx -g daemon off;");

    assert_eq!(connect_calls.load(Ordering::SeqCst), 1);
    drop(client);
    server_task.await.unwrap();
}

#[test]
fn host_fs_guardrails_block_binaries_keys_and_oversized_while_allowing_small_configs() {
    use podpane_engine::http_engine::{parse_engine_host_info, parse_libpod_bulk_stats};
    use podpane_engine::{
        MAX_STACK_TEXT_FILE_BYTES, StackFileGuardrail, classify_stack_file,
        collect_importable_local_stack_files, cpu_percent_from_ticks, create_local_stack_directory,
        is_allowed_stack_text_file, load_local_stack_workspace, parse_browse_dir_output,
        parse_linux_host_metrics_output, parse_load_workspace_output, validate_stack_file_name,
    };
    use serde_json::json;

    // Allowlist / blocklist filename checks
    assert!(is_allowed_stack_text_file("compose.yml"));
    assert!(is_allowed_stack_text_file(".env"));
    assert!(is_allowed_stack_text_file(".env.production"));
    assert!(is_allowed_stack_text_file("README.md"));
    assert!(is_allowed_stack_text_file("notes.txt"));
    assert!(is_allowed_stack_text_file("nginx.conf"));
    assert!(is_allowed_stack_text_file("Dockerfile"));
    assert!(!is_allowed_stack_text_file("cache.sqlite"));
    assert!(!is_allowed_stack_text_file("backup.tar.gz"));
    assert!(!is_allowed_stack_text_file("app.exe"));
    assert!(!is_allowed_stack_text_file("id_ed25519"));
    assert!(!is_allowed_stack_text_file("priv.pem"));
    assert!(!is_allowed_stack_text_file("../escape.yml"));
    assert!(validate_stack_file_name("../bad.yml").is_err());
    assert!(validate_stack_file_name("secret.key").is_err());

    assert_eq!(
        classify_stack_file("huge.txt", (MAX_STACK_TEXT_FILE_BYTES + 1) as u64, None),
        StackFileGuardrail::BlockedTooLarge {
            size_bytes: (MAX_STACK_TEXT_FILE_BYTES + 1) as u64,
            max_bytes: MAX_STACK_TEXT_FILE_BYTES,
        }
    );
    assert_eq!(
        classify_stack_file("weird.txt", 4, Some(&[0x41, 0x00, 0x42, 0x43])),
        StackFileGuardrail::BlockedBinary
    );

    let root = std::env::temp_dir().join(format!("podpane-hostfs-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let ro_guard = WriteLockGuard::new(WriteLockMode::ReadOnly);
    assert!(matches!(
        create_local_stack_directory(
            ro_guard,
            "local",
            &root.display().to_string(),
            &[("compose.yml".to_string(), "services: {}".to_string())]
        ),
        Err(EngineError::WriteLocked { .. })
    ));

    let rw_guard = WriteLockGuard::new(WriteLockMode::UnlockedSession);
    let created = create_local_stack_directory(
        rw_guard,
        "local",
        &root.display().to_string(),
        &[
            (
                "compose.yml".to_string(),
                "services:\n  web:\n    image: nginx:alpine\n".to_string(),
            ),
            (".env".to_string(), "PORT=8080\n".to_string()),
            ("nginx.conf".to_string(), "server {}\n".to_string()),
            ("README.md".to_string(), "# Demo Stack\n".to_string()),
        ],
    )
    .unwrap();
    assert_eq!(created.files.len(), 4);

    // Drop binary, SSH key, and oversized (>256 KB) files into the directory directly.
    std::fs::write(root.join("cache.sqlite"), b"SQLite format 3\x00binary").unwrap();
    std::fs::write(root.join("id_rsa"), b"PRIVATE KEY DO NOT READ").unwrap();
    std::fs::write(
        root.join("huge.txt"),
        vec![b'A'; MAX_STACK_TEXT_FILE_BYTES + 128],
    )
    .unwrap();

    let loaded = load_local_stack_workspace(&root.display().to_string()).unwrap();
    let sqlite_meta = loaded
        .files
        .iter()
        .find(|f| f.name == "cache.sqlite")
        .unwrap();
    assert_eq!(sqlite_meta.guardrail, StackFileGuardrail::BlockedExtension);
    assert!(sqlite_meta.content.is_empty());

    let huge_meta = loaded.files.iter().find(|f| f.name == "huge.txt").unwrap();
    assert!(matches!(
        huge_meta.guardrail,
        StackFileGuardrail::BlockedTooLarge { .. }
    ));
    assert!(huge_meta.content.is_empty());

    let importable = collect_importable_local_stack_files(&root).unwrap();
    let names: Vec<&str> = importable.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"compose.yml"));
    assert!(names.contains(&".env"));
    assert!(names.contains(&"nginx.conf"));
    assert!(names.contains(&"README.md"));
    assert!(!names.contains(&"cache.sqlite"));
    assert!(!names.contains(&"id_rsa"));
    assert!(!names.contains(&"huge.txt"));

    let _ = std::fs::remove_dir_all(&root);

    // POSIX script parser checks
    let browse = parse_browse_dir_output(
        "PWD\t/home/pixy/stacks\nD\tn8n\t1\nD\tnotes\t0\nF\tcache.sqlite\t4096\nF\tREADME.md\t512\n",
    )
    .unwrap();
    assert_eq!(browse.current_path, "/home/pixy/stacks");
    assert_eq!(browse.parent_path.as_deref(), Some("/home/pixy"));
    assert_eq!(browse.directories[0].name, "n8n");
    assert!(browse.directories[0].has_compose);
    assert_eq!(browse.files[0].name, "README.md");
    assert_eq!(
        browse.files[1].guardrail,
        StackFileGuardrail::BlockedExtension
    );

    let ws_out = parse_load_workspace_output(
        "PWD\t/home/pixy/stacks/n8n\nBRANCH\tmain\nB64\tcompose.yml\t24\tc2VydmljZXM6CiAgYXBwOnt9Cg==\nMETA\tbig.yml\t524288\n",
    )
    .unwrap();
    assert_eq!(ws_out.branch.as_deref(), Some("main"));
    assert_eq!(ws_out.files[0].name, "compose.yml");
    assert!(ws_out.files[0].content.contains("services:"));
    assert!(matches!(
        ws_out.files[1].guardrail,
        StackFileGuardrail::BlockedTooLarge { .. }
    ));

    // Linux host metrics + Libpod stats parsers
    let raw_metrics = "\
CPU1 cpu  100 0 50 850 0 0 0 0 0 0
CPU2 cpu  140 0 60 900 0 0 0 0 0 0
===MEM===
MemTotal:        6000000 kB
MemFree:         2000000 kB
MemAvailable:    4000000 kB
===NET===
lo: 1000 10 0 0 0 0 0 0 1000 10
eth0: 500000 100 0 0 0 0 0 0 125000 80
===DF===
Filesystem 1B-blocks Used Available Use% Mounted on
/dev/sdd 1000000000000 40000000000 960000000000 4% /
";
    let parsed_m = parse_linux_host_metrics_output(raw_metrics);
    assert_eq!(parsed_m.mem_total_bytes, 6_000_000 * 1024);
    assert_eq!(parsed_m.mem_used_bytes, 2_000_000 * 1024);
    assert_eq!(parsed_m.net_rx_bytes, 500_000);
    assert_eq!(parsed_m.net_tx_bytes, 125_000);
    assert_eq!(parsed_m.disk_total_bytes, 1_000_000_000_000);
    assert_eq!(parsed_m.disk_used_bytes, 40_000_000_000);
    let pct = cpu_percent_from_ticks(parsed_m.cpu_1.unwrap(), parsed_m.cpu_2.unwrap()).unwrap();
    assert!((pct - 50.0).abs() < 0.01);

    let info = parse_engine_host_info(&json!({ "MemTotal": 6_212_431_872_u64, "NCPU": 12 }));
    assert_eq!(info.mem_total_bytes, 6_212_431_872);
    assert_eq!(info.cpus, 12);

    let bulk = parse_libpod_bulk_stats(&json!({
        "Stats": [{
            "ContainerID": "c1",
            "CPU": 12.5,
            "MemUsage": 39202816_u64,
            "PIDs": 8,
            "CPUNano": 1000_u64,
            "SystemNano": 2000_u64,
            "Network": { "eth0": { "RxBytes": 1604, "TxBytes": 308 } }
        }]
    }));
    assert_eq!(bulk.len(), 1);
    assert_eq!(bulk[0].sample.container_id, "c1");
    assert_eq!(bulk[0].sample.memory_bytes, 39_202_816);
    assert_eq!(bulk[0].sample.net_rx_bytes, 1604);
    assert_eq!(bulk[0].sample.net_tx_bytes, 308);
}

#[tokio::test]
async fn http_304_start_stop_is_idempotent_and_podman_depend_and_error_json_parse() {
    let (connector, _requests, shutdown) = spawn_mock_engine_server();
    let client = HttpEngineClient::new(connector, RuntimeKind::PodmanRootless);

    // 304 Not Modified must succeed cleanly without surfacing an error.
    client
        .stop_container(&ContainerId::new("already_stopped"), Some(10))
        .await
        .unwrap();
    client
        .start_container(&ContainerId::new("already_running"))
        .await
        .unwrap();

    // Podman depend=true hits /v4.0.0/libpod/containers/...&depend=true.
    client
        .remove_container(&ContainerId::new("db_dep"), true, false, true)
        .await
        .unwrap();

    // JSON error body extracts clean message without raw JSON wrapper.
    let err = client
        .remove_container(&ContainerId::new("fail_dep"), true, false, false)
        .await
        .unwrap_err();
    match err {
        EngineError::Http { status, message } => {
            assert_eq!(status, 500);
            assert_eq!(
                message,
                "container db has dependent containers which must be removed before it: app"
            );
        }
        other => panic!("expected Http 500 error, got {other:?}"),
    }

    let _ = shutdown.send(());
}

#[test]
fn engine_error_extractor_docker_cli_stats_and_shell_builders() {
    let msg = extract_engine_error_message(
        br#"{"cause":"container already exists","message":"has dependent containers"}"#,
        hyper::StatusCode::INTERNAL_SERVER_ERROR,
    );
    assert_eq!(msg, "has dependent containers");
    assert_eq!(
        extract_engine_error_message(b"", hyper::StatusCode::NOT_MODIFIED),
        "304 Not Modified"
    );

    assert_eq!(parse_human_size_bytes("2.5MB"), 2_500_000);
    assert_eq!(parse_human_size_bytes("10MiB"), 10 * 1024 * 1024);
    assert_eq!(
        parse_human_size_bytes("1.5GiB"),
        (1.5 * 1024.0 * 1024.0 * 1024.0) as u64
    );
    assert_eq!(parse_human_size_bytes("--"), 0);

    let tsv = "\
aaaa1111\t1.25%\t25.4MiB / 3.71GiB\t1.2kB / 500B\t12
bbbb2222\t0.00%\t2.5MB / 3.71GB\t0B / 0B\t3
";
    let parsed = parse_docker_stats_tsv(tsv);
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].container_id, "aaaa1111");
    assert!((parsed[0].cpu_percent - 1.25).abs() < 0.001);
    assert_eq!(parsed[0].pids, 12);
    assert_eq!(parsed[0].net_rx_bytes, 1200);
    assert_eq!(parsed[0].net_tx_bytes, 500);
    assert_eq!(parsed[1].memory_bytes, 2_500_000);
    assert_eq!(parsed[1].pids, 3);

    let docker_cmd =
        build_container_exec_shell_cmd(RuntimeKind::Docker, "web-1", Some("/app"), "ls -la");
    assert!(docker_cmd.starts_with("docker exec 'web-1' sh -c "));
    assert!(docker_cmd.contains("__PODPANE_PWD__="));

    let podman_cmd =
        build_container_exec_shell_cmd(RuntimeKind::PodmanRootless, "n8n", None, "pwd");
    assert!(podman_cmd.starts_with("podman exec 'n8n' sh -c "));

    let host_cmd = build_host_shell_cmd(Some("/home/pixy/stacks"), "ls");
    assert!(host_cmd.contains("cd '/home/pixy/stacks'"));
    assert!(host_cmd.contains("__PODPANE_PWD__="));
}

#[test]
fn vt100_terminal_screen_buffer_renders_inline_prompts_and_ansi_colors() {
    use podpane_engine::TerminalColor;
    use podpane_engine::terminal::screen::TerminalScreenBuffer;

    let mut buf = TerminalScreenBuffer::new(80, 24);
    buf.process(b"\x1b[32m[root@arch /]# \x1b[0mpacman -Sy\r\n");
    // Simulate interactive prompt with NO trailing newline (e.g. Arch pacman / apt y/N)
    buf.process(b"\x1b[1;33m:: Proceed with installation? [Y/n] \x1b[0m");

    let snap = buf.snapshot(true);
    assert!(snap.alive);
    assert_eq!(snap.cursor_row, 1);
    assert!(snap.cursor_col >= 35);
    assert!(snap.lines[0].iter().any(|s| s.fg == TerminalColor::Green));
    let plain = snap.plain_text();
    assert!(plain.contains("[root@arch /]# pacman -Sy"));
    assert!(plain.contains(":: Proceed with installation? [Y/n]"));

    // Resize updates dimensions & revision
    let rev_before = snap.revision;
    buf.resize(100, 30);
    let snap2 = buf.snapshot(false);
    assert_eq!(snap2.cols, 100);
    assert_eq!(snap2.rows, 30);
    assert!(!snap2.alive);
    assert!(snap2.revision > rev_before);
}

#[test]
fn recompute_image_in_use_and_ssh_port_forward_command_accuracy() {
    use podpane_core::model::{
        ContainerId, ContainerState, ContainerSummary, ImageId, ImageSummary,
    };
    use podpane_engine::{recompute_image_in_use, ssh_port_forward_command};

    let mut images = vec![
        ImageSummary::new(
            ImageId("sha256:aaa111".to_string()),
            "nginx",
            "alpine",
            10_000,
        ),
        ImageSummary::new(
            ImageId("sha256:bbb222".to_string()),
            "docker.io/library/redis",
            "latest",
            20_000,
        ),
        ImageSummary::new(
            ImageId("sha256:ccc333".to_string()),
            "ubuntu",
            "24.04",
            30_000,
        ),
    ];
    let mut dangling = ImageSummary::new(
        ImageId("sha256:ddd444".to_string()),
        "<none>",
        "<none>",
        40_000,
    );
    dangling.dangling = true;
    images.push(dangling);

    let containers = vec![
        ContainerSummary::new(
            ContainerId::new("c1"),
            "web",
            "docker.io/library/nginx:alpine",
            ContainerState::Running,
        ),
        ContainerSummary::new(
            ContainerId::new("c2"),
            "cache",
            "redis",
            ContainerState::Exited {
                exit_code: 0,
                oom_killed: false,
            },
        ),
    ];

    recompute_image_in_use(&mut images, &containers);
    assert!(images[0].in_use);
    assert!(images[1].in_use);
    assert!(!images[2].in_use && !images[2].dangling);
    assert!(!images[3].in_use && images[3].dangling);

    let cmd = ssh_port_forward_command("pixy", "192.168.1.44", 22, 3000, 3000);
    assert!(cmd.contains("127.0.0.1:3000:127.0.0.1:3000"));
    assert!(cmd.contains("pixy@192.168.1.44"));
}
