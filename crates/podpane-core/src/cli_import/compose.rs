use std::fmt::Write;

use super::parser::ParsedContainerSpec;

impl ParsedContainerSpec {
    pub fn to_compose_yaml(&self) -> String {
        let mut out = String::from("services:\n");
        let _ = writeln!(out, "  {}:", self.service_name);
        let _ = writeln!(out, "    image: {}", yaml_scalar(&self.image));

        if let Some(name) = &self.container_name {
            let _ = writeln!(out, "    container_name: {}", yaml_scalar(name));
        }
        if let Some(hostname) = &self.hostname {
            let _ = writeln!(out, "    hostname: {}", yaml_scalar(hostname));
        }
        if let Some(restart) = &self.restart {
            let _ = writeln!(out, "    restart: {}", yaml_scalar(restart));
        }
        if let Some(user) = &self.user {
            let _ = writeln!(out, "    user: {}", yaml_scalar(user));
        }
        if let Some(workdir) = &self.workdir {
            let _ = writeln!(out, "    working_dir: {}", yaml_scalar(workdir));
        }
        if let Some(entrypoint) = &self.entrypoint {
            let _ = writeln!(out, "    entrypoint: {}", yaml_scalar(entrypoint));
        }
        if let Some(pull) = &self.pull_policy {
            let _ = writeln!(out, "    pull_policy: {}", yaml_scalar(pull));
        }
        if self.privileged {
            out.push_str("    privileged: true\n");
        }
        if self.interactive {
            out.push_str("    stdin_open: true\n");
        }
        if self.tty {
            out.push_str("    tty: true\n");
        }
        if !self.command.is_empty() {
            out.push_str("    command:\n");
            for arg in &self.command {
                let _ = writeln!(out, "      - {}", yaml_scalar(arg));
            }
        }
        if !self.ports.is_empty() {
            out.push_str("    ports:\n");
            for p in &self.ports {
                let _ = writeln!(out, "      - {}", yaml_scalar(p));
            }
        }
        if !self.volumes.is_empty() {
            out.push_str("    volumes:\n");
            for v in &self.volumes {
                let _ = writeln!(out, "      - {}", yaml_scalar(v));
            }
        }
        if !self.env.is_empty() {
            out.push_str("    environment:\n");
            for (k, v) in &self.env {
                let _ = writeln!(out, "      {k}: {}", yaml_scalar(v));
            }
        }
        if !self.env_files.is_empty() {
            out.push_str("    env_file:\n");
            for f in &self.env_files {
                let _ = writeln!(out, "      - {}", yaml_scalar(f));
            }
        }
        if !self.labels.is_empty() {
            out.push_str("    labels:\n");
            for (k, v) in &self.labels {
                let _ = writeln!(out, "      {}: {}", yaml_scalar(k), yaml_scalar(v));
            }
        }
        if !self.cap_add.is_empty() {
            out.push_str("    cap_add:\n");
            for c in &self.cap_add {
                let _ = writeln!(out, "      - {}", yaml_scalar(c));
            }
        }
        if !self.cap_drop.is_empty() {
            out.push_str("    cap_drop:\n");
            for c in &self.cap_drop {
                let _ = writeln!(out, "      - {}", yaml_scalar(c));
            }
        }
        if !self.networks.is_empty() {
            out.push_str("    networks:\n");
            for n in &self.networks {
                let _ = writeln!(out, "      - {}", yaml_scalar(n));
            }
        }
        if self.cpus.is_some() || self.memory.is_some() {
            out.push_str("    deploy:\n      resources:\n        limits:\n");
            if let Some(cpus) = &self.cpus {
                let _ = writeln!(out, "          cpus: {}", yaml_scalar(cpus));
            }
            if let Some(memory) = &self.memory {
                let _ = writeln!(out, "          memory: {}", yaml_scalar(memory));
            }
        }

        let external_networks: Vec<&String> = self
            .networks
            .iter()
            .filter(|n| !matches!(n.as_str(), "default" | "bridge" | "host" | "none"))
            .collect();
        if !external_networks.is_empty() {
            out.push_str("\nnetworks:\n");
            for n in external_networks {
                let _ = writeln!(out, "  {n}:\n    external: true");
            }
        }

        out
    }
}

fn yaml_scalar(value: &str) -> String {
    let escaped = value.replace('\'', "''");
    format!("'{escaped}'")
}

#[cfg(test)]
mod tests {
    use super::super::parse_run_command;

    #[test]
    fn parses_multiline_docker_run_with_quotes_and_ports() {
        let cmd = r#"docker run -d \
            --name "api-gw" \
            -p 127.0.0.1:8080:8080/tcp \
            -v pg_data:/var/lib/postgresql/data:ro \
            -e 'APP_ENV=production' \
            -e GREETING="hello world" \
            --network core_net \
            --restart unless-stopped \
            --cpus 1.5 -m 512m \
            ghcr.io/org/api:2.4.1 serve --port 8080"#;

        let spec = parse_run_command(cmd).expect("valid docker run");
        assert_eq!(spec.runtime, "docker");
        assert_eq!(spec.service_name, "api-gw");
        assert_eq!(spec.container_name.as_deref(), Some("api-gw"));
        assert!(spec.detach);
        assert_eq!(spec.ports, vec!["127.0.0.1:8080:8080/tcp"]);
        assert_eq!(spec.volumes, vec!["pg_data:/var/lib/postgresql/data:ro"]);
        assert_eq!(
            spec.env.get("GREETING").map(String::as_str),
            Some("hello world")
        );
        assert_eq!(spec.command, vec!["serve", "--port", "8080"]);

        let yaml = spec.to_compose_yaml();
        assert!(yaml.contains("image: 'ghcr.io/org/api:2.4.1'"));
        assert!(yaml.contains("cpus: '1.5'"));
        assert!(yaml.contains("memory: '512m'"));
        assert!(yaml.contains("external: true"));
    }

    #[test]
    fn parses_podman_run_with_pod_mount_and_unknown_flags() {
        let cmd = "podman container run -dit --pod web-pod --mount type=bind,src=/srv/app,dst=/app,ro=true --unknown-flag foo nginx:alpine";
        let spec = parse_run_command(cmd).expect("valid podman run");
        assert_eq!(spec.runtime, "podman");
        assert!(spec.detach && spec.interactive && spec.tty);
        assert_eq!(spec.pod.as_deref(), Some("web-pod"));
        assert_eq!(spec.volumes, vec!["/srv/app:/app:ro"]);
        assert_eq!(spec.warnings.len(), 1);
    }

    #[test]
    fn rejects_invalid_commands_and_unterminated_quotes() {
        assert!(parse_run_command("kubectl get pods").is_err());
        assert!(parse_run_command("docker run \"unterminated").is_err());
        assert!(parse_run_command("docker run -d").is_err());
    }
}
