//! Real container backend: process-level only.
//!
//! No sockets and no daemon client library. Every action spawns an existing
//! binary (`podman`, `docker`) directly or through WSL interop:
//!
//! ```text
//! wsl.exe -d <distro> -- <engine> <args...>
//! ```
//!
//! Outputs are decoded (WSL's `-l -v` table is UTF-16LE) and `ps --format json`
//! is parsed with `serde_json`.

use std::{
    collections::HashMap,
    io::Read,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use sysinfo::{Disks, System};

use crate::models::system::{
    format_bytes, Container, ContainerStatus, EngineKind, ImageInfo, PruneKind, Workspace,
    WorkspaceKind,
};

/// Hide the console window that would otherwise flash for every spawned
/// process on Windows (GUI apps have no console of their own).
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------------------
// Process helpers
// ---------------------------------------------------------------------------

fn run(program: &str, args: &[String], timeout: Duration) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd.spawn().map_err(|e| format!("{program}: {e}"))?;

    // Read both pipes on their own threads so a large `ps` payload cannot fill
    // the pipe buffer and deadlock the child while we poll for exit.
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let out_thread = thread::spawn(move || read_all(&mut stdout));
    let err_thread = thread::spawn(move || read_all(&mut stderr));

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(format!("{program} timed out"));
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(err) => return Err(format!("{program}: {err}")),
        }
    };

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();
    let stdout = decode(&stdout);
    let stderr = decode(&stderr);

    if status.success() {
        return Ok(stdout);
    }

    let stderr = stderr.trim();
    let stdout = stdout.trim();
    let message = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        return Err(format!("{program} exited with {status}"));
    };
    Err(message.to_string())
}

fn read_all<R: Read>(reader: &mut Option<R>) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Some(reader) = reader {
        let _ = reader.read_to_end(&mut buf);
    }
    buf
}

/// WSL's own output (`-l -v`) is UTF-16LE; engines emit UTF-8.
fn decode(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    let nul = bytes.iter().filter(|b| **b == 0).count();
    if nul * 4 > bytes.len() {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        String::from_utf16_lossy(&units)
            .trim_start_matches('\u{feff}')
            .to_string()
    } else {
        String::from_utf8_lossy(bytes).to_string()
    }
}

fn engine_command(
    workspace: &Workspace,
    engine: EngineKind,
    args: &[String],
) -> (String, Vec<String>) {
    match workspace.distro.as_deref() {
        Some(distro) => {
            let mut all = Vec::with_capacity(args.len() + 4);
            all.push("-d".to_string());
            all.push(distro.to_string());
            all.push("--".to_string());
            all.push(engine.binary().to_string());
            all.extend_from_slice(args);
            ("wsl.exe".to_string(), all)
        }
        None => (engine.binary().to_string(), args.to_vec()),
    }
}

fn run_engine(
    workspace: &Workspace,
    engine: EngineKind,
    args: &[String],
    timeout: Duration,
) -> Result<String, String> {
    let (program, args) = engine_command(workspace, engine, args);
    run(&program, &args, timeout)
}

// ---------------------------------------------------------------------------
// Workspace detection
// ---------------------------------------------------------------------------

/// Lists WSL distros (Windows) plus the native host, without probing engines.
/// Fast enough to run while constructing the view.
pub fn detect_workspaces() -> Vec<Workspace> {
    let mut workspaces = Vec::new();

    if cfg!(target_os = "windows") {
        if let Ok(text) = run(
            "wsl.exe",
            &["-l".to_string(), "-v".to_string()],
            Duration::from_secs(10),
        ) {
            for (name, running) in parse_wsl_table(&text) {
                workspaces.push(Workspace {
                    label: format!("WSL {name}").into(),
                    kind: WorkspaceKind::Wsl,
                    distro: Some(name),
                    running,
                    podman_version: None,
                    docker_version: None,
                });
            }
        }
        workspaces.push(Workspace {
            label: "Windows host".into(),
            kind: WorkspaceKind::Local,
            distro: None,
            running: true,
            podman_version: None,
            docker_version: None,
        });
    } else {
        workspaces.push(Workspace {
            label: "Local host".into(),
            kind: WorkspaceKind::Local,
            distro: None,
            running: true,
            podman_version: None,
            docker_version: None,
        });
    }

    workspaces
}

