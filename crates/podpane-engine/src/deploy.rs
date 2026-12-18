use podpane_core::model::{ContainerState, PruneDryRunPlan, RuntimeKind};
use podpane_core::safety::{EngineOperation, WriteLockGuard};
use podpane_platform::ssh::{shell_escape, validate_identifier};

use crate::error::EngineError;
use crate::manager::HostSnapshot;

pub const MAX_ZIP_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_ZIP_FILES: usize = 10_000;
pub const MAX_EDITABLE_FILE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticRuntime {
    NginxAlpine,
    CaddyAlpine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticSiteSpec {
    pub runtime: StaticRuntime,
    pub app_port: u16,
    pub spa_fallback: bool,
    pub gzip_enabled: bool,
}

impl Default for StaticSiteSpec {
    fn default() -> Self {
        Self {
            runtime: StaticRuntime::NginxAlpine,
            app_port: 8080,
            spa_fallback: true,
            gzip_enabled: true,
        }
    }
}

pub fn validate_zip_entry_path(raw: &str) -> Result<String, EngineError> {
    if raw.is_empty() {
        return Err(EngineError::InvalidInput(
            "zip entry path cannot be empty".to_string(),
        ));
    }
    if raw.contains('\0') {
        return Err(EngineError::InvalidInput(
            "zip entry path contains NUL byte".to_string(),
        ));
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(EngineError::InvalidInput(format!(
            "absolute zip entry path rejected: {raw}"
        )));
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(EngineError::InvalidInput(format!(
            "drive-prefixed zip entry path rejected: {raw}"
        )));
    }

    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "zip entry resolves to empty path".to_string(),
        ));
    }

    let mut clean_parts = Vec::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            return Err(EngineError::InvalidInput(format!(
                "path traversal in zip entry rejected: {raw}"
            )));
        }
        clean_parts.push(segment);
    }

    if clean_parts.is_empty() {
        return Err(EngineError::InvalidInput(format!(
            "zip entry contains no valid path segments: {raw}"
        )));
    }

    Ok(clean_parts.join("/"))
}

pub fn generate_static_dockerfile(spec: &StaticSiteSpec) -> String {
    let port = if spec.app_port == 0 {
        8080
    } else {
        spec.app_port
    };
    match spec.runtime {
        StaticRuntime::NginxAlpine => {
            let try_files = if spec.spa_fallback {
                "$uri $uri/ /index.html"
            } else {
                "$uri $uri/ =404"
            };
            let gzip_line = if spec.gzip_enabled {
                "gzip on; gzip_types text/plain text/css application/javascript application/json image/svg+xml;"
            } else {
                "gzip off;"
            };
            format!(
                "FROM nginx:1.27-alpine\n\
                 WORKDIR /usr/share/nginx/html\n\
                 COPY . /usr/share/nginx/html\n\
                 RUN printf 'server {{\\n  listen {port};\\n  server_name _;\\n  root /usr/share/nginx/html;\\n  index index.html;\\n  {gzip_line}\\n  location / {{\\n    try_files {try_files};\\n  }}\\n}}\\n' > /etc/nginx/conf.d/default.conf\n\
                 EXPOSE {port}\n\
                 CMD [\"nginx\", \"-g\", \"daemon off;\"]\n"
            )
        }
        StaticRuntime::CaddyAlpine => {
            let fallback = if spec.spa_fallback {
                "\\n  try_files {path} /index.html"
            } else {
                ""
            };
            let encode = if spec.gzip_enabled {
                "\\n  encode gzip zstd"
            } else {
                ""
            };
            format!(
                "FROM caddy:2-alpine\n\
                 WORKDIR /srv\n\
                 COPY . /srv\n\
                 RUN printf ':{port} {{\\n  root * /srv{encode}{fallback}\\n  file_server\\n}}\\n' > /etc/caddy/Caddyfile\n\
                 EXPOSE {port}\n\
                 CMD [\"caddy\", \"run\", \"--config\", \"/etc/caddy/Caddyfile\"]\n"
            )
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileEditability {
    Editable,
    TooLarge { size_bytes: usize, max_bytes: usize },
    BinaryOrInvalidUtf8,
}

pub fn check_stack_file_editable(bytes: &[u8]) -> FileEditability {
    if bytes.len() > MAX_EDITABLE_FILE_BYTES {
        return FileEditability::TooLarge {
            size_bytes: bytes.len(),
            max_bytes: MAX_EDITABLE_FILE_BYTES,
        };
    }
    if bytes.contains(&0) || std::str::from_utf8(bytes).is_err() {
        return FileEditability::BinaryOrInvalidUtf8;
    }
    FileEditability::Editable
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeAction {
    Up,
    Down,
    Pull,
    Ps,
    Restart,
    Build,
}

fn validate_remote_path(path: &str) -> Result<&str, EngineError> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "remote path cannot be empty".to_string(),
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(EngineError::InvalidInput(
            "remote path contains control characters".to_string(),
        ));
    }
    Ok(trimmed)
}

pub fn validate_git_url(url: &str) -> Result<&str, EngineError> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "git repository URL cannot be empty".to_string(),
        ));
    }
    if trimmed.starts_with('-') || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(EngineError::InvalidInput(
            "git repository URL contains invalid characters".to_string(),
        ));
    }
    let allowed = trimmed.starts_with("https://")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("ssh://")
        || (trimmed.starts_with("git@") && trimmed.contains(':'));
    if !allowed {
        return Err(EngineError::InvalidInput(
            "git URL must use https://, http://, ssh://, or git@host:repo".to_string(),
        ));
    }
    Ok(trimmed)
}

