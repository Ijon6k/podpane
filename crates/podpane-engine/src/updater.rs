use std::time::Duration;

use serde::Deserialize;

use crate::error::EngineError;

pub const GITHUB_RELEASES_LATEST_URL: &str =
    "https://api.github.com/repos/ijon6k/podpane/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckOutcome {
    UpToDate {
        current: String,
        latest: String,
    },
    UpdateAvailable {
        current: String,
        latest: String,
        release_url: String,
    },
    NoPublishedRelease {
        current: String,
    },
}

#[derive(Debug, Deserialize)]
struct GitHubReleasePayload {
    tag_name: String,
    html_url: Option<String>,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let stripped = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let core = stripped.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn compare_release_version(
    current: &str,
    latest_tag: &str,
    release_url: Option<String>,
) -> Result<UpdateCheckOutcome, EngineError> {
    let cur = parse_semver(current).ok_or_else(|| {
        EngineError::InvalidInput(format!("invalid current version string: {current}"))
    })?;
    let latest = parse_semver(latest_tag).ok_or_else(|| {
        EngineError::InvalidInput(format!(
            "invalid release tag returned by GitHub: {latest_tag}"
        ))
    })?;

    let latest_clean = latest_tag
        .trim()
        .strip_prefix('v')
        .unwrap_or(latest_tag.trim());
    if latest > cur {
        Ok(UpdateCheckOutcome::UpdateAvailable {
            current: current.to_string(),
            latest: latest_clean.to_string(),
            release_url: release_url.unwrap_or_else(|| {
                format!("https://github.com/ijon6k/podpane/releases/tag/v{latest_clean}")
            }),
        })
    } else {
        Ok(UpdateCheckOutcome::UpToDate {
            current: current.to_string(),
            latest: latest_clean.to_string(),
        })
    }
}

pub async fn fetch_latest_release(
    endpoint_url: &str,
    current_version: &str,
) -> Result<UpdateCheckOutcome, EngineError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent(format!("Podpane/{current_version}"))
        .build()
        .map_err(|err| {
            EngineError::Transport(format!("failed to build HTTP updater client: {err}"))
        })?;

    let response = client
        .get(endpoint_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|err| EngineError::Transport(format!("update check request failed: {err}")))?;

    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateCheckOutcome::NoPublishedRelease {
            current: current_version.to_string(),
        });
    }
    if !status.is_success() {
        let code = status.as_u16();
        let body = response.text().await.unwrap_or_default();
        return Err(EngineError::Http {
            status: code,
            message: if body.trim().is_empty() {
                status.to_string()
            } else {
                body
            },
        });
    }

    let payload: GitHubReleasePayload = response.json().await.map_err(|err| {
        EngineError::Transport(format!("failed to decode GitHub release response: {err}"))
    })?;
    compare_release_version(current_version, &payload.tag_name, payload.html_url)
}