fn parse_wsl_table(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        if upper.starts_with("NAME")
            || upper.contains("WINDOWS SUBSYSTEM")
            || upper.starts_with("NO INSTALLED")
        {
            continue;
        }

        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            continue;
        }

        // "* FedoraLinux-44  Running  2" (the marker is its own token)
        let (name, state) = if tokens[0] == "*" && tokens.len() >= 3 {
            (tokens[1], tokens[2])
        } else {
            (tokens[0].trim_start_matches('*'), tokens[1])
        };

        if name.is_empty() {
            continue;
        }
        out.push((name.to_string(), state.eq_ignore_ascii_case("running")));
    }

    out
}

/// Probes every workspace for Podman and Docker. Runs on the background
/// executor; WSL distros are started on demand by `wsl.exe`.
pub fn bootstrap(mut workspaces: Vec<Workspace>) -> Vec<Workspace> {
    for workspace in &mut workspaces {
        workspace.podman_version = probe(workspace, EngineKind::Podman);
        workspace.docker_version = probe(workspace, EngineKind::Docker);
        if workspace.has_engine() {
            workspace.running = true;
        }
    }
    workspaces
}

/// Prefers `preferred` when installed, otherwise falls back to the other engine.
pub fn choose_engine(workspace: &Workspace, preferred: EngineKind) -> Option<EngineKind> {
    if workspace.version(preferred).is_some() {
        return Some(preferred);
    }
    let other = preferred.toggled();
    workspace.version(other).map(|_| other)
}

fn probe(workspace: &Workspace, engine: EngineKind) -> Option<String> {
    let (args, parse): (Vec<String>, fn(&str) -> Option<String>) = match engine {
        EngineKind::Podman => (vec!["--version".to_string()], parse_podman_version),
        EngineKind::Docker => (vec!["version".to_string()], parse_docker_version),
    };

    let text = run_engine(workspace, engine, &args, Duration::from_secs(15)).ok()?;
    parse(&text)
}

fn parse_podman_version(text: &str) -> Option<String> {
    let version = text.split_whitespace().last()?.trim().to_string();
    version
        .chars()
        .any(|c| c.is_ascii_digit())
        .then_some(version)
}

fn parse_docker_version(text: &str) -> Option<String> {
    let mut in_server = false;
    let mut fallback = None;

    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("Server:") {
            in_server = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("Version:") {
            let version = rest.trim().split_whitespace().next()?.to_string();
            if !version.chars().any(|c| c.is_ascii_digit()) {
                continue;
            }
            if in_server {
                return Some(version);
            }
            fallback.get_or_insert(version);
        }
    }

    fallback
}

// ---------------------------------------------------------------------------
// Containers
// ---------------------------------------------------------------------------

pub fn list_containers(
    workspace: &Workspace,
    engine: EngineKind,
) -> Result<Vec<Container>, String> {
    let raw = run_engine(
        workspace,
        engine,
        &[
            "ps".to_string(),
            "-a".to_string(),
            "--format".to_string(),
            "json".to_string(),
        ],
        Duration::from_secs(30),
    )?;

    let mut containers = parse_ps(&raw)?;

    if containers.iter().any(|c| c.is_running()) {
        if let Ok(stats) = run_engine(
            workspace,
            engine,
            &[
                "stats".to_string(),
                "--no-stream".to_string(),
                "--format".to_string(),
                "json".to_string(),
            ],
            Duration::from_secs(20),
        ) {
            apply_stats(&mut containers, &stats);
        }
    }

    Ok(containers)
}

