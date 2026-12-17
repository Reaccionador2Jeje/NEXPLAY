# NEXPLAY CLI

The official command-line client for the NEXPLAY API.

## Install

From a cloned NEXPLAY repository:

```sh
cargo install --path cli
```

From crates.io after publication:

```sh
cargo install nexplay-cli
```

The installed executable is `nexplay`.

## Configure

```sh
nexplay login --url http://127.0.0.1:8787 --token "$NEXPLAY_API_TOKEN"
nexplay config
nexplay doctor
```

The token is stored in the user's NEXPLAY config file. On Unix, the file is created with owner-only permissions. Do not pass a token directly in a shared terminal or shell history; prefer an environment variable.

Config location: `$XDG_CONFIG_HOME/nexplay/config.json`, or `~/.config/nexplay/config.json`.

## Commands

```text
nexplay login [--url URL] [--token TOKEN]
nexplay logout
nexplay config
nexplay config set-url URL
nexplay doctor
nexplay runtime
nexplay streaming
nexplay instance list
nexplay instance create NAME
nexplay instance delete NAME
nexplay session list
nexplay session launch --launcher steam|epic --game GAME_ID
nexplay session stop SESSION_ID
```

The CLI uses the currently implemented NEXPLAY HTTP API. Host registration, remote node inventory and account management are not exposed yet because the Cloudflare Worker/D1 control plane is still under development.

## License

BSD-3-Clause. See the repository LICENSE file.
