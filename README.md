# NEXPLAY

AtDev's Linux-based cloud gaming platform: run games on GPU-equipped Linux hosts and stream them to Android and desktop clients.

## MVP implemented

- Rust HTTP control plane with health, runtime diagnostics, streaming diagnostics and local development session endpoints.
- Steam game launch through a numeric Steam App ID.
- Epic library launch through Heroic using a validated game slug.
- Session process tracking; deleting a session stops the tracked launcher process.
- Optional legacy Incus infrastructure adapter in the local server API.
- Rust host agent with native NELRoot library integration, authenticated outbound polling and a strict command allowlist.
- Debian/Ubuntu host installer for Steam, Heroic and Sunshine via Flatpak.
- GitHub Actions CI and tagged Linux server/agent releases for x86_64 and aarch64.

This is an early infrastructure prototype, **not yet a public multi-user cloud gaming service**. It does not provide GPU scheduling, multi-host orchestration, user isolation, billing, or finished Android/desktop applications. Session metadata is in memory and resets when the server restarts.

## Host agent

The agent runs on a Linux provider host with NELRoot configured and opens outbound HTTPS requests to the NEXPLAY gateway. It links the NELRoot Rust library directly; it does not spawn the NELRoot CLI, invoke Incus, expose an inbound port, or expose a runtime control socket. The gateway protocol implemented by the agent is:

- `GET /api/agents/v1/commands/next?agent_id=HOST_ID` — returns HTTP 204 when no command is queued, or a JSON command envelope.
- `POST /api/agents/v1/commands/{command_id}/result` — reports the command result.

Command envelope format:

```json
{
  "command_id": "unique-command-id",
  "command": { "type": "ping" }
}
```

Allowed command types are `ping`, `list_instances`, `create_instance` with a validated suffix, and `delete_instance` with a `nexplay-*` name. The agent does not accept shell commands, arbitrary arguments, image names, profiles, mounts or environment variables from the gateway. Create operations use a locally registered NELRoot image and a provider-owned TOML service manifest.

Build and configure:

```sh
cargo build --release -p nexplay-agent

export NEXPLAY_GATEWAY_URL='https://your-worker.example.workers.dev/'
export NEXPLAY_AGENT_ID='copi-host-01'
export NEXPLAY_AGENT_TOKEN='use-a-random-secret-of-at-least-32-characters'
export NEXPLAY_NELROOT_IMAGE='ubuntu-24.04'
export NEXPLAY_NELROOT_MANIFEST='/etc/nexplay/provider-service.toml'

./target/release/nexplay-agent
```

For local protocol development only, the agent permits plain HTTP when the gateway host is localhost or a loopback IP. Production endpoints must use HTTPS. Run the agent as an unprivileged host user (NELRoot rejects host UID 0). The image name must already exist in that user’s NELRoot catalog. Store the agent token in a protected environment file or secret manager; do not commit it.

Optional `NEXPLAY_POLL_INTERVAL_SECS` accepts 2–60 seconds and defaults to 5. The Worker provider registry and durable D1 command queue are implemented in `worker/`. Admins can enqueue `ping`, `list_instances`, `create_instance` and `delete_instance` commands for a specific provider. Commands are leased for 60 seconds, retried at most five times, and completed through the authenticated result endpoint. The agent receives HTTP 204 when its queue is empty.

## Optional legacy Incus fallback

The local server retains a legacy Incus adapter for development and compatibility. It is not used by the NEXPLAY Node Agent, which now uses NELRoot directly. Keep the Incus Unix socket local to the host. Configure a trusted image alias and profile only if you intentionally use the legacy local endpoints.

```sh
export NEXPLAY_API_TOKEN='replace-with-a-long-random-secret'
export NEXPLAY_INCUS_IMAGE='images:debian/13'
export NEXPLAY_INCUS_PROFILE='default'
NEXPLAY_BIND=127.0.0.1:8787 cargo run --release -p nexplay-server
```

Infrastructure endpoints always require `Authorization: Bearer $NEXPLAY_API_TOKEN`. They remain locked if no token is configured.

## API

