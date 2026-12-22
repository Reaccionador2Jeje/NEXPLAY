# NEXPLAY Desktop

Native Rust/egui desktop dashboard for Linux.

## Build

Install the Linux window-system development libraries, then build:

```sh
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libasound2-dev libxrandr-dev libxi-dev libxcursor-dev libxinerama-dev
cargo build --release -p nexplay-desktop
./target/release/nexplay-desktop
```

## Features

- Native dark dashboard with gateway diagnostics and provider discovery.
- Configurable HTTPS gateway URL (HTTP is accepted only for localhost).
- Streaming launcher for Moonlight Qt or its Flatpak package.
- Uses Moonlight's Sunshine/GameStream implementation for video transport and hardware decoding.

For streaming, install Moonlight separately, pair the client with a Sunshine host in Moonlight when prompted, and enter the host address plus the exact application name published by Sunshine. NEXPLAY does not embed or reimplement Moonlight's video decoder.

## Current limitations

The desktop app is a graphical client, not a cloud host. A successful process launch does not guarantee a playable stream. The selected provider must have a reachable Sunshine host, a compatible GPU/driver, an available game, and working network connectivity. The current NEXPLAY control plane does not yet automatically provision Sunshine pairing or relay video traffic.
