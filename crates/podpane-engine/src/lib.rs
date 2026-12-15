#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod client;
pub mod doctor;
pub mod error;
pub mod http_engine;
pub mod manager;
pub mod podman;
pub mod pty;
pub mod ssh;
pub mod transport;

pub use client::{
    ContainerEngine, CreateNetworkSpec, ExecResult, GuardedEngine, LogOptions, PingInfo,
    reconstruct_run_command, ssh_port_forward_command,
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
