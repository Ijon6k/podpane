#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use podpane_core::model::{
    ContainerId, ContainerState, HostId, ImageId, NetworkId, PodId, RuntimeKind, SystemdScope,
    WritableDiffKind,
};
use podpane_core::safety::WriteLockMode;
use podpane_engine::ssh::known_hosts::{
    HostKeyStatus, trust_and_save_host_key, verify_known_hosts_file, verify_known_hosts_str,
};
use podpane_engine::{
    ContainerEngine, CreateNetworkSpec, CreatePodSpec, EngineError, EnvEntry, GuardedEngine,
    HttpEngineClient, LogOptions, PodAction, PodmanEngine, SessionKey, SessionKind,
    SessionMultiplexer, SystemdAction, build_journalctl_command, build_save_quadlet_path,
    build_systemctl_command, diagnose_error, reconstruct_run_command, ssh_port_forward_command,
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
    assert_eq!(events[0].actor_name, "api-gateway");
    assert_eq!(events[1].action, "die");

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
        .remove_container(&cid, true, false)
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
