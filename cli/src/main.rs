use clap::{Parser, Subcommand, ValueEnum};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process,
    time::Duration,
};

#[derive(Parser)]
#[command(name = "nexplay", version, about = "NEXPLAY command-line client")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Save the API URL and access token.
    Login {
        /// NEXPLAY API base URL.
        #[arg(long, default_value = "http://127.0.0.1:8787")]
        url: String,
        /// API token. Prefer NEXPLAY_API_TOKEN to avoid shell history.
        #[arg(long, env = "NEXPLAY_API_TOKEN")]
        token: Option<String>,
    },
    /// Remove the saved access token.
    Logout,
    /// Show or update local CLI configuration.
    Config {
        #[command(subcommand)]
        action: Option<ConfigCommand>,
    },
    /// Check API connectivity and local CLI configuration.
    Doctor,
    /// Show detected game runtime components.
    Runtime,
    /// Show streaming runtime status.
    Streaming,
    /// Manage NEXPLAY Incus instances.
    Instance {
        #[command(subcommand)]
        action: InstanceCommand,
    },
    /// Manage game sessions.
    Session {
        #[command(subcommand)]
        action: SessionCommand,
    },
}

#[derive(Subcommand)]
enum ConfigCommand {
    /// Change the API base URL.
    SetUrl { url: String },
}

#[derive(Subcommand)]
enum InstanceCommand {
    /// List NEXPLAY-managed instances.
    List,
    /// Create an instance from the host's configured image/profile.
    Create { name: String },
    /// Delete a NEXPLAY-managed instance.
    Delete { name: String },
}

#[derive(Subcommand)]
enum SessionCommand {
    /// List game sessions.
    List,
    /// Launch a game using an installed launcher.
    Launch {
        #[arg(long, value_enum)]
        launcher: Launcher,
        #[arg(long)]
        game: String,
    },
    /// Stop a tracked session.
    Stop { id: String },
}

#[derive(Clone, ValueEnum)]
enum Launcher {
    Steam,
    Epic,
}

impl Launcher {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Steam => "steam",
            Self::Epic => "epic",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct Config {
    #[serde(default = "default_url")]
    api_url: String,
    #[serde(default)]
    api_token: Option<String>,
}

fn default_url() -> String {
    "http://127.0.0.1:8787".into()
}

fn config_path() -> Result<PathBuf, String> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "cannot determine config directory (set HOME or XDG_CONFIG_HOME)".to_string())?;
    Ok(base.join("nexplay").join("config.json"))
}

fn load_config() -> Result<Config, String> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(Config { api_url: default_url(), api_token: None });
    }
    let raw = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    serde_json::from_str(&raw).map_err(|error| format!("invalid config file: {error}"))
}

