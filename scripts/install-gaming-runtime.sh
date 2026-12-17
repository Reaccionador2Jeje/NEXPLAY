#!/usr/bin/env bash
set -euo pipefail
if [[ ${EUID} -eq 0 ]]; then echo "Run as your regular user; sudo is used only for apt." >&2; exit 1; fi
if ! command -v apt-get >/dev/null 2>&1; then echo "Debian/Ubuntu (apt) is currently supported." >&2; exit 1; fi
sudo apt-get update && sudo apt-get install -y flatpak pciutils mesa-utils curl ca-certificates
if ! flatpak remote-list --columns=name | grep -qx flathub; then sudo flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo; fi
flatpak install --user -y flathub com.valvesoftware.Steam com.heroicgameslauncher.hgl dev.lizardbyte.sunshine
mkdir -p "$HOME/.config/systemd/user"
cat > "$HOME/.config/systemd/user/nexplay-sunshine.service" <<'UNIT'
[Unit]
Description=NEXPLAY Sunshine game streaming host
After=graphical-session.target
[Service]
Type=simple
ExecStart=/usr/bin/flatpak run dev.lizardbyte.sunshine
Restart=on-failure
RestartSec=5
[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload && systemctl --user enable --now nexplay-sunshine.service
echo "Installed Steam, Heroic and Sunshine. Finish Sunshine's first-run setup locally; a supported GPU, driver and graphical session are required."
echo "This does not bypass anti-cheat or publisher restrictions."
