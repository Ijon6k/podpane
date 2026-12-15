#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use podpane_core::cli_import::parse_run_command;
use podpane_core::diagnostics::sanitize_text;
use podpane_core::safety::{EngineOperation, WriteLockGuard, WriteLockMode};
use podpane_core::theme::PodpaneTheme;
use podpane_core::{APP_ID, APP_NAME, APP_VERSION, CoreError};
use podpane_engine::EngineError;
use podpane_platform::AppPaths;
use podpane_platform::keyring::{CredentialStore, InMemoryCredentialStore};
use podpane_platform::ssh::parse_ssh_config_str;

#[test]
fn workspace_crates_link_and_resolve() {
    assert_eq!(APP_NAME, "Podpane");
    assert_eq!(APP_ID, "io.podpane.Podpane");
    assert!(!APP_VERSION.is_empty());

    let core_err = CoreError::InvalidConfig("sample".to_string());
    assert!(core_err.to_string().contains("sample"));

    let engine_err = EngineError::WriteLocked {
        host_alias: "prod".to_string(),
        operation: "stop container",
    };
    assert!(engine_err.to_string().contains("prod"));

    let paths = AppPaths::resolve();
    assert!(paths.is_ok());

    let theme = PodpaneTheme::dark_obsidian();
    assert_eq!(theme.resolve_tokens().status_green, "#22C55E");

    let guard = WriteLockGuard::new(WriteLockMode::ReadOnly);
    assert!(
        guard
            .authorize("prod", EngineOperation::ContainerStop)
            .is_err()
    );

    let spec = parse_run_command("docker run -d -p 8080:80 nginx:alpine").expect("parse run");
    assert_eq!(spec.image, "nginx:alpine");

    assert!(!sanitize_text("DB_PASSWORD=abc 10.1.2.3").contains("abc"));

    let entries = parse_ssh_config_str("Host demo\n  HostName 10.0.0.1\n");
    assert_eq!(entries.len(), 1);

    let store = InMemoryCredentialStore::new();
    store.set_secret("ssh:demo", "pw").expect("set secret");
    assert_eq!(
        store
            .get_secret("ssh:demo")
            .expect("get")
            .as_deref()
            .map(|s| s.as_str()),
        Some("pw")
    );
}
