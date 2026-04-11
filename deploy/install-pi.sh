#!/usr/bin/env bash
# install-pi.sh — Install robot-agent + systemd units on a Raspberry Pi.
#
# Run this on the Pi after `scp`ing the binary and the deploy/ directory:
#
#   scp target/aarch64-unknown-linux-gnu/release/robot-agent pi@<host>:~/robot-agent
#   scp -r deploy pi@<host>:~/deploy
#   ssh pi@<host>
#   sudo bash ~/deploy/install-pi.sh ~/robot-agent
#
# Idempotent — re-running picks up new binaries and unit files.

set -euo pipefail

if [ "$#" -lt 1 ]; then
    echo "usage: sudo bash install-pi.sh <path-to-robot-agent-binary>" >&2
    exit 1
fi

BIN_SRC="$1"
USER_NAME="${INSTALL_USER:-robot}"
HOME_DIR="/home/${USER_NAME}"
APP_DIR="${HOME_DIR}/robot-agent.rs"
DEPLOY_DIR="$(cd "$(dirname "$0")" && pwd)"

if [ ! -f "$BIN_SRC" ]; then
    echo "binary not found: $BIN_SRC" >&2
    exit 1
fi

echo "==> installing binary to ${APP_DIR}/bin/robot-agent"
install -d -o "$USER_NAME" -g "$USER_NAME" "${APP_DIR}/bin"
install -o "$USER_NAME" -g "$USER_NAME" -m 0755 "$BIN_SRC" "${APP_DIR}/bin/robot-agent"

if [ ! -f "${APP_DIR}/.env" ]; then
    echo "==> seeding ${APP_DIR}/.env from .env.example (EDIT BEFORE STARTING)"
    install -o "$USER_NAME" -g "$USER_NAME" -m 0600 "${DEPLOY_DIR}/.env.example" "${APP_DIR}/.env"
fi

echo "==> installing systemd units"
install -m 0644 "${DEPLOY_DIR}/neodem-so101.service" /etc/systemd/system/neodem-so101.service
install -m 0644 "${DEPLOY_DIR}/neodem-so101-sidecar.service" /etc/systemd/system/neodem-so101-sidecar.service

systemctl daemon-reload
systemctl enable neodem-so101-sidecar.service
systemctl enable neodem-so101.service

echo
echo "Installed. To start:"
echo "  sudo systemctl start neodem-so101-sidecar"
echo "  sudo systemctl start neodem-so101"
echo
echo "Check status:"
echo "  systemctl status neodem-so101"
echo "  journalctl -u neodem-so101 -f"