fn json_values(raw: &str) -> Vec<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    if trimmed.starts_with('[') {
        // Podman: one JSON array.
        serde_json::from_str::<Value>(trimmed)
            .ok()
            .and_then(|value| value.as_array().cloned())
            .unwrap_or_default()
    } else {
        // Docker: one JSON object per line.
        trimmed
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .collect()
    }
}

fn parse_ps(raw: &str) -> Result<Vec<Container>, String> {
    let mut out = Vec::new();

    for entry in json_values(raw) {
        if entry
            .get("IsInfra")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }

        let names = match entry.get("Names") {
            Some(Value::Array(values)) => values
                .iter()
                .filter_map(|value| value.as_str())
                .collect::<Vec<_>>()
                .join(","),
            Some(Value::String(value)) => value.clone(),
            _ => String::new(),
        };

        let id = string_field(&entry, &["Id", "ID"]);
        let name = names
            .split(',')
            .next()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| id.chars().take(12).collect());

        let image = string_field(&entry, &["Image"]);
        let state = string_field(&entry, &["State"]);
        let status = string_field(&entry, &["Status"]);
        let running = state.eq_ignore_ascii_case("running");

        out.push(Container {
            id,
            name: name.into(),
            image: if image.is_empty() {
                "unknown image".into()
            } else {
                image.into()
            },
            status: if running {
                ContainerStatus::Running
            } else {
                ContainerStatus::Stopped
            },
            port: port_label(entry.get("Ports")).into(),
            cpu: "—".into(),
            memory: "—".into(),
            uptime: (if status.is_empty() {
                "—"
            } else {
                status.as_str()
            })
            .into(),
            mem_detail: "—".into(),
            net_io: "—".into(),
            block_io: "—".into(),
        });
    }

    Ok(out)
}

fn string_field(value: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(text) = value.get(*key).and_then(Value::as_str) {
            return text.to_string();
        }
    }
    String::new()
}

fn port_label(ports: Option<&Value>) -> String {
    match ports {
        Some(Value::Array(items)) => items
            .iter()
            .find_map(|item| {
                let host = as_u64(item.get("host_port")?)?;
                let container = as_u64(item.get("container_port")?)?;
                Some(format!("{host}:{container}"))
            })
            .unwrap_or_else(|| "—".to_string()),
        Some(Value::String(text)) => docker_port_label(text),
        _ => "—".to_string(),
    }
}

fn as_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn docker_port_label(text: &str) -> String {
    // "0.0.0.0:8080->80/tcp, [::]:8080->80/tcp"
    let first = text.split(',').next().unwrap_or("");
    let Some((host, container)) = first.split_once("->") else {
        return "—".to_string();
    };
    let host_port = host.rsplit(':').next().unwrap_or(host);
    let container_port = container.split('/').next().unwrap_or(container);
    format!("{host_port}:{container_port}")
}

fn apply_stats(containers: &mut [Container], raw: &str) {
    for value in json_values(raw) {
        let name = string_field(&value, &["name", "Name"]);
        if name.is_empty() {
            continue;
        }
        let Some(container) = containers
            .iter_mut()
            .find(|container| container.name.as_ref() == name.as_str())
        else {
            continue;
        };

        let cpu = string_field(&value, &["cpu_percent", "CPUPerc"]);
        if !cpu.is_empty() {
            container.cpu = cpu.into();
        }

        let memory = string_field(&value, &["mem_usage", "MemUsage"]);
        if !memory.is_empty() {
            container.mem_detail = memory.clone().into();
            container.memory = memory
                .split(" / ")
                .next()
                .unwrap_or(&memory)
                .to_string()
                .into();
        }

        let net = string_field(&value, &["net_io", "NetIO"]);
        if !net.is_empty() {
            container.net_io = net.into();
        }

        let block = string_field(&value, &["block_io", "BlockIO"]);
        if !block.is_empty() {
            container.block_io = block.into();
        }
    }
}

