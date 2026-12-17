use serde::{Deserialize, Serialize};
use std::{env, process::Stdio};
use tokio::process::Command;

const PREFIX: &str = "nexplay-";

#[derive(Debug, Serialize, Deserialize)]
pub struct Instance {
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub architecture: String,
    #[serde(default)]
    pub r#type: String,
}

#[derive(Debug)]
pub enum Error {
    NotConfigured,
    InvalidName,
    Command(String),
    NotFound,
}

fn image_and_profile() -> Result<(String, String), Error> {
    let image = env::var("NEXPLAY_INCUS_IMAGE").map_err(|_| Error::NotConfigured)?;
    let image = image.trim().to_owned();
    if image.is_empty() || image.len() > 200 || image.chars().any(char::is_whitespace) {
        return Err(Error::NotConfigured);
    }
    let profile = env::var("NEXPLAY_INCUS_PROFILE").unwrap_or_else(|_| "default".into());
    if !valid_profile(&profile) {
        return Err(Error::NotConfigured);
    }
    Ok((image, profile))
}

async fn run(args: &[&str]) -> Result<String, Error> {
    let output = Command::new("incus")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|error| Error::Command(format!("cannot execute incus: {error}")))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(Error::Command(if detail.is_empty() {
            format!("incus exited with {}", output.status)
        } else {
            detail
        }));
    }
    String::from_utf8(output.stdout).map_err(|error| Error::Command(error.to_string()))
}

pub async fn list() -> Result<Vec<Instance>, Error> {
    let raw = run(&["list", "--format=json"]).await?;
    let instances: Vec<Instance> = serde_json::from_str(&raw)
        .map_err(|error| Error::Command(format!("invalid Incus JSON: {error}")))?;
    Ok(instances.into_iter().filter(|item| item.name.starts_with(PREFIX)).collect())
}

pub async fn create(suffix: &str) -> Result<Instance, Error> {
    if !valid_suffix(suffix) {
        return Err(Error::InvalidName);
    }
    let (image, profile) = image_and_profile()?;
    let name = format!("{PREFIX}{suffix}");
    run(&["launch", &image, &name, "--vm", "--profile", &profile]).await?;
    list().await?.into_iter().find(|item| item.name == name)
        .ok_or_else(|| Error::Command("Incus created the instance but did not return it".into()))
}

pub async fn delete(name: &str) -> Result<(), Error> {
    let Some(suffix) = name.strip_prefix(PREFIX) else {
        return Err(Error::InvalidName);
    };
    if !valid_suffix(suffix) {
        return Err(Error::InvalidName);
    }
    if !list().await?.iter().any(|item| item.name == name) {
        return Err(Error::NotFound);
    }
    run(&["delete", "--force", name]).await?;
    Ok(())
}

fn valid_suffix(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn valid_profile(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn error_text(error: Error) -> String {
    match error {
        Error::NotConfigured => "Incus image/profile configuration is missing or invalid".into(),
        Error::InvalidName => "invalid managed instance name".into(),
        Error::Command(message) => message,
        Error::NotFound => "managed instance not found".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_name_validation_is_strict() {
        assert!(valid_suffix("vm-01"));
        assert!(!valid_suffix("../vm"));
        assert!(!valid_suffix("VM"));
        assert!(!valid_suffix("-bad"));
        assert!(!valid_suffix("bad-"));
    }

    #[test]
    fn profile_validation_rejects_arguments() {
        assert!(valid_profile("default"));
        assert!(!valid_profile("default;rm"));
        assert!(!valid_profile("../root"));
    }
}
