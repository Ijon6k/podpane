use crate::model::{LingerStatus, SystemdActiveState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemdUnitStatus {
    pub id: String,
    pub active_state: SystemdActiveState,
    pub sub_state: String,
    pub main_pid: Option<u32>,
    pub started_at: Option<String>,
    pub needs_reload: bool,
    pub fragment_path: Option<String>,
}

pub fn parse_systemctl_show(output: &str) -> Vec<SystemdUnitStatus> {
    let mut results = Vec::new();
    for block in output.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut id = String::new();
        let mut active_raw = String::new();
        let mut sub_state = String::new();
        let mut main_pid = None;
        let mut started_at = None;
        let mut needs_reload = false;
        let mut fragment_path = None;

        for line in trimmed.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let val = v.trim();
            match k.trim() {
                "Id" => id = val.to_string(),
                "ActiveState" => active_raw = val.to_string(),
                "SubState" => sub_state = val.to_string(),
                "MainPID" => {
                    if let Ok(pid) = val.parse::<u32>()
                        && pid > 0
                    {
                        main_pid = Some(pid);
                    }
                }
                "ExecMainStartTimestamp" if !val.is_empty() => started_at = Some(val.to_string()),
                "NeedDaemonReload" => needs_reload = val == "yes",
                "FragmentPath" if !val.is_empty() => fragment_path = Some(val.to_string()),
                _ => {}
            }
        }

        if id.is_empty() {
            continue;
        }

        let active_state = match (active_raw.as_str(), sub_state.as_str()) {
            ("active", "exited") => SystemdActiveState::ActiveExited,
            ("active", _) => SystemdActiveState::ActiveRunning,
            ("inactive", _) => SystemdActiveState::InactiveDead,
            ("failed", _) => SystemdActiveState::Failed,
            _ => SystemdActiveState::Unknown,
        };

        results.push(SystemdUnitStatus {
            id,
            active_state,
            sub_state,
            main_pid,
            started_at,
            needs_reload,
            fragment_path,
        });
    }
    results
}

pub fn parse_loginctl_linger(output: &str) -> LingerStatus {
    match output.trim().to_ascii_lowercase().as_str() {
        "yes" => LingerStatus::Enabled,
        "no" => LingerStatus::Disabled,
        _ => LingerStatus::Unknown,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KubeYamlPreview {
    pub kinds: Vec<String>,
    pub pod_name: Option<String>,
    pub containers: Vec<(String, String)>,
    pub ports: Vec<u16>,
    pub warnings: Vec<String>,
}

pub fn parse_kube_yaml_preview(yaml: &str) -> KubeYamlPreview {
    let mut preview = KubeYamlPreview::default();
    let mut has_api_version = false;
    let mut in_metadata = false;
    let mut pending_container_name: Option<String> = None;

    for raw in yaml.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "---" {
            in_metadata = false;
            pending_container_name = None;
            continue;
        }
        if line.starts_with("apiVersion:") {
            has_api_version = true;
            in_metadata = false;
        } else if let Some(kind) = line.strip_prefix("kind:") {
            preview.kinds.push(kind.trim().to_string());
            in_metadata = false;
        } else if line == "metadata:" {
            in_metadata = true;
        } else if in_metadata && let Some(name) = line.strip_prefix("name:") {
            if preview.pod_name.is_none() {
                preview.pod_name = Some(strip_quotes(name));
            }
            in_metadata = false;
        } else if let Some(name) = line.strip_prefix("- name:") {
            pending_container_name = Some(strip_quotes(name));
        } else if let Some(image) = line.strip_prefix("image:") {
            let cname = pending_container_name
                .take()
                .unwrap_or_else(|| "container".to_string());
            preview.containers.push((cname, strip_quotes(image)));
        } else if let Some(port_str) = line
            .strip_prefix("- containerPort:")
            .or_else(|| line.strip_prefix("containerPort:"))
            .or_else(|| line.strip_prefix("hostPort:"))
            && let Ok(port) = port_str.trim().parse::<u16>()
            && !preview.ports.contains(&port)
        {
            preview.ports.push(port);
        }
    }

    if !has_api_version {
        preview
            .warnings
            .push("Missing 'apiVersion:' header".to_string());
    }
    if preview.kinds.is_empty() {
        preview
            .warnings
            .push("Missing 'kind:' resource field".to_string());
    }
    preview
}

fn strip_quotes(raw: &str) -> String {
    raw.trim().trim_matches('"').trim_matches('\'').to_string()
}
