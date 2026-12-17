use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    process::{Child, Command, Stdio},
};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launcher {
    Steam,
    Epic,
    Other,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Exited,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameSession {
    pub id: String,
    /// Steam App ID or Heroic game/app slug, never an arbitrary shell command.
    pub game: String,
    pub launcher: Launcher,
    pub state: SessionState,
    pub process_id: Option<u32>,
    pub created_at: String,
}

struct SessionEntry {
    public: GameSession,
    child: Child,
}

#[derive(Default)]
pub struct SessionStore {
    sessions: HashMap<String, SessionEntry>,
}

#[derive(Debug)]
pub enum LaunchError {
    InvalidGameId,
    UnsupportedLauncher,
    LauncherUnavailable(String),
    SpawnFailed(String),
}

impl SessionStore {
    pub fn create(
        &mut self,
        game: String,
        launcher: Launcher,
    ) -> Result<GameSession, LaunchError> {
        let mut child = spawn_game(&game, launcher)?;
        let id = Uuid::new_v4().to_string();
        let created_at = OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let public = GameSession {
            id: id.clone(),
            game,
            launcher,
            state: SessionState::Running,
            process_id: Some(child.id()),
            created_at,
        };
        // Keep stdout/stderr detached from the API process and avoid pipe backpressure.
        let _ = child.stdout.take();
        let _ = child.stderr.take();
        self.sessions.insert(id, SessionEntry {
            public: public.clone(),
            child,
        });
        Ok(public)
    }

    pub fn list(&mut self) -> Vec<GameSession> {
        let mut result = Vec::with_capacity(self.sessions.len());
        for entry in self.sessions.values_mut() {
            if matches!(entry.public.state, SessionState::Running) {
                if let Ok(Some(_)) = entry.child.try_wait() {
                    entry.public.state = SessionState::Exited;
                    entry.public.process_id = None;
                }
            }
            result.push(entry.public.clone());
        }
        result.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        result
    }

    pub fn remove(&mut self, id: &str) -> bool {
        if let Some(mut entry) = self.sessions.remove(id) {
            if matches!(entry.public.state, SessionState::Running) {
                let _ = entry.child.kill();
            }
            let _ = entry.child.wait();
            true
        } else {
            false
        }
    }
}

fn valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.')
        })
}

fn spawn_game(game: &str, launcher: Launcher) -> Result<Child, LaunchError> {
    let (program, args, flatpak_id) = match launcher {
        Launcher::Steam => {
            if game.is_empty() || game.len() > 12 || !game.bytes().all(|b| b.is_ascii_digit()) {
                return Err(LaunchError::InvalidGameId);
            }
            ("steam", vec!["-applaunch".to_owned(), game.to_owned()], "com.valvesoftware.Steam")
        }
        Launcher::Epic => {
            if !valid_slug(game) {
                return Err(LaunchError::InvalidGameId);
            }
            (
                "heroic",
                vec![format!("heroic://launch/{game}")],
                "com.heroicgameslauncher.hgl",
            )
        }
        Launcher::Other => return Err(LaunchError::UnsupportedLauncher),
    };

    match Command::new(program)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => Ok(child),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Command::new("flatpak")
                .arg("run")
                .arg(flatpak_id)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|fallback| LaunchError::LauncherUnavailable(format!(
                    "{program} and Flatpak launcher unavailable: {fallback}"
                )))
        }
        Err(error) => Err(LaunchError::SpawnFailed(format!("{program}: {error}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_requires_numeric_app_id() {
        assert!(matches!(spawn_game("../shell", Launcher::Steam), Err(LaunchError::InvalidGameId)));
    }

    #[test]
    fn heroic_slug_rejects_shell_metacharacters() {
        assert!(!valid_slug("game;touch-pwned"));
        assert!(!valid_slug("../game"));
        assert!(valid_slug("game_name-123"));
    }

    #[test]
    fn other_launcher_is_disabled_until_sandboxed() {
        assert!(matches!(spawn_game("anything", Launcher::Other), Err(LaunchError::UnsupportedLauncher)));
    }
}