- `GET /healthz`
- `GET /api/v1/runtime`
- `GET /api/v1/streaming` — local Sunshine/GPU diagnostics; reports `video_transport_supported: false` until a real transport is implemented.
- `GET /api/v1/infrastructure/incus` — Incus availability and configuration status.
- `GET /api/v1/infrastructure/incus/instances` — list only `nexplay-*` instances.
- `POST /api/v1/infrastructure/incus/instances` JSON: `{"name":"test-vm"}` — create `nexplay-test-vm`.
- `DELETE /api/v1/infrastructure/incus/instances/{name}` — force-delete a NEXPLAY-managed instance.
- `GET /api/v1/sessions`
- `POST /api/v1/sessions` JSON:
  - Steam: `{"game":"570","launcher":"steam"}` (numeric Steam App ID)
  - Epic via Heroic: `{"game":"game-slug","launcher":"epic"}` (installed Heroic launch slug)
- `DELETE /api/v1/sessions/{id}` stops the tracked launcher process.

## Provider discovery (Cloudflare Worker + D1)

The `worker/` directory contains the provider registry, durable command queue and session orchestrator APIs with D1 migrations. It supports administrator-created providers and community self-registration with administrator approval, authenticated agent heartbeats, public provider discovery, provider scheduling, and provisioning/stopping NELRoot instances for sessions. A provider is online when its heartbeat is newer than 45 seconds. Hardware metadata includes architecture, OS, logical CPUs, memory and GPU presence. Provider tokens are stored as SHA-256 hashes and shown only once at registration.

Deploy after creating a Cloudflare D1 database named `nexplay`: update `worker/wrangler.toml` with its database ID, then run `npm install`, `npm run db:migrate:remote` and `npm run deploy` from `worker/`. Set the admin secret with `npx wrangler secret put NEXPLAY_ADMIN_TOKEN`. Register a provider using `POST /api/admin/providers` with `Authorization: Bearer $NEXPLAY_ADMIN_TOKEN` and JSON `{"label":"community-host-01"}`. Save the returned `provider_id` and one-time `token`; set them as `NEXPLAY_AGENT_ID` and `NEXPLAY_AGENT_TOKEN` on that provider. Public discovery is available at `GET /api/providers`. The admin-only session API is `POST /api/control/sessions` (JSON `{"game_id":"570"}` with optional `provider_id`), `GET /api/control/sessions`, and `POST /api/control/sessions/{session_id}/stop`. The scheduler selects the online provider with the fewest active sessions, queues a NELRoot instance create/delete operation, and transitions session status when the provider reports its result. Apply migrations 0001–0003 before deployment.

Cloudflare Workers is the public API/authentication gateway; D1 holds provider metadata and durable command state, and Tigris can store user-owned configuration and platform artifacts. The host agent connects outward and executes only the four allowlisted operations above. Queue commands with `POST /api/control/providers/{provider_id}/commands`, authenticated by the admin bearer token, using `{"command":{"type":"ping"}}` (or `list_instances`, `create_instance` with `name`, or `delete_instance` with `name`). The agent polls `GET /api/agents/v1/commands/next?agent_id=...` and posts its result to `/api/agents/v1/commands/{command_id}/result`. Apply all migrations (0001–0006) with `npm run db:migrate:remote` before deploying. The game-profile catalog is managed through `POST /api/control/game-profiles` and listed at `GET /api/game-profiles`; create sessions with a registered `game_profile_id`. The agent starts a fixed Steam or Heroic launcher inside the NELRoot guest using a validated App ID or slug. A `process_started` status confirms only that the launcher process spawned, not that the game is ready. GPU access, guest network publishing, and Sunshine streaming remain unsupported. The local Rust endpoint `/api/v1/streaming` now checks whether Sunshine is installed/running, whether its loopback web service responds, and whether a GPU device node is visible. A successful host diagnostic is not a playable stream; `video_transport_supported` deliberately remains `false`.

Tigris is object storage, not a game host. NEXPLAY still needs GPU-capable Linux machines, supported drivers, adequate network bandwidth and a secure streaming path. NELRoot is open-source runtime software, not a free cloud provider: community providers supply the physical hardware. The current NELRoot service runtime does not yet publish guest networking or pass through gaming GPUs/devices, so this integration is an experimental execution backend rather than a playable cloud-gaming stack. Session orchestration currently provisions and stops NELRoot instances only: it does not yet launch the selected game, reserve GPU capacity, create user isolation, or establish a Sunshine streaming connection.

## Android and desktop clients

The first Android client is a native Kotlin diagnostics app. It connects to an HTTPS NEXPLAY Worker URL and can check `/healthz` and discover public providers through `/api/providers`. It does not request administrator credentials, launch games, or display a game stream yet.

Build the Android debug APK locally with Gradle 8.10.2 and JDK 17:

```sh
cd android
gradle --no-daemon :app:assembleDebug
```

