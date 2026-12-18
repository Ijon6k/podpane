#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod client;
pub mod deploy;
pub mod doctor;
pub mod error;
pub mod host_fs;
pub mod http_engine;
pub mod manager;
pub mod podman;
pub mod pty;
pub mod ssh;
pub mod terminal;
pub mod topology;
pub mod transport;
pub mod updater;

pub use client::{
    ContainerEngine, CreateNetworkSpec, EngineHostInfo, ExecResult, GuardedEngine, LogOptions,
    PingInfo, RawContainerStat, reconstruct_run_command, ssh_port_forward_command,
};
pub use deploy::{
    ComposeAction, FileEditability, MAX_EDITABLE_FILE_BYTES, MAX_ZIP_BYTES, MAX_ZIP_FILES,
    PruneFilterOptions, StaticRuntime, StaticSiteSpec, build_compose_command,
    build_git_clone_command, build_git_pull_rebuild_command, calculate_dry_run_prune,
    check_stack_file_editable, generate_static_dockerfile, validate_git_branch, validate_git_url,
    validate_zip_entry_path,
};
pub use doctor::diagnose_error;
pub use error::EngineError;
pub use host_fs::{
    HostDirEntry, HostDirectoryListing, HostFileMeta, HostStackWorkspace, HostWorkspaceFile,
    LinuxHostMetricsSample, MAX_DIR_ENTRIES, MAX_STACK_TEXT_FILE_BYTES, StackFileGuardrail,
    browse_local_directory, build_browse_dir_script, build_create_stack_script,
    build_linux_host_metrics_script, build_load_workspace_script, build_write_file_script,
    classify_stack_file, collect_importable_local_stack_files, cpu_percent_from_ticks,
    create_local_stack_directory, is_allowed_stack_text_file, load_local_stack_workspace,
    parse_browse_dir_output, parse_linux_host_metrics_output, parse_load_workspace_output,
    parse_proc_stat_cpu_line, posix_join, posix_parent_path, sort_workspace_files,
    validate_host_dir_path, validate_remote_entry_name, validate_stack_file_name,
    write_local_stack_file,
};
pub use http_engine::{
    HttpEngineClient, demux_docker_logs, extract_engine_error_message, parse_event_line,
};
pub use manager::{
    DockerCliStat, EngineBackend, EngineManager, HostKeyPromptInfo, HostSnapshot,
    build_container_exec_shell_cmd, build_host_shell_cmd, parse_docker_stats_tsv,
    parse_human_size_bytes, recompute_image_in_use,
};
pub use podman::{
    CreatePodSpec, PodAction, PodmanEngine, SystemdAction, build_journalctl_command,
    build_save_quadlet_path, build_systemctl_command,
};
pub use pty::{
    DEFAULT_SCROLLBACK_LINES, EnvEntry, SessionKey, SessionKind, SessionMultiplexer,
    TerminalSession, is_sensitive_env_key,
};
pub use ssh::{ActiveTunnelInfo, PortForwardSpec, SshRuntimeCredentials};
pub use terminal::{
    TerminalColor, TerminalLaunchSpec, TerminalRegistry, TerminalScreenSnapshot, TerminalSpan,
};
pub use topology::{
    TopologyColumn, TopologyEdge, TopologyGraph, TopologyGroup, TopologyGroupKind,
    TopologyLaneHeader, TopologyMode, TopologyNode, TopologyNodeKind, available_topology_modes,
    build_topology_graph, is_mode_supported,
};
pub use updater::{
    GITHUB_RELEASES_LATEST_URL, UpdateCheckOutcome, compare_release_version, fetch_latest_release,
    parse_semver,
};
