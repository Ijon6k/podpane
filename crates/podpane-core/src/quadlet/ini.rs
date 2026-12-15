use crate::model::QuadletKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuadletSpec {
    pub kind: QuadletKind,
    pub file_name: String,
    pub description: String,
    pub image: String,
    pub container_name: String,
    pub publish_ports: Vec<String>,
    pub volumes: Vec<String>,
    pub selinux_z_label: bool,
    pub environment: Vec<String>,
    pub network: Option<String>,
    pub auto_update_registry: bool,
    pub wanted_by: String,
}

impl Default for QuadletSpec {
    fn default() -> Self {
        Self {
            kind: QuadletKind::Container,
            file_name: "app.container".to_string(),
            description: "Podpane managed workload".to_string(),
            image: "ghcr.io/podpane/app:latest".to_string(),
            container_name: "app".to_string(),
            publish_ports: Vec::new(),
            volumes: Vec::new(),
            selinux_z_label: false,
            environment: Vec::new(),
            network: None,
            auto_update_registry: true,
            wanted_by: "default.target".to_string(),
        }
    }
}

pub fn generate_quadlet_ini(spec: &QuadletSpec) -> String {
    let mut out = String::new();
    out.push_str("[Unit]\n");
    if !spec.description.trim().is_empty() {
        out.push_str(&format!("Description={}\n", spec.description.trim()));
    }
    out.push('\n');

    let section = match spec.kind {
        QuadletKind::Container => "Container",
        QuadletKind::Pod => "Pod",
        QuadletKind::Network => "Network",
        QuadletKind::Volume => "Volume",
        QuadletKind::Kube => "Kube",
    };
    out.push_str(&format!("[{section}]\n"));

    match spec.kind {
        QuadletKind::Container => {
            if !spec.image.trim().is_empty() {
                out.push_str(&format!("Image={}\n", spec.image.trim()));
            }
            if !spec.container_name.trim().is_empty() {
                out.push_str(&format!("ContainerName={}\n", spec.container_name.trim()));
            }
            for port in &spec.publish_ports {
                let p = port.trim();
                if !p.is_empty() {
                    out.push_str(&format!("PublishPort={p}\n"));
                }
            }
            for vol in &spec.volumes {
                let v = vol.trim();
                if !v.is_empty() {
                    if spec.selinux_z_label && !v.ends_with(":Z") && !v.ends_with(":z") {
                        out.push_str(&format!("Volume={v}:Z\n"));
                    } else {
                        out.push_str(&format!("Volume={v}\n"));
                    }
                }
            }
            for env in &spec.environment {
                let e = env.trim();
                if !e.is_empty() {
                    out.push_str(&format!("Environment={e}\n"));
                }
            }
            if let Some(net) = spec.network.as_deref().filter(|s| !s.trim().is_empty()) {
                out.push_str(&format!("Network={}\n", net.trim()));
            }
            if spec.auto_update_registry {
                out.push_str("AutoUpdate=registry\n");
            }
        }
        QuadletKind::Pod => {
            if !spec.container_name.trim().is_empty() {
                out.push_str(&format!("PodName={}\n", spec.container_name.trim()));
            }
            for port in &spec.publish_ports {
                let p = port.trim();
                if !p.is_empty() {
                    out.push_str(&format!("PublishPort={p}\n"));
                }
            }
            if let Some(net) = spec.network.as_deref().filter(|s| !s.trim().is_empty()) {
                out.push_str(&format!("Network={}\n", net.trim()));
            }
        }
        QuadletKind::Network => {
            if !spec.container_name.trim().is_empty() {
                out.push_str(&format!("NetworkName={}\n", spec.container_name.trim()));
            }
        }
        QuadletKind::Volume => {
            if !spec.container_name.trim().is_empty() {
                out.push_str(&format!("VolumeName={}\n", spec.container_name.trim()));
            }
        }
        QuadletKind::Kube => {
            if !spec.image.trim().is_empty() {
                out.push_str(&format!("Yaml={}\n", spec.image.trim()));
            }
            if let Some(net) = spec.network.as_deref().filter(|s| !s.trim().is_empty()) {
                out.push_str(&format!("Network={}\n", net.trim()));
            }
        }
    }

    out.push_str("\n[Service]\nRestart=always\n\n[Install]\n");
    let wanted = if spec.wanted_by.trim().is_empty() {
        "default.target"
    } else {
        spec.wanted_by.trim()
    };
    out.push_str(&format!("WantedBy={wanted}\n"));
    out
}

pub fn parse_quadlet_ini(file_name: &str, ini: &str) -> QuadletSpec {
    let mut spec = QuadletSpec {
        kind: infer_kind_from_name(file_name),
        file_name: file_name.to_string(),
        description: String::new(),
        image: String::new(),
        container_name: String::new(),
        publish_ports: Vec::new(),
        volumes: Vec::new(),
        selinux_z_label: false,
        environment: Vec::new(),
        network: None,
        auto_update_registry: false,
        wanted_by: "default.target".to_string(),
    };

    let mut section = String::new();
    for raw in ini.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            match section.as_str() {
                "Container" => spec.kind = QuadletKind::Container,
                "Pod" => spec.kind = QuadletKind::Pod,
                "Network" => spec.kind = QuadletKind::Network,
                "Volume" => spec.kind = QuadletKind::Volume,
                "Kube" => spec.kind = QuadletKind::Kube,
                _ => {}
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = value.trim();

        match (section.as_str(), key) {
            ("Unit", "Description") => spec.description = val.to_string(),
            ("Install", "WantedBy") => spec.wanted_by = val.to_string(),
            (_, "Image" | "Yaml") => spec.image = val.to_string(),
            (_, "ContainerName" | "PodName" | "NetworkName" | "VolumeName") => {
                spec.container_name = val.to_string();
            }
            (_, "PublishPort") => spec.publish_ports.push(val.to_string()),
            (_, "Volume") => {
                if val.ends_with(":Z") {
                    spec.selinux_z_label = true;
                }
                spec.volumes.push(val.to_string());
            }
            (_, "Environment") => spec.environment.push(val.to_string()),
            (_, "Network") => spec.network = Some(val.to_string()),
            (_, "AutoUpdate") if val == "registry" => spec.auto_update_registry = true,
            _ => {}
        }
    }

    spec
}

fn infer_kind_from_name(file_name: &str) -> QuadletKind {
    if file_name.ends_with(".pod") {
        QuadletKind::Pod
    } else if file_name.ends_with(".network") {
        QuadletKind::Network
    } else if file_name.ends_with(".volume") {
        QuadletKind::Volume
    } else if file_name.ends_with(".kube") {
        QuadletKind::Kube
    } else {
        QuadletKind::Container
    }
}