// ---------------------------------------------------------------------------
// Images
// ---------------------------------------------------------------------------

const IMAGE_TEMPLATE: &str = "{{.ID}}@@{{.Repository}}@@{{.Tag}}@@{{.Size}}@@{{.CreatedSince}}";

pub fn list_images(workspace: &Workspace, engine: EngineKind) -> Result<Vec<ImageInfo>, String> {
    let raw = run_engine(
        workspace,
        engine,
        &[
            "images".to_string(),
            "--format".to_string(),
            IMAGE_TEMPLATE.to_string(),
        ],
        Duration::from_secs(30),
    );

    match raw {
        Ok(text) => {
            let images = parse_image_template(&text);
            if images.is_empty() && !text.trim().is_empty() {
                images_from_json(workspace, engine)
            } else {
                Ok(images)
            }
        }
        Err(_) => images_from_json(workspace, engine),
    }
}

fn parse_image_template(raw: &str) -> Vec<ImageInfo> {
    let mut out: Vec<ImageInfo> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let mut parts = line.splitn(5, "@@");
        let id = parts.next().unwrap_or("").trim();
        if id.is_empty() {
            continue;
        }
        let repo = parts.next().unwrap_or("").trim();
        let tag = parts.next().unwrap_or("").trim();
        let size = parts.next().unwrap_or("").trim();
        let created = parts.next().unwrap_or("").trim();

        let dangling = repo == "<none>" || tag == "<none>" || repo.is_empty() || tag.is_empty();
        let reference = if dangling {
            "<none>".to_string()
        } else {
            format!("{repo}:{tag}")
        };

        if let Some(&ix) = index.get(id) {
            let image = &mut out[ix];
            if !dangling && image.dangling {
                image.reference = reference.into();
                image.dangling = false;
            } else if !dangling {
                image.extra_tags += 1;
            }
            continue;
        }

        index.insert(id.to_string(), out.len());
        out.push(ImageInfo {
            id: id.to_string().into(),
            reference: reference.into(),
            extra_tags: 0,
            size: size.to_string().into(),
            size_bytes: parse_size(size),
            created: created.to_string().into(),
            dangling,
        });
    }

    out
}

fn images_from_json(workspace: &Workspace, engine: EngineKind) -> Result<Vec<ImageInfo>, String> {
    let raw = run_engine(
        workspace,
        engine,
        &[
            "images".to_string(),
            "--format".to_string(),
            "json".to_string(),
        ],
        Duration::from_secs(60),
    )?;

    let mut out: Vec<ImageInfo> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();

    for value in json_values(&raw) {
        let id = string_field(&value, &["Id", "ID"]);
        if id.is_empty() {
            continue;
        }

        let repo = string_field(&value, &["Repository"]);
        let tag = string_field(&value, &["Tag"]);
        let tags: Vec<String> = match value.get("RepoTags") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|item| item.as_str())
                .filter(|text| !text.contains("<none>"))
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };

        let (reference, dangling) =
            if !repo.is_empty() && !tag.is_empty() && repo != "<none>" && tag != "<none>" {
                (format!("{repo}:{tag}"), false)
            } else if let Some(first) = tags.first() {
                (first.clone(), false)
            } else {
                ("<none>".to_string(), true)
            };

        let size_field = value.get("Size");
        let size_bytes = size_field
            .and_then(Value::as_u64)
            .unwrap_or_else(|| parse_size(&string_field(&value, &["Size"])));
        let size = if size_bytes > 0 {
            format_bytes(size_bytes)
        } else {
            string_field(&value, &["Size"])
        };

        let created = {
            let text = string_field(&value, &["CreatedSince", "CreatedAt"]);
            if text.is_empty() {
                "—".to_string()
            } else {
                text
            }
        };

        if let Some(&ix) = index.get(&id) {
            let image = &mut out[ix];
            if !dangling && image.dangling {
                image.reference = reference.into();
                image.dangling = false;
                image.size = size.into();
                image.size_bytes = size_bytes;
                image.created = created.into();
            } else if !dangling {
                image.extra_tags += 1;
            }
            continue;
        }

        index.insert(id.clone(), out.len());
        out.push(ImageInfo {
            id: id.into(),
            reference: reference.into(),
            extra_tags: 0,
            size: size.into(),
            size_bytes,
            created: created.into(),
            dangling,
        });
    }

    Ok(out)
}