pub fn validate_git_branch(branch: &str) -> Result<&str, EngineError> {
    let trimmed = branch.trim();
    if trimmed.is_empty() {
        return Err(EngineError::InvalidInput(
            "git branch cannot be empty".to_string(),
        ));
    }
    if trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '/')))
    {
        return Err(EngineError::InvalidInput(format!(
            "invalid git branch name: {trimmed}"
        )));
    }
    Ok(trimmed)
}

fn compose_bin(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::PodmanRootful | RuntimeKind::PodmanRootless => "podman compose",
        RuntimeKind::Docker => "docker compose",
    }
}

pub fn build_compose_command(
    guard: WriteLockGuard,
    host_alias: &str,
    runtime: RuntimeKind,
    project_dir: &str,
    project_name: &str,
    action: ComposeAction,
) -> Result<String, EngineError> {
    let op = match action {
        ComposeAction::Ps => EngineOperation::ListResources,
        ComposeAction::Down => EngineOperation::ComposeDown,
        ComposeAction::Up | ComposeAction::Pull | ComposeAction::Restart | ComposeAction::Build => {
            EngineOperation::ComposeDeploy
        }
    };
    guard.authorize(host_alias, op)?;

    let dir = validate_remote_path(project_dir)?;
    let proj = project_name.trim();
    validate_identifier(proj).map_err(|e| EngineError::InvalidInput(e.to_string()))?;
    let bin = compose_bin(runtime);
    let sub = match action {
        ComposeAction::Up => "up -d --remove-orphans",
        ComposeAction::Down => "down",
        ComposeAction::Pull => "pull",
        ComposeAction::Ps => "ps --format json",
        ComposeAction::Restart => "restart",
        ComposeAction::Build => "build",
    };

    Ok(format!(
        "cd {} && {} -p {} {}",
        shell_escape(dir),
        bin,
        shell_escape(proj),
        sub
    ))
}

pub fn build_git_clone_command(
    guard: WriteLockGuard,
    host_alias: &str,
    repo_url: &str,
    branch: Option<&str>,
    target_dir: &str,
) -> Result<String, EngineError> {
    guard.authorize(host_alias, EngineOperation::GitPullRebuild)?;
    let url = validate_git_url(repo_url)?;
    let dir = validate_remote_path(target_dir)?;

    if let Some(b) = branch.filter(|s| !s.trim().is_empty()) {
        let valid_branch = validate_git_branch(b)?;
        Ok(format!(
            "git clone --branch {} --single-branch {} {}",
            shell_escape(valid_branch),
            shell_escape(url),
            shell_escape(dir)
        ))
    } else {
        Ok(format!(
            "git clone --single-branch {} {}",
            shell_escape(url),
            shell_escape(dir)
        ))
    }
}

pub fn build_git_pull_rebuild_command(
    guard: WriteLockGuard,
    host_alias: &str,
    runtime: RuntimeKind,
    repo_dir: &str,
    branch: Option<&str>,
    project_name: &str,
) -> Result<String, EngineError> {
    guard.authorize(host_alias, EngineOperation::GitPullRebuild)?;
    let dir = validate_remote_path(repo_dir)?;
    let proj = project_name.trim();
    validate_identifier(proj).map_err(|e| EngineError::InvalidInput(e.to_string()))?;
    let bin = compose_bin(runtime);

    let pull_part = if let Some(b) = branch.filter(|s| !s.trim().is_empty()) {
        let valid_branch = validate_git_branch(b)?;
        format!("git pull --ff-only origin {}", shell_escape(valid_branch))
    } else {
        "git pull --ff-only".to_string()
    };

    Ok(format!(
        "cd {} && {} && {} -p {} up -d --build",
        shell_escape(dir),
        pull_part,
        bin,
        shell_escape(proj)
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PruneFilterOptions {
    pub dangling_images: bool,
    pub unused_images: bool,
    pub stopped_containers: bool,
    pub unused_volumes: bool,
    pub build_cache_bytes: u64,
}

impl Default for PruneFilterOptions {
    fn default() -> Self {
        Self {
            dangling_images: true,
            unused_images: false,
            stopped_containers: true,
            unused_volumes: false,
            build_cache_bytes: 0,
        }
    }
}

pub fn calculate_dry_run_prune(
    snapshot: &HostSnapshot,
    opts: PruneFilterOptions,
) -> PruneDryRunPlan {
    let mut plan = PruneDryRunPlan::default();
    let mut reclaimable = opts.build_cache_bytes;
    plan.build_cache_bytes = opts.build_cache_bytes;

    for image in &snapshot.images {
        let selected = (opts.unused_images && !image.in_use)
            || (opts.dangling_images && image.dangling && !image.in_use);
        if selected {
            let tag = if image.tag.is_empty() {
                image.repository.clone()
            } else {
                format!("{}:{}", image.repository, image.tag)
            };
            plan.target_images.push(tag);
            reclaimable = reclaimable.saturating_add(image.size_bytes);
        }
    }

    if opts.stopped_containers {
        for container in &snapshot.containers {
            if matches!(
                container.state,
                ContainerState::Exited { .. } | ContainerState::Dead | ContainerState::Created
            ) {
                plan.target_containers.push(container.name.clone());
            }
        }
    }

    if opts.unused_volumes {
        for volume in &snapshot.volumes {
            if volume.attached_to.is_empty() {
                plan.target_volumes.push(volume.name.clone());
                reclaimable = reclaimable.saturating_add(volume.size_bytes.unwrap_or(0));
            }
        }
    }

    plan.reclaimable_bytes = reclaimable;
    plan
}
