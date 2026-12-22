# NEXPLAY Node Agent

The outbound-only Rust agent for NEXPLAY Linux providers. It integrates the NELRoot Rust library directly; it does not invoke the NELRoot CLI or Incus.

## Install

From the cloned repository:

```sh
cargo install --path agent
```

From crates.io after publication:

```sh
cargo install nexplay-agent
```

The executable is `nexplay-agent`.

## Configure

The provider host must be Linux, run the agent as an unprivileged user, and have a NELRoot image already registered in that user's NELRoot image catalog.

Set these variables:

- `NEXPLAY_GATEWAY_URL`: NEXPLAY HTTPS gateway URL.
- `NEXPLAY_AGENT_ID`: provider identifier.
- `NEXPLAY_AGENT_TOKEN`: provider token (at least 32 characters).
- `NEXPLAY_NELROOT_IMAGE`: locally registered NELRoot image name.
- `NEXPLAY_NELROOT_MANIFEST`: path to a provider-owned TOML service manifest.

The manifest is validated by NELRoot and must define exactly one service for each NEXPLAY instance. The gateway can request an instance name, but cannot send commands, arguments, image references, mounts, or environment variables.

Example manifest shape (the executable must exist inside the selected image):

```toml
schema_version = 1

[[services]]
name = "session"
command = "/usr/bin/example-service"
args = []
working_directory = "/"
restart = "never"
```

The current NELRoot runtime uses private user, mount, PID and network namespaces. Guest networking is not published, GPU/device access is not implemented, and the service supervisor is in-process. Stopping the agent stops the services it owns. This is an experimental runtime integration, not yet a production cloud-gaming sandbox.

## Game launch commands

The gateway can queue a `create_game_instance` command only through the session orchestrator. The agent accepts two fixed guest launchers:

- Steam: `/usr/bin/steam -applaunch <numeric-app-id>`
- Heroic: `/usr/bin/heroic run <validated-game-slug>`

The executable path is selected by the agent, never supplied by the gateway. Steam targets must contain only 1–12 digits. Heroic targets must be lowercase slugs of up to 64 characters. The selected launcher must already exist inside the provider's registered NELRoot image; otherwise provisioning reports a failed command. No host shell is invoked and no arbitrary executable or argument list is accepted.

A successful command means NELRoot spawned the launcher process inside its rootless guest service. It does **not** prove that the game finished loading, that the game is compatible, or that video/audio streaming is available. GPU/device access and guest network publishing remain unsupported.


The Worker provider registry and durable command queue are in `worker/`. It leases one allowlisted command at a time for 60 seconds and retries abandoned leases up to five attempts. Results are posted automatically by the agent. The supported command types are `ping`, `list_instances`, `create_instance`, orchestrator-only `create_game_instance` and `delete_instance`; arbitrary shell execution is not supported.

## License

BSD-3-Clause. See the repository LICENSE file.