fn save_config(config: &Config) -> Result<(), String> {
    let path = config_path()?;
    let parent = path.parent().ok_or_else(|| "invalid config path".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("cannot create config directory: {error}"))?;
    let serialized = serde_json::to_vec_pretty(config).map_err(|error| error.to_string())?;
    fs::write(&path, serialized).map_err(|error| format!("cannot write config: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("cannot secure config permissions: {error}"))?;
    }
    Ok(())
}

fn api_client(config: &Config) -> Result<(Client, String), String> {
    let mut base = reqwest::Url::parse(&config.api_url)
        .map_err(|error| format!("invalid API URL: {error}"))?;
    let local_http = base.scheme() == "http"
        && matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if (base.scheme() != "https" && !local_http) || base.host_str().is_none() {
        return Err("API URL must use HTTPS (HTTP is allowed only for localhost testing)".into());
    }
    if !base.username().is_empty() || base.password().is_some() || base.query().is_some() || base.fragment().is_some() {
        return Err("API URL must not contain credentials, query parameters or fragments".into());
    }
    if !base.path().ends_with('/') {
        let path = format!("{}/", base.path());
        base.set_path(&path);
    }
    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("NEXPLAY-CLI/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())?;
    Ok((client, base.to_string()))
}

fn request(config: &Config, method: reqwest::Method, path: &str, body: Option<serde_json::Value>) -> Result<(), String> {
    let (client, base) = api_client(config)?;
    let url = format!("{}{}", base, path.trim_start_matches('/'));
    let mut builder = client.request(method, url);
    if let Some(token) = &config.api_token {
        builder = builder.bearer_auth(token);
    }
    if let Some(payload) = body {
        builder = builder.json(&payload);
    }
    let response = builder.send().map_err(|error| format!("API request failed: {error}"))?;
    let status = response.status();
    let text = response.text().map_err(|error| error.to_string())?;
    if !status.is_success() {
        return Err(if text.is_empty() {
            format!("API returned HTTP {status}")
        } else {
            format!("API returned HTTP {status}: {text}")
        });
    }
    if !text.is_empty() {
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(value) => println!("{}", serde_json::to_string_pretty(&value).unwrap_or(text)),
            Err(_) => println!("{text}"),
        }
    } else {
        println!("OK ({status})");
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let args = Args::parse();
    match args.command {
        Command::Login { url, token } => {
            let token = match token {
                Some(value) if !value.trim().is_empty() => value,
                _ => {
                    print!("NEXPLAY API token: ");
                    io::stdout().flush().map_err(|error| error.to_string())?;
                    let mut value = String::new();
                    io::stdin().read_line(&mut value).map_err(|error| error.to_string())?;
                    value.trim().to_owned()
                }
            };
            if token.len() < 16 {
                return Err("token looks too short; check the API token you were given".into());
            }
            let config = Config { api_url: url, api_token: Some(token) };
            api_client(&config)?;
            save_config(&config)?;
            println!("NEXPLAY CLI configured.");
        }
        Command::Logout => {
            let mut config = load_config()?;
            config.api_token = None;
            save_config(&config)?;
            println!("Saved NEXPLAY token removed.");
        }
        Command::Config { action } => {
            let mut config = load_config()?;
            match action {
                Some(ConfigCommand::SetUrl { url }) => {
                    config.api_url = url;
                    api_client(&config)?;
                    save_config(&config)?;
                    println!("API URL updated.");
                }
                None => {
                    println!("API URL: {}", config.api_url);
                    println!("Token: {}", if config.api_token.is_some() { "configured" } else { "not configured" });
                    println!("Config: {}", config_path()?.display());
                }
            }
        }
        Command::Doctor => {
            let config = load_config()?;
            let (client, base) = api_client(&config)?;
            let response = client.get(format!("{base}healthz")).send()
                .map_err(|error| format!("cannot reach NEXPLAY API: {error}"))?;
            if !response.status().is_success() {
                return Err(format!("NEXPLAY API returned HTTP {}", response.status()));
            }
            println!("NEXPLAY API: reachable");
            println!("API URL: {}", config.api_url);
            println!("Authentication: {}", if config.api_token.is_some() { "token configured" } else { "no token configured" });
            println!("CLI config: {}", config_path()?.display());
        }
        Command::Runtime => request(&load_config()?, reqwest::Method::GET, "api/v1/runtime", None)?,
        Command::Streaming => request(&load_config()?, reqwest::Method::GET, "api/v1/streaming", None)?,
        Command::Instance { action } => {
            let config = load_config()?;
            match action {
                InstanceCommand::List => request(&config, reqwest::Method::GET, "api/v1/infrastructure/incus/instances", None)?,
                InstanceCommand::Create { name } => request(&config, reqwest::Method::POST, "api/v1/infrastructure/incus/instances", Some(serde_json::json!({"name":name})))?,
                InstanceCommand::Delete { name } => request(&config, reqwest::Method::DELETE, &format!("api/v1/infrastructure/incus/instances/{}", name), None)?,
            }
        }
        Command::Session { action } => {
            let config = load_config()?;
            match action {
                SessionCommand::List => request(&config, reqwest::Method::GET, "api/v1/sessions", None)?,
                SessionCommand::Launch { launcher, game } => request(
                    &config,
                    reqwest::Method::POST,
                    "api/v1/sessions",
                    Some(serde_json::json!({"launcher":launcher.as_str(),"game":game})),
                )?,
                SessionCommand::Stop { id } => request(&config, reqwest::Method::DELETE, &format!("api/v1/sessions/{id}"), None)?,
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("nexplay: {error}");
        process::exit(1);
    }
}
