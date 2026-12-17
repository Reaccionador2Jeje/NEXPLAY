# NEXPLAY

AtDev's Linux-based cloud gaming platform: run games on GPU-equipped Linux hosts and stream them to Android and desktop clients.

## MVP implemented

- Rust HTTP control plane with health, runtime diagnostics, streaming diagnostics and session endpoints.
- Steam game launch through a numeric Steam App ID.
- Epic library launch through Heroic using a validated game slug.
- Session process tracking; deleting a session stops its launcher process.
- Incus infrastructure adapter: inspect Incus, list NEXPLAY-managed VMs, create and delete managed VMs.
- Debian/Ubuntu host installer for Steam, Heroic and Sunshine via Flatpak.
- User-level Sunshine systemd service.
- GitHub Actions CI and tagged Linux server releases for x86_64 and aarch64.

This is an early single-host MVP, **not yet a public multi-user cloud gaming service**. It does not provide GPU scheduling, multi-host orchestration, user isolation, billing, or finished Android/desktop applications. Session metadata is in memory and resets when the server restarts.

## Incus host setup

Install and initialize Incus on a Linux host using the official Incus documentation. Keep the Incus Unix socket local to the host: **never expose it directly to the public internet**. Run NEXPLAY on the same host with an account that has only the Incus permissions it needs.

Configure a trusted image alias and profile on that host:

```sh
export NEXPLAY_API_TOKEN='replace-with-a-long-random-secret'
export NEXPLAY_INCUS_IMAGE='images:debian/13'
export NEXPLAY_INCUS_PROFILE='default'
```

The adapter only launches virtual machines from the configured image and profile. The API accepts a short instance suffix; it prepends `nexplay-` and only manages instances with that prefix. It never accepts arbitrary shell commands, image names, profiles or Incus arguments from API clients.

Start the control plane:

```sh
NEXPLAY_BIND=127.0.0.1:8787 cargo run --release -p nexplay-server
```

Infrastructure endpoints always require `Authorization: Bearer $NEXPLAY_API_TOKEN`. They remain locked if no token is configured.

## API

- `GET /healthz`
- `GET /api/v1/runtime`
- `GET /api/v1/streaming`
- `GET /api/v1/infrastructure/incus` — Incus availability and configuration status.
- `GET /api/v1/infrastructure/incus/instances` — list only `nexplay-*` instances.
- `POST /api/v1/infrastructure/incus/instances` JSON: `{"name":"test-vm"}` — create `nexplay-test-vm`.
- `DELETE /api/v1/infrastructure/incus/instances/{name}` — force-delete a NEXPLAY-managed instance.
- `GET /api/v1/sessions`
- `POST /api/v1/sessions` JSON:
  - Steam: `{"game":"570","launcher":"steam"}` (game is the numeric Steam App ID)
  - Epic via Heroic: `{"game":"game-slug","launcher":"epic"}` (use the installed Heroic game's launch slug)
- `DELETE /api/v1/sessions/{id}` stops the tracked launcher process.

Example:

```sh
curl -H "Authorization: Bearer $NEXPLAY_API_TOKEN" \
  http://127.0.0.1:8787/api/v1/infrastructure/incus
```

The server starts Steam with `steam -applaunch APP_ID` or its Flatpak equivalent. Epic sessions are handed to Heroic through its `heroic://launch/SLUG` URI. The `other` launcher is intentionally disabled until a sandboxed execution model exists. No shell is used to build launch commands.

## Planned cloud control plane

Cloudflare Workers is intended to become the public API/authentication gateway; D1 will hold durable account and orchestration metadata; Tigris will store user-owned configuration and platform artifacts. A small authenticated host agent will connect outward from each Incus host to the gateway and invoke this local adapter. That agent and Workers integration are **not implemented yet**. Do not route public requests directly to the Incus socket.

Tigris is object storage, not a game host. NEXPLAY still needs GPU-capable Linux machines, supported drivers, adequate network bandwidth and a secure streaming path. Incus is open-source infrastructure software, not a free cloud provider: it manages hardware you operate or rent.

## Install gaming host components

```sh
chmod +x scripts/install-gaming-runtime.sh
./scripts/install-gaming-runtime.sh
```

Requires Debian/Ubuntu, a graphical session, supported GPU/driver and Flatpak. Complete Sunshine's first-run setup locally. GitHub Actions runners are build machines, not game-streaming hosts.

## Compatibility and safety

Game anti-cheat support depends on each publisher and may not work in virtualized/cloud environments. NEXPLAY does not bypass anti-cheat. Never put Steam/Epic passwords in configuration or logs. Protect Sunshine's web UI and use TLS for remote connections. Do not expose this early process manager to untrusted users: it is not yet a per-user sandbox.

## Releases

Push a tag such as `v0.1.0` to build Linux server archives and publish a GitHub Release. CI checks formatting, compilation, Clippy and tests.

## License

MIT