pub fn pull_image(
    workspace: &Workspace,
    engine: EngineKind,
    reference: &str,
) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &["pull".to_string(), reference.to_string()],
        Duration::from_secs(300),
    )
}

pub fn remove_image(workspace: &Workspace, engine: EngineKind, id: &str) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &["rmi".to_string(), "-f".to_string(), id.to_string()],
        Duration::from_secs(60),
    )
}

// ---------------------------------------------------------------------------
// Logs, exec and lifecycle actions
// ---------------------------------------------------------------------------

pub fn logs(
    workspace: &Workspace,
    engine: EngineKind,
    name: &str,
    tail: usize,
) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &[
            "logs".to_string(),
            "--tail".to_string(),
            tail.to_string(),
            name.to_string(),
        ],
        Duration::from_secs(20),
    )
}

pub fn exec(
    workspace: &Workspace,
    engine: EngineKind,
    name: &str,
    command: &str,
) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &[
            "exec".to_string(),
            name.to_string(),
            "sh".to_string(),
            "-lc".to_string(),
            command.to_string(),
        ],
        Duration::from_secs(25),
    )
}

pub fn start(workspace: &Workspace, engine: EngineKind, name: &str) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &["start".to_string(), name.to_string()],
        Duration::from_secs(20),
    )
}

pub fn stop(workspace: &Workspace, engine: EngineKind, name: &str) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &["stop".to_string(), name.to_string()],
        Duration::from_secs(20),
    )
}

pub fn restart(workspace: &Workspace, engine: EngineKind, name: &str) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &["restart".to_string(), name.to_string()],
        Duration::from_secs(20),
    )
}

pub fn remove(workspace: &Workspace, engine: EngineKind, name: &str) -> Result<String, String> {
    run_engine(
        workspace,
        engine,
        &["rm".to_string(), "-f".to_string(), name.to_string()],
        Duration::from_secs(20),
    )
}

/// `run` args supplied by the deploy form (no engine prefix).
pub fn run_detached(
    workspace: &Workspace,
    engine: EngineKind,
    args: &[String],
) -> Result<String, String> {
    run_engine(workspace, engine, args, Duration::from_secs(180))
}

