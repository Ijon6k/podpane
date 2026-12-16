#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod client;
pub mod deploy;
pub mod doctor;
pub mod error;
pub mod http_engine;
pub mod manager;
pub mod podman;
pub mod pty;
pub mod ssh;
pub mod transport;
pub mod updater;

pub use client::{
    ContainerEngine, CreateNetworkSpec, ExecResult, GuardedEngine, LogOptions, PingInfo,
    reconstruct_run_command, ssh_port_forward_command,
};
pub use deploy::{
    ComposeAction, FileEditability, MAX_EDITABLE_FILE_BYTES, MAX_ZIP_BYTES, MAX_ZIP_FILES,
    PruneFilterOptions, StaticRuntime, StaticSiteSpec, TopologyColumn, TopologyEdge, TopologyGraph,
    TopologyMode, TopologyNode, TopologyNodeKind, build_compose_command, build_git_clone_command,
    build_git_pull_rebuild_command, build_topology_graph, calculate_dry_run_prune,
    check_stack_file_editable, generate_static_dockerfile, validate_git_branch, validate_git_url,
    validate_zip_entry_path,
};
pub use doctor::diagnose_error;
pub use error::EngineError;
pub use http_engine::{HttpEngineClient, demux_docker_logs, parse_event_line};
pub use manager::{EngineBackend, EngineManager, HostKeyPromptInfo, HostSnapshot};
pub use podman::{
    CreatePodSpec, PodAction, PodmanEngine, SystemdAction, build_journalctl_command,
    build_save_quadlet_path, build_systemctl_command,
};
pub use pty::{
    DEFAULT_SCROLLBACK_LINES, EnvEntry, SessionKey, SessionKind, SessionMultiplexer,
    TerminalSession, is_sensitive_env_key,
};
pub use ssh::SshRuntimeCredentials;
pub use updater::{
    GITHUB_RELEASES_LATEST_URL, UpdateCheckOutcome, compare_release_version, fetch_latest_release,
    parse_semver,
};
