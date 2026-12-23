mod local_runtime;
mod nelroot;
mod provider_metadata;

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::{env, time::Duration};
use url::Url;

#[derive(Debug, Deserialize)]
struct CommandEnvelope {
    command_id: String,
    command: AgentCommand,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AgentCommand {
    Ping,
    ListInstances,
    CreateInstance {
        name: String,
    },
    CreateGameInstance {
        name: String,
        launcher: String,
        launch_target: String,
    },
    DeleteInstance {
        name: String,
    },
}

#[derive(Serialize)]
struct CommandResult {
    status: &'static str,
    result: Option<serde_json::Value>,
    error: Option<String>,
}

/// Runtime backend selected for this host. The protocol and allowlist are the
/// same for both modes; only where the game executes differs.
enum Runtime {
    Remote(nelroot::ProviderRuntime),
    Local(local_runtime::LocalRuntime),
}

impl Runtime {
    fn from_env() -> Result<Self, String> {
        if provider_metadata::runtime_mode() == "local" {
            Ok(Runtime::Local(local_runtime::LocalRuntime::new()))
        } else {
            Ok(Runtime::Remote(nelroot::ProviderRuntime::from_env()?))
        }
    }

    fn list(&mut self) -> Result<Vec<nelroot::Instance>, String> {
        match self {
            Runtime::Remote(p) => p.list(),
            Runtime::Local(p) => p.list(),
        }
    }

    fn create(&mut self, name: &str) -> Result<nelroot::Instance, String> {
        match self {
            Runtime::Remote(p) => p.create(name),
            Runtime::Local(p) => p.create(name),
        }
    }

    fn create_game(
        &mut self,
        name: &str,
        launcher: &str,
        launch_target: &str,
    ) -> Result<nelroot::Instance, String> {
        match self {
            Runtime::Remote(p) => p.create_game(name, launcher, launch_target),
            Runtime::Local(p) => p.create_game(name, launcher, launch_target),
        }
    }

    fn delete(&mut self, name: &str) -> Result<(), String> {
        match self {
            Runtime::Remote(p) => p.delete(name),
            Runtime::Local(p) => p.delete(name),
        }
    }
}

fn required(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("missing required environment variable {name}"))
}

fn gateway_url() -> Result<Url, String> {
    let raw = required("NEXPLAY_GATEWAY_URL")?;
    let mut url =
        Url::parse(&raw).map_err(|error| format!("invalid NEXPLAY_GATEWAY_URL: {error}"))?;
    let local_http =
        url.scheme() == "http" && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if url.scheme() != "https" && !local_http {
        return Err(
            "gateway URL must use HTTPS (HTTP is allowed only for localhost testing)".into(),
        );
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "gateway URL must not contain credentials, query parameters or fragments".into(),
        );
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

fn valid_agent_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

async fn poll_once(
    client: &Client,
    base: &Url,
    agent_id: &str,
    provider: &mut Runtime,
) -> Result<(), String> {
    let token = required("NEXPLAY_AGENT_TOKEN")?;
    let heartbeat_url = base
        .join("api/agents/v1/heartbeat")
        .map_err(|error| error.to_string())?;
    let heartbeat = client
        .post(heartbeat_url)
        .bearer_auth(&token)
        .json(&serde_json::json!({"agent_id": agent_id, "metadata": provider_metadata::collect()}))
        .send()
        .await
        .map_err(|error| format!("provider heartbeat failed: {error}"))?;
    if !heartbeat.status().is_success() {
        return Err(format!(
            "provider heartbeat returned {}",
            heartbeat.status()
        ));
    }

    let poll_url = base
        .join("api/agents/v1/commands/next")
        .map_err(|error| error.to_string())?;
    let response = client
        .get(poll_url)
        .bearer_auth(&token)
        .query(&[("agent_id", agent_id)])
        .send()
        .await
        .map_err(|error| format!("gateway poll failed: {error}"))?;

    if response.status() == StatusCode::NO_CONTENT {
        return Ok(());
    }
    if !response.status().is_success() {
        return Err(format!("gateway poll returned {}", response.status()));
    }

    let envelope: CommandEnvelope = response
        .json()
        .await
        .map_err(|error| format!("invalid command response: {error}"))?;
    if envelope.command_id.is_empty()
        || envelope.command_id.len() > 128
        || !envelope
            .command_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("gateway returned an invalid command ID".into());
    }

    let execution = execute(envelope.command, provider);
    let payload = match execution {
        Ok(value) => CommandResult {
            status: "succeeded",
            result: Some(value),
            error: None,
        },
        Err(error) => CommandResult {
            status: "failed",
            result: None,
            error: Some(error),
        },
    };

    let result_url = base
        .join(&format!(
            "api/agents/v1/commands/{}/result",
            envelope.command_id
        ))
        .map_err(|error| error.to_string())?;
    let response = client
        .post(result_url)
        .bearer_auth(token)
        .json(&payload)
        .send()
        .await
        .map_err(|error| format!("could not report command result: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "gateway result endpoint returned {}",
            response.status()
        ));
    }
    Ok(())
}

fn execute(command: AgentCommand, provider: &mut Runtime) -> Result<serde_json::Value, String> {
    match command {
        AgentCommand::Ping => Ok(serde_json::json!({"status":"online"})),
        AgentCommand::ListInstances => {
            let items = provider.list()?;
            serde_json::to_value(items).map_err(|error| error.to_string())
        }
        AgentCommand::CreateInstance { name } => {
            let item = provider.create(&name)?;
            serde_json::to_value(item).map_err(|error| error.to_string())
        }
        AgentCommand::CreateGameInstance {
            name,
            launcher,
            launch_target,
        } => {
            let item = provider.create_game(&name, &launcher, &launch_target)?;
            serde_json::to_value(item).map_err(|error| error.to_string())
        }
        AgentCommand::DeleteInstance { name } => {
            provider.delete(&name)?;
            Ok(serde_json::json!({"deleted":name}))
        }
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let base = match gateway_url() {
        Ok(url) => url,
        Err(error) => {
            tracing::error!(%error, "invalid agent configuration");
            std::process::exit(2);
        }
    };
    let agent_id = match required("NEXPLAY_AGENT_ID") {
        Ok(value) if valid_agent_id(&value) => value,
        _ => {
            tracing::error!("NEXPLAY_AGENT_ID is missing or invalid");
            std::process::exit(2);
        }
    };
    if !matches!(required("NEXPLAY_AGENT_TOKEN"), Ok(value) if value.len() >= 32) {
        tracing::error!("NEXPLAY_AGENT_TOKEN must contain at least 32 characters");
        std::process::exit(2);
    }

    let mut provider = match Runtime::from_env() {
        Ok(provider) => provider,
        Err(error) => {
            tracing::error!(%error, "invalid NEXPLAY runtime configuration");
            std::process::exit(2);
        }
    };

    let interval = env::var("NEXPLAY_POLL_INTERVAL_SECS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| (2..=60).contains(value))
        .unwrap_or(5);
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("NEXPLAY-Agent/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client initialization failed");

    tracing::info!(%agent_id, runtime_mode = provider_metadata::runtime_mode(), poll_interval_secs = interval, "NEXPLAY host agent started");
    let mut ticker = tokio::time::interval(Duration::from_secs(interval));
    loop {
        ticker.tick().await;
        if let Err(error) = poll_once(&client, &base, &agent_id, &mut provider).await {
            tracing::warn!(%error, "agent poll cycle failed");
        }
    }
}