// ---------------------------------------------------------------------------
// Live host / engine metrics
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct HostStats {
    pub cpu_percent: f32,
    pub mem_total: u64,
    pub mem_used: u64,
    pub cores: usize,
    pub disk_total: u64,
    pub disk_available: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EngineMetrics {
    pub cpu_percent: f32,
    pub mem_used: u64,
    pub mem_limit: u64,
}

#[derive(Clone, Debug, Default)]
pub struct StorageReport {
    pub images_total: usize,
    pub images_active: usize,
    pub containers_total: usize,
    pub containers_active: usize,
    pub volumes_total: usize,
    pub volumes_active: usize,
    pub networks_total: usize,
    pub dangling_images: usize,

    pub images_size: u64,
    pub containers_size: u64,
    pub volumes_size: u64,
    pub cache_size: u64,

    pub images_reclaimable: u64,
    pub containers_reclaimable: u64,
    pub volumes_reclaimable: u64,
    pub cache_reclaimable: u64,
    pub pods_total: usize,
}

impl StorageReport {
    pub fn engine_total(&self) -> u64 {
        self.images_size + self.containers_size + self.volumes_size + self.cache_size
    }

    pub fn total_reclaimable(&self) -> u64 {
        self.images_reclaimable
            + self.containers_reclaimable
            + self.volumes_reclaimable
            + self.cache_reclaimable
    }
}

pub struct Sample {
    pub host: HostStats,
    pub engine: Option<EngineMetrics>,
    pub storage: Option<StorageReport>,
}

/// Reuses one `System`/`Disks` instance so CPU deltas and disk caching stay
/// cheap. Everything runs on the background executor.
pub struct Sampler {
    sys: Option<System>,
    disks: Option<Disks>,
    disk_total: u64,
    disk_available: u64,
}

impl Sampler {
    pub fn new() -> Self {
        let mut sys = System::new().ok();
        if let Some(sys) = &mut sys {
            sys.refresh_cpu_usage();
            sys.refresh_memory();
        }

        let mut sampler = Self {
            sys,
            disks: Disks::new_with_refreshed_list().ok(),
            disk_total: 0,
            disk_available: 0,
        };
        sampler.refresh_disks();
        sampler
    }

    fn refresh_disks(&mut self) {
        if let Some(disks) = &mut self.disks {
            disks.refresh(true);
        }
        if let Some(disks) = &self.disks {
            if let Some(disk) = disks.iter().max_by_key(|disk| disk.total_space()) {
                self.disk_total = disk.total_space();
                self.disk_available = disk.available_space();
            }
        }
    }

    pub fn collect(
        &mut self,
        workspace: &Workspace,
        engine: EngineKind,
        include_storage: bool,
        include_engine: bool,
    ) -> Sample {
        let (cpu_percent, mem_total, mem_used, cores) = match &mut self.sys {
            Some(sys) => {
                sys.refresh_cpu_usage();
                sys.refresh_memory();
                (
                    sys.global_cpu_usage(),
                    sys.total_memory(),
                    sys.used_memory(),
                    sys.cpus().len(),
                )
            }
            None => (0.0, 0, 0, 0),
        };

        if include_storage {
            self.refresh_disks();
        }

        Sample {
            host: HostStats {
                cpu_percent,
                mem_total,
                mem_used,
                cores,
                disk_total: self.disk_total,
                disk_available: self.disk_available,
            },
            engine: include_engine
                .then(|| engine_metrics(workspace, engine).ok())
                .flatten(),
            storage: include_storage
                .then(|| storage_report(workspace, engine).ok())
                .flatten(),
        }
    }
}

pub fn engine_metrics(workspace: &Workspace, engine: EngineKind) -> Result<EngineMetrics, String> {
    let raw = run_engine(
        workspace,
        engine,
        &[
            "stats".to_string(),
            "--no-stream".to_string(),
            "--format".to_string(),
            "json".to_string(),
        ],
        Duration::from_secs(20),
    )?;

    let mut metrics = EngineMetrics::default();
    for value in json_values(&raw) {
        metrics.cpu_percent += parse_percent(&string_field(&value, &["cpu_percent", "CPUPerc"]));
        let memory = string_field(&value, &["mem_usage", "MemUsage"]);
        if let Some((used, limit)) = memory.split_once(" / ") {
            metrics.mem_used += parse_size(used);
            metrics.mem_limit += parse_size(limit);
        }
    }

    Ok(metrics)
}

pub fn storage_report(workspace: &Workspace, engine: EngineKind) -> Result<StorageReport, String> {
    let raw = run_engine(
        workspace,
        engine,
        &[
            "system".to_string(),
            "df".to_string(),
            "--format".to_string(),
            "json".to_string(),
        ],
        Duration::from_secs(25),
    )?;

    let mut report = StorageReport::default();

    for row in json_values(&raw) {
        let kind = string_field(&row, &["Type"]).to_ascii_lowercase();
        let total = num_any(&row, &["TotalCount", "Total"]).unwrap_or(0) as usize;
        let active = num_any(&row, &["Active"]).unwrap_or(0) as usize;
        let size = size_any(&row, &["RawSize"], &["Size"]);
        let reclaimable = size_any(&row, &["RawReclaimable"], &["Reclaimable"]);

        match kind.as_str() {
            "images" => {
                report.images_total = total;
                report.images_active = active;
                report.images_size = size;
                report.images_reclaimable = reclaimable;
            }
            "containers" => {
                report.containers_total = total;
                report.containers_active = active;
                report.containers_size = size;
                report.containers_reclaimable = reclaimable;
            }
            "local volumes" | "volumes" => {
                report.volumes_total = total;
                report.volumes_active = active;
                report.volumes_size = size;
                report.volumes_reclaimable = reclaimable;
            }
            "build cache" | "buildcache" | "build cache usage" => {
                report.cache_size = size;
                report.cache_reclaimable = reclaimable;
            }
            _ => {}
        }
    }

    if let Ok(text) = run_engine(
        workspace,
        engine,
        &["network".to_string(), "ls".to_string(), "-q".to_string()],
        Duration::from_secs(10),
    ) {
        report.networks_total = count_lines(&text);
    }

    if let Ok(text) = run_engine(
        workspace,
        engine,
        &[
            "images".to_string(),
            "--filter".to_string(),
            "dangling=true".to_string(),
            "-q".to_string(),
        ],
        Duration::from_secs(10),
    ) {
        report.dangling_images = count_lines(&text);
    }

    if engine == EngineKind::Podman {
        if let Ok(text) = run_engine(
            workspace,
            engine,
            &["pod".to_string(), "ls".to_string(), "-q".to_string()],
            Duration::from_secs(10),
        ) {
            report.pods_total = count_lines(&text);
        }
    }

    Ok(report)
}

fn count_lines(text: &str) -> usize {
    text.lines().filter(|line| !line.trim().is_empty()).count()
}

fn parse_percent(text: &str) -> f32 {
    text.trim()
        .trim_end_matches('%')
        .parse::<f32>()
        .unwrap_or(0.0)
}

/// "20.2MB", "1.2MiB", "1.3 GB", "11.94kB (50%)" -> bytes.
pub fn parse_size(text: &str) -> u64 {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let split = compact
        .find(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(compact.len());
    let (number, rest) = compact.split_at(split);
    let number: f64 = number.parse().unwrap_or(0.0);
    let unit: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let multiplier = match unit.to_ascii_uppercase().as_str() {
        "B" => 1.0,
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        "KIB" => 1024.0,
        "MIB" => 1024.0 * 1024.0,
        "GIB" => 1024.0 * 1024.0 * 1024.0,
        "TIB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (number * multiplier) as u64
}

fn num_any(value: &Value, keys: &[&str]) -> Option<u64> {
    for key in keys {
        if let Some(field) = value.get(*key) {
            if let Some(number) = field.as_u64() {
                return Some(number);
            }
            if let Some(text) = field.as_str() {
                if let Ok(number) = text.parse() {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn size_any(value: &Value, raw_keys: &[&str], pretty_keys: &[&str]) -> u64 {
    if let Some(bytes) = num_any(value, raw_keys) {
        return bytes;
    }
    for key in pretty_keys {
        if let Some(text) = value.get(*key).and_then(Value::as_str) {
            return parse_size(text);
        }
    }
    0
}

pub fn prune(workspace: &Workspace, engine: EngineKind, kind: PruneKind) -> Result<String, String> {
    let args: Vec<String> = match kind {
        PruneKind::StoppedContainers => vec!["container", "prune", "-f"],
        PruneKind::DanglingImages => vec!["image", "prune", "-f"],
        PruneKind::UnusedImages => vec!["image", "prune", "-a", "-f"],
        PruneKind::Volumes => vec!["volume", "prune", "-f"],
        PruneKind::Networks => vec!["network", "prune", "-f"],
        PruneKind::BuilderCache | PruneKind::BuildkitCache => {
            if engine == EngineKind::Docker {
                vec!["builder", "prune", "-f"]
            } else {
                vec!["system", "prune", "-f"]
            }
        }
        PruneKind::SystemPrune => vec!["system", "prune", "-a", "-f"],
    }
    .into_iter()
    .map(str::to_string)
    .collect();

    run_engine(workspace, engine, &args, Duration::from_secs(90))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sizes() {
        assert_eq!(parse_size("20.2MB"), 20_200_000);
        assert_eq!(parse_size("1.44GB"), 1_440_000_000);
        assert_eq!(parse_size("1.3 GB"), 1_300_000_000);
        assert_eq!(parse_size("11.94kB (50%)"), 11_940);
        assert_eq!(parse_size("512MiB"), 512 * 1024 * 1024);
    }

    #[test]
    fn parses_image_template() {
        let raw = concat!(
            "aaaa@@ghcr.io/n8n-io/n8n@@latest@@1.3 GB@@4 weeks ago\n",
            "aaaa@@ghcr.io/n8n-io/n8n@@stable@@1.3 GB@@4 weeks ago\n",
            "bbbb@@<none>@@<none>@@915 MB@@6 weeks ago\n"
        );

        let images = parse_image_template(raw);
        assert_eq!(images.len(), 2);

        let tagged = images
            .iter()
            .find(|image| image.id.as_ref() == "aaaa")
            .unwrap();
        assert_eq!(tagged.reference.as_ref(), "ghcr.io/n8n-io/n8n:latest");
        assert_eq!(tagged.extra_tags, 1);
        assert_eq!(tagged.size_bytes, 1_300_000_000);
        assert!(!tagged.dangling);

        let dangling = images
            .iter()
            .find(|image| image.id.as_ref() == "bbbb")
            .unwrap();
        assert!(dangling.dangling);
    }

    #[test]
    fn parses_podman_ps() {
        let raw = r#"[
            {"IsInfra":true,"Names":["x-infra"],"Id":"a","State":"running","Status":"Up","Image":""},
            {"IsInfra":false,"Names":["portainer"],"Id":"fd40","Image":"docker.io/portainer/portainer-ce:latest","State":"running","Status":"Up 2 hours","Ports":[{"host_port":9443,"container_port":9443,"protocol":"tcp"}]}
        ]"#;

        let rows = parse_ps(raw).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_ref(), "portainer");
        assert!(rows[0].is_running());
        assert_eq!(rows[0].port.as_ref(), "9443:9443");
    }

    #[test]
    fn parses_docker_json_lines() {
        let raw = concat!(
            "\n",
            r#"{"ID":"abc","Names":"nginx","Image":"nginx:alpine","State":"exited","Status":"Exited (0) 2 days ago","Ports":"0.0.0.0:8080->80/tcp"}"#,
            "\n"
        );

        let rows = parse_ps(raw).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name.as_ref(), "nginx");
        assert!(!rows[0].is_running());
        assert_eq!(rows[0].port.as_ref(), "8080:80");
    }

    #[test]
    fn parses_system_df_rows() {
        let podman = serde_json::json!({
            "Type": "Images",
            "Total": 59,
            "Active": 57,
            "RawSize": 7_310_211_287u64,
            "RawReclaimable": 4_104_712_526u64
        });
        assert_eq!(num_any(&podman, &["TotalCount", "Total"]), Some(59));
        assert_eq!(size_any(&podman, &["RawSize"], &["Size"]), 7_310_211_287);

        let docker = serde_json::json!({
            "Type": "Images",
            "TotalCount": "35",
            "Active": "6",
            "Size": "18.4GB",
            "Reclaimable": "14.1GB (76%)"
        });
        assert_eq!(num_any(&docker, &["TotalCount", "Total"]), Some(35));
        assert_eq!(size_any(&docker, &["RawSize"], &["Size"]), 18_400_000_000);
        assert_eq!(
            size_any(&docker, &["RawReclaimable"], &["Reclaimable"]),
            14_100_000_000
        );
    }
}
