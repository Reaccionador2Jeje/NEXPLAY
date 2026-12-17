use serde::{Deserialize, Serialize};
use std::{env, process::Stdio};
use tokio::process::Command;

const PREFIX: &str = "nexplay-";

#[derive(Debug, Serialize)]
pub struct IncusStatus {
    pub configured: bool,
    pub available: bool,
    pub server_name: Option<String>,
    pub server_version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Instance {
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub architecture: String,
    #[serde(default)]
    pub r#type: String,
    #[serde(default)]
    pub profiles: Vec<String>,
}

#[derive(Debug)]
pub enum IncusError {
    NotConfigured,
    InvalidName,
    Unavailable(String),
    CommandFailed(String),
    NotFound,
}

fn config() -> Option<(String, String)> {
    Some((
        env::var("NEXPLAY_INCUS_IMAGE").ok()?.trim().to_owned(),
        env::var("NEXPLAY_INCUS_PROFILE").unwrap_or_else(|_| "default".into()),
    ))
}

async fn run(args: &[&str]) -> Result<String, IncusError> {
    let output = Command::new("incus")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|error| IncusError::Unavailable(error.to_string()))?;

    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(IncusError::CommandFailed(if detail.is_empty() {
            format!("incus exited with {}", output.status)
        } else {
            detail
        }));
    }
    String::from_utf8(output.stdout).map_err(|error| IncusError::CommandFailed(error.to_string()))
}

pub async fn status() -> IncusStatus {
    let configured = config().is_some();
    match run(&["info", "--format=json"]).await {
        Ok(raw) => {
            let data: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
            IncusStatus {
                configured,
                available: true,
                server_name: data.pointer("/environment/server_name").and_then(|v| v.as_str()).map(str::to_owned),
                server_version: data.pointer("/environment/server_version").and_then(|v| v.as_str()).map(str::to_owned),
                error: None,
            }
        }
        Err(error) => IncusStatus {
            configured,
            available: false,
            server_name: None,
            server_version: None,
            error: Some(error_message(error)),
        },
    }
}

pub async fn list_instances() -> Result<Vec<Instance>, IncusError> {
    let raw = run(&["list", "--format=json"]).await?;
    let all: Vec<Instance> = serde_json::from_str(&raw)
        .map_err(|error| IncusError::CommandFailed(format!("invalid Incus JSON: {error}")))?;
    Ok(all.into_iter().filter(|instance| instance.name.starts_with(PREFIX)).collect())
}

pub async fn create_instance(suffix: &str) -> Result<Instance, IncusError> {
    if !valid_suffix(suffix) {
        return Err(IncusError::InvalidName);
    }
    let (image, profile) = config().ok_or(IncusError::NotConfigured)?;
    let name = format!("{PREFIX}{suffix}");
    // Arguments are passed directly to Incus; no shell is involved. Only configured
    // image/profile values can be used, and the public API cannot select either.
    run(&["launch", &image, &name, "--vm", "--profile", &profile]).await?;
    list_instances().await?.into_iter().find(|item| item.name == name).ok_or_else(|| {
        IncusError::CommandFailed("instance launched but was not returned by Incus".into())
    })
}

pub async fn delete_instance(name: &str) -> Result<(), IncusError> {
    if !name.starts_with(PREFIX) || !valid_suffix(&name[PREFIX.len()..]) {
        return Err(IncusError::InvalidName);
    }
    let instances = list_instances().await?;
    if !instances.iter().any(|instance| instance.name == name) {
        return Err(IncusError::NotFound);
    }
    run(&["delete", "--force", name]).await?;
    Ok(())
}

fn valid_suffix(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

pub fn error_message(error: IncusError) -> String {
    match error {
        IncusError::NotConfigured => "set NEXPLAY_INCUS_IMAGE to enable provisioning".into(),
        IncusError::InvalidName => "invalid NEXPLAY instance name".into(),
        IncusError::Unavailable(message) | IncusError::CommandFailed(message) => message,
        IncusError::NotFound => "NEXPLAY instance not found".into(),
    }
}
