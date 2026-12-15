pub mod ini;
pub mod mapping;
pub mod systemd;

pub use ini::{QuadletSpec, generate_quadlet_ini, parse_quadlet_ini};
pub use mapping::{quadlet_directory, quadlet_to_systemd_service};
pub use systemd::{
    KubeYamlPreview, SystemdUnitStatus, parse_kube_yaml_preview, parse_loginctl_linger,
    parse_systemctl_show,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{LingerStatus, QuadletKind, SystemdActiveState, SystemdScope};

    #[test]
    fn maps_all_five_quadlet_extensions_to_systemd_units() {
        assert_eq!(
            quadlet_to_systemd_service("foo.container"),
            Some((QuadletKind::Container, "foo.service".to_string()))
        );
        assert_eq!(
            quadlet_to_systemd_service("bar.pod"),
            Some((QuadletKind::Pod, "bar-pod.service".to_string()))
        );
        assert_eq!(
            quadlet_to_systemd_service("net.network"),
            Some((QuadletKind::Network, "net-network.service".to_string()))
        );
        assert_eq!(
            quadlet_to_systemd_service("vol.volume"),
            Some((QuadletKind::Volume, "vol-volume.service".to_string()))
        );
        assert_eq!(
            quadlet_to_systemd_service("app.kube"),
            Some((QuadletKind::Kube, "app.service".to_string()))
        );
        assert_eq!(quadlet_to_systemd_service(".container"), None);
        assert_eq!(quadlet_to_systemd_service("bad/path.container"), None);
        assert_eq!(
            quadlet_directory(SystemdScope::UserRootless),
            "~/.config/containers/systemd"
        );
        assert_eq!(
            quadlet_directory(SystemdScope::SystemRootful),
            "/etc/containers/systemd"
        );
    }

    #[test]
    fn quadlet_ini_round_trip_preserves_multivalue_keys() {
        let spec = QuadletSpec {
            file_name: "web.container".to_string(),
            description: "Web API".to_string(),
            image: "ghcr.io/podpane/web:2.0".to_string(),
            container_name: "web-api".to_string(),
            publish_ports: vec!["127.0.0.1:8080:8080".to_string(), "8443:8443".to_string()],
            volumes: vec!["web_data:/data".to_string(), "/etc/ssl:/ssl:ro".to_string()],
            selinux_z_label: true,
            environment: vec!["RUST_LOG=info".to_string(), "PORT=8080".to_string()],
            network: Some("app.network".to_string()),
            ..Default::default()
        };

        let ini = generate_quadlet_ini(&spec);
        assert!(ini.contains("PublishPort=127.0.0.1:8080:8080"));
        assert!(ini.contains("PublishPort=8443:8443"));
        assert!(ini.contains("Volume=web_data:/data:Z"));
        assert!(ini.contains("AutoUpdate=registry"));

        let parsed = parse_quadlet_ini("web.container", &ini);
        assert_eq!(parsed.kind, QuadletKind::Container);
        assert_eq!(parsed.publish_ports, spec.publish_ports);
        assert_eq!(parsed.environment, spec.environment);
        assert!(parsed.selinux_z_label);
        assert!(parsed.auto_update_registry);
        assert_eq!(parsed.network.as_deref(), Some("app.network"));
    }

    #[test]
    fn parses_systemctl_show_and_loginctl_linger_outputs() {
        let sample = "\
Id=api.service
ActiveState=active
SubState=running
MainPID=4821
ExecMainStartTimestamp=Mon 2026-12-15 10:00:00 UTC
NeedDaemonReload=yes
FragmentPath=/run/user/1000/systemd/generator/api.service

Id=worker.service
ActiveState=failed
SubState=failed
MainPID=0
NeedDaemonReload=no
";
        let units = parse_systemctl_show(sample);
        assert_eq!(units.len(), 2);
        assert_eq!(units[0].active_state, SystemdActiveState::ActiveRunning);
        assert_eq!(units[0].main_pid, Some(4821));
        assert!(units[0].needs_reload);
        assert_eq!(units[1].active_state, SystemdActiveState::Failed);
        assert_eq!(units[1].main_pid, None);

        assert_eq!(parse_loginctl_linger("yes\n"), LingerStatus::Enabled);
        assert_eq!(parse_loginctl_linger("no\n"), LingerStatus::Disabled);
        assert_eq!(parse_loginctl_linger(""), LingerStatus::Unknown);
    }

    #[test]
    fn parses_kube_yaml_preview_extracting_containers_and_ports() {
        let yaml = r#"
apiVersion: v1
kind: Pod
metadata:
  name: web-stack
spec:
  containers:
    - name: api
      image: ghcr.io/podpane/api:1.4
      ports:
        - containerPort: 8080
    - name: redis
      image: redis:7-alpine
      ports:
        - containerPort: 6379
"#;
        let preview = parse_kube_yaml_preview(yaml);
        assert_eq!(preview.kinds, vec!["Pod"]);
        assert_eq!(preview.pod_name.as_deref(), Some("web-stack"));
        assert_eq!(preview.containers.len(), 2);
        assert_eq!(preview.ports, vec![8080, 6379]);
        assert!(preview.warnings.is_empty());
    }
}
