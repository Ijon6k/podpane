use std::collections::BTreeMap;

use crate::error::CoreError;

use super::tokenizer::tokenize_command;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ParsedContainerSpec {
    pub runtime: String,
    pub service_name: String,
    pub container_name: Option<String>,
    pub hostname: Option<String>,
    pub image: String,
    pub command: Vec<String>,
    pub entrypoint: Option<String>,
    pub ports: Vec<String>,
    pub volumes: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub env_files: Vec<String>,
    pub networks: Vec<String>,
    pub pod: Option<String>,
    pub restart: Option<String>,
    pub user: Option<String>,
    pub workdir: Option<String>,
    pub labels: BTreeMap<String, String>,
    pub cpus: Option<String>,
    pub memory: Option<String>,
    pub cap_add: Vec<String>,
    pub cap_drop: Vec<String>,
    pub privileged: bool,
    pub detach: bool,
    pub remove_on_exit: bool,
    pub tty: bool,
    pub interactive: bool,
    pub pull_policy: Option<String>,
    pub warnings: Vec<String>,
}

impl ParsedContainerSpec {
    fn new(runtime: String) -> Self {
        Self {
            runtime,
            service_name: "app".to_string(),
            container_name: None,
            hostname: None,
            image: String::new(),
            command: Vec::new(),
            entrypoint: None,
            ports: Vec::new(),
            volumes: Vec::new(),
            env: BTreeMap::new(),
            env_files: Vec::new(),
            networks: Vec::new(),
            pod: None,
            restart: None,
            user: None,
            workdir: None,
            labels: BTreeMap::new(),
            cpus: None,
            memory: None,
            cap_add: Vec::new(),
            cap_drop: Vec::new(),
            privileged: false,
            detach: false,
            remove_on_exit: false,
            tty: false,
            interactive: false,
            pull_policy: None,
            warnings: Vec::new(),
        }
    }
}