The APK is written to `android/app/build/outputs/apk/debug/app-debug.apk`. The **Client builds** workflow builds this APK and desktop CLI artifacts for Linux x86_64 and Windows x86_64. The existing tagged **Release** workflow publishes Linux server, agent and CLI archives for x86_64 and ARM64.

The Rust CLI is the current desktop control client. The Android app is a gateway diagnostics client only; neither client provides video decoding or game streaming in this release. The Rust server's `/api/v1/streaming` endpoint is a host-local diagnostic and should not be exposed directly to the public internet.

## Linux desktop graphical client

The native Rust desktop app is available in `desktop/`. It provides a graphical dashboard for gateway diagnostics, provider discovery and streaming launch. Build it with:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libasound2-dev libxrandr-dev libxi-dev libxcursor-dev libxinerama-dev
cargo build --release -p nexplay-desktop
./target/release/nexplay-desktop
```

For video, NEXPLAY delegates Sunshine/GameStream transport and hardware decoding to Moonlight. Install Moonlight separately, pair the client with the Sunshine host in Moonlight, then use the Streaming page with the host address and the exact app name published by Sunshine. The client launches Moonlight's `stream` command; it does not implement its own decoder or relay.

The desktop CI workflow publishes a Linux x86_64 build artifact. A launched Moonlight process is not proof of a playable stream: the host must be reachable, paired, GPU-capable and configured with Sunshine. NEXPLAY's current control plane does not yet create the streaming network path automatically.

## Install gaming host components

```sh
chmod +x scripts/install-gaming-runtime.sh
./scripts/install-gaming-runtime.sh
```

Requires Debian/Ubuntu, a graphical session, supported GPU/driver and Flatpak. Complete Sunshine's first-run setup locally. GitHub Actions runners are build machines, not game-streaming hosts.

## Compatibility and safety

Game anti-cheat support depends on each publisher and may not work in virtualized/cloud environments. NEXPLAY does not bypass anti-cheat. Never put Steam/Epic passwords in configuration or logs. Protect Sunshine's web UI and use TLS for remote connections. This prototype is not yet a per-user sandbox.

## Rust packages

The workspace contains two independently publishable crates:

| Crate | Executable | Purpose |
|---|---|---|
| `nexplay-agent` | `nexplay-agent` | Outbound Linux provider agent with native NELRoot integration. |
| `nexplay-cli` | `nexplay` | CLI for configuration, diagnostics, instances and game sessions. |

Install from a cloned repository:

```sh
cargo install --path agent
cargo install --path cli
```

After publication:

```sh
cargo install nexplay-agent
cargo install nexplay-cli
```

The CLI supports `login`, `logout`, `config`, `doctor`, `runtime`, `streaming`, `instance list/create/delete` and `session list/launch/stop`. Provider discovery is available through the Worker API; authenticated remote provider command queueing is available through the Worker API.

To publish, add a crates.io API token as the GitHub repository secret `CARGO_REGISTRY_TOKEN`, then manually run **Publish crates.io** and enable its confirmation input. Check crate-name availability and version status first. The workflow validates formatting, compilation, tests and package contents before publishing.

## Releases

Push a tag such as `v0.1.0` to build Linux server, agent and CLI archives for x86_64 and aarch64. CI checks formatting, compilation, Clippy, tests and package contents.

## License

BSD-3-Clause


## NEXPLAY Community Nodes 1.0

Community operators can request a provider registration through `POST /api/community/providers/register` with a display label, coarse region, and `terms_accepted: true`. The response returns a one-time node token. A new provider remains pending until an administrator approves it through `GET /api/admin/providers/pending` and `POST /api/admin/providers/{provider_id}/approve`. Pending and revoked nodes cannot authenticate, appear in public discovery, or receive scheduled sessions. Administrators can revoke a provider through `POST /api/admin/providers/{provider_id}/revoke`. See [worker/README.md](worker/README.md#community-provider-onboarding) for the full enrollment and moderation flow.

The community registry is a coordination service, not a free GPU host. Providers operate and administer their own machines; the NEXPLAY maintainer's personal computer is not required to stay online. The node agent initiates outbound HTTPS connections, so provider nodes do not need a public inbound management port. GPU presence is only a hardware signal, not proof of game-ready drivers, isolation, guest networking, or working video streaming. Do not enable public game workloads until those capabilities have been qualified.

Provider operators can pause new session assignments without shutting down their machine through `POST /api/agents/v1/provider/availability` using their own node token. Set `accepting_sessions:false` to drain (existing sessions are not terminated), and `true` to resume. The scheduler excludes draining nodes.
