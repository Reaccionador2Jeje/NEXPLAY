# NEXPLAY

AtDev's Linux-based cloud gaming platform: run games on GPU-equipped Linux hosts and stream them to Android and desktop clients.

## MVP implemented

- Rust HTTP control plane with health, runtime diagnostics, streaming diagnostics and session-request endpoints.
- In-memory session registry (development only; resets on restart).
- Debian/Ubuntu host installer for Steam, Heroic and Sunshine via Flatpak.
- User-level Sunshine systemd service.
- GitHub Actions CI and tagged Linux server releases for x86_64 and aarch64.

This is an early host/control-plane MVP, **not yet a public multi-user cloud gaming service**. It does not provision GPU machines, launch games for sessions, provide billing, or include finished Android/desktop applications.

## Run the control plane

```sh
cargo run --release -p nexplay-server
```

Default bind: `127.0.0.1:8787`. For remote use, set a strong token and deliberately bind to a network interface:

```sh
NEXPLAY_API_TOKEN='use-a-long-random-secret' NEXPLAY_BIND=0.0.0.0:8787 cargo run --release -p nexplay-server
```

Do not expose an unauthenticated instance to the internet. Session routes require `Authorization: Bearer <token>` when `NEXPLAY_API_TOKEN` is configured.

## API

- `GET /healthz`
- `GET /api/v1/runtime`
- `GET /api/v1/streaming`
- `GET /api/v1/sessions`
- `POST /api/v1/sessions` JSON: `{"game":"Example game","launcher":"steam"}` (`steam`, `epic`, `other`)
- `DELETE /api/v1/sessions/{id}`

The session API records requests; it does not yet launch games or create isolated desktops.

## Install gaming host components

```sh
chmod +x scripts/install-gaming-runtime.sh
./scripts/install-gaming-runtime.sh
```

Requires Debian/Ubuntu, a graphical session, supported GPU/driver and Flatpak. Complete Sunshine's first-run setup locally. GitHub Actions runners are build machines, not game-streaming hosts.

## Compatibility and safety

Game anti-cheat support depends on each publisher and may not work in virtualized/cloud environments. NEXPLAY does not bypass anti-cheat. Never put Steam/Epic passwords in configuration or logs. Protect Sunshine's web UI and use TLS for remote connections.

## Releases

Push a tag such as `v0.1.0` to build Linux server archives and publish a GitHub Release. CI checks formatting, compilation, Clippy and tests.

## License

MIT