pub fn parse_run_command(input: &str) -> Result<ParsedContainerSpec, CoreError> {
    let tokens = tokenize_command(input)?;
    if tokens.is_empty() {
        return Err(CoreError::CliParse("command is empty".to_string()));
    }

    let (runtime, mut idx) = parse_command_prefix(&tokens)?;
    let mut spec = ParsedContainerSpec::new(runtime);

    while idx < tokens.len() {
        let token = &tokens[idx];
        if token == "--" {
            idx += 1;
            break;
        }
        if !token.starts_with('-') || token == "-" {
            break;
        }

        let (flag, inline_val) = split_flag(token);
        idx += 1;

        match flag {
            "-d" | "--detach" => spec.detach = true,
            "--rm" => spec.remove_on_exit = true,
            "-i" | "--interactive" => spec.interactive = true,
            "-t" | "--tty" => spec.tty = true,
            "--privileged" => spec.privileged = true,
            "--name" => {
                spec.container_name = Some(next_value(flag, inline_val, &tokens, &mut idx)?)
            }
            "--hostname" | "-h" => {
                spec.hostname = Some(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--restart" => spec.restart = Some(next_value(flag, inline_val, &tokens, &mut idx)?),
            "-p" | "--publish" => {
                spec.ports
                    .push(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "-v" | "--volume" => {
                spec.volumes
                    .push(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--mount" => {
                let raw = next_value(flag, inline_val, &tokens, &mut idx)?;
                if let Some(converted) = convert_mount_spec(&raw) {
                    spec.volumes.push(converted);
                } else {
                    spec.warnings
                        .push(format!("unsupported --mount syntax kept as note: {raw}"));
                }
            }
            "-e" | "--env" => {
                let raw = next_value(flag, inline_val, &tokens, &mut idx)?;
                let (k, v) = raw
                    .split_once('=')
                    .map_or((raw.as_str(), ""), |(k, v)| (k, v));
                spec.env.insert(k.to_string(), v.to_string());
            }
            "--env-file" => {
                spec.env_files
                    .push(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--network" | "--net" => {
                spec.networks
                    .push(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--pod" => spec.pod = Some(next_value(flag, inline_val, &tokens, &mut idx)?),
            "-u" | "--user" => spec.user = Some(next_value(flag, inline_val, &tokens, &mut idx)?),
            "-w" | "--workdir" => {
                spec.workdir = Some(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--entrypoint" => {
                spec.entrypoint = Some(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "-l" | "--label" => {
                let raw = next_value(flag, inline_val, &tokens, &mut idx)?;
                let (k, v) = raw
                    .split_once('=')
                    .map_or((raw.as_str(), ""), |(k, v)| (k, v));
                spec.labels.insert(k.to_string(), v.to_string());
            }
            "--cpus" => spec.cpus = Some(next_value(flag, inline_val, &tokens, &mut idx)?),
            "-m" | "--memory" => {
                spec.memory = Some(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--cap-add" => {
                spec.cap_add
                    .push(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--cap-drop" => {
                spec.cap_drop
                    .push(next_value(flag, inline_val, &tokens, &mut idx)?);
            }
            "--pull" => spec.pull_policy = Some(next_value(flag, inline_val, &tokens, &mut idx)?),
            _ if is_bundled_short_bools(flag) => {
                for ch in flag.chars().skip(1) {
                    match ch {
                        'd' => spec.detach = true,
                        'i' => spec.interactive = true,
                        't' => spec.tty = true,
                        _ => {}
                    }
                }
            }
            _ => {
                if inline_val.is_none()
                    && tokens.get(idx).is_some_and(|next| !next.starts_with('-'))
                    && looks_like_value_flag(flag)
                {
                    let val = &tokens[idx];
                    spec.warnings.push(format!("ignored flag {flag} {val}"));
                    idx += 1;
                } else {
                    spec.warnings.push(format!("ignored flag {token}"));
                }
            }
        }
    }

    if idx >= tokens.len() {
        return Err(CoreError::CliParse("missing container image".to_string()));
    }

    spec.image = tokens[idx].clone();
    idx += 1;
    if idx < tokens.len() {
        spec.command = tokens[idx..].to_vec();
    }

    spec.service_name = derive_service_name(spec.container_name.as_deref(), &spec.image);
    Ok(spec)
}

fn parse_command_prefix(tokens: &[String]) -> Result<(String, usize), CoreError> {
    let runtime = tokens[0].to_ascii_lowercase();
    if runtime != "docker" && runtime != "podman" {
        return Err(CoreError::CliParse(
            "command must start with 'docker' or 'podman'".to_string(),
        ));
    }

    if tokens.get(1).map(String::as_str) == Some("run") {
        return Ok((runtime, 2));
    }
    if tokens.get(1).map(String::as_str) == Some("container")
        && tokens.get(2).map(String::as_str) == Some("run")
    {
        return Ok((runtime, 3));
    }

    Err(CoreError::CliParse(
        "expected 'run' or 'container run' subcommand".to_string(),
    ))
}

fn split_flag(token: &str) -> (&str, Option<&str>) {
    if let Some((flag, val)) = token.split_once('=') {
        (flag, Some(val))
    } else {
        (token, None)
    }
}

fn next_value(
    flag: &str,
    inline_val: Option<&str>,
    tokens: &[String],
    idx: &mut usize,
) -> Result<String, CoreError> {
    if let Some(val) = inline_val {
        return Ok(val.to_string());
    }
    let Some(val) = tokens.get(*idx) else {
        return Err(CoreError::CliParse(format!(
            "flag '{flag}' requires a value"
        )));
    };
    *idx += 1;
    Ok(val.clone())
}

fn is_bundled_short_bools(flag: &str) -> bool {
    flag.starts_with('-')
        && !flag.starts_with("--")
        && flag.len() > 2
        && flag.chars().skip(1).all(|c| matches!(c, 'd' | 'i' | 't'))
}

fn looks_like_value_flag(flag: &str) -> bool {
    matches!(
        flag,
        "--log-driver"
            | "--log-opt"
            | "--add-host"
            | "--dns"
            | "--device"
            | "--pid"
            | "--ipc"
            | "--uts"
            | "--security-opt"
            | "--ulimit"
            | "--health-cmd"
    )
}

fn convert_mount_spec(raw: &str) -> Option<String> {
    let mut source = None;
    let mut target = None;
    let mut read_only = false;

    for part in raw.split(',') {
        let (k, v) = part.split_once('=')?;
        match k.trim() {
            "source" | "src" => source = Some(v.trim()),
            "destination" | "dst" | "target" => target = Some(v.trim()),
            "readonly" | "ro" => read_only = v.trim() == "true" || v.trim() == "1",
            "type" | "bind-propagation" => {}
            _ => {}
        }
    }

    let src = source?;
    let dst = target?;
    if read_only {
        Some(format!("{src}:{dst}:ro"))
    } else {
        Some(format!("{src}:{dst}"))
    }
}

fn derive_service_name(container_name: Option<&str>, image: &str) -> String {
    if let Some(name) = container_name
        && !name.trim().is_empty()
    {
        return sanitize_service_name(name);
    }
    let without_digest = image.split('@').next().unwrap_or(image);
    let last_segment = without_digest.rsplit('/').next().unwrap_or(without_digest);
    let repo = last_segment.split(':').next().unwrap_or("app");
    sanitize_service_name(repo)
}

fn sanitize_service_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('-');
    if trimmed.is_empty() {
        "app".to_string()
    } else {
        trimmed.to_string()
    }
}
