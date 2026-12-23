use crate::nelroot::Instance;
use std::{env, process::Stdio};

/// Local runtime: the game runs directly on the player's own Linux host.
///
/// This deliberately skips NELRoot: the player's machine already owns its GPU
/// and display, so no guest, GPU passthrough or video transport is involved.
/// Only the same allowlisted launcher commands used by the remote path are
/// accepted, and only fixed executable paths are used (no shell).
pub struct LocalRuntime;

impl LocalRuntime {
    pub fn new() -> Self {
        Self
    }

    pub fn list(&mut self) -> Result<Vec<Instance>, String> {
        Ok(Vec::new())
    }

    pub fn create(&mut self, suffix: &str) -> Result<Instance, String> {
        if !valid_suffix(suffix) {
            return Err("invalid NEXPLAY instance name".into());
        }
        Ok(Instance {
            name: format!("nexplay-{suffix}"),
            status: "running".into(),
            architecture: env::consts::ARCH.to_owned(),
            r#type: "local".into(),
        })
    }

    pub fn create_game(
        &mut self,
        suffix: &str,
        launcher: &str,
        launch_target: &str,
    ) -> Result<Instance, String> {
        if !valid_suffix(suffix) {
            return Err("invalid NEXPLAY instance name".into());
        }
        let (executable, args) = match launcher {
            "steam" if valid_steam_app_id(launch_target) => (
                "steam",
                vec!["-applaunch".to_owned(), launch_target.to_owned()],
            ),
            "heroic" if valid_heroic_slug(launch_target) => {
                ("heroic", vec!["run".to_owned(), launch_target.to_owned()])
            }
            "steam" | "heroic" => return Err("invalid game launch target".into()),
            _ => return Err("unsupported game launcher".into()),
        };

        std::process::Command::new(executable)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("could not start local launcher: {error}"))?;

        Ok(Instance {
            name: format!("nexplay-{suffix}"),
            status: "running".into(),
            architecture: env::consts::ARCH.to_owned(),
            r#type: "local".into(),
        })
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        if !name.starts_with("nexplay-") {
            return Err("invalid NEXPLAY instance name".into());
        }
        Ok(())
    }
}

fn valid_steam_app_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 12 && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_heroic_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn valid_suffix(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 48
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_targets_are_strictly_validated() {
        assert!(valid_steam_app_id("570"));
        assert!(!valid_steam_app_id("570;id"));
        assert!(valid_heroic_slug("my-game"));
        assert!(!valid_heroic_slug("../game"));
        assert!(valid_suffix("session-01"));
        assert!(!valid_suffix("-bad"));
    }
}
