#!/usr/bin/env bash
# Cross-compile robot-agent + roboctl for aarch64 (Raspberry Pi 5).
#
# Uses the `cross` toolchain (Docker-based) and the cross main image's
# aarch64-linux-gnu-strip to shrink the resulting ELFs. Requires Docker
# running and `cross` installed (`cargo install cross --git
# https://github.com/cross-rs/cross --locked` — the crates.io 0.2.5
# release is too old to handle Apple Silicon hosts).

set -euo pipefail

TARGET=aarch64-unknown-linux-gnu
CROSS_IMAGE="ghcr.io/cross-rs/${TARGET}:main"

cd "$(dirname "$0")/.."

echo "==> cross build robot_agent"
cross build --release --target "$TARGET" -p robot_agent

echo "==> cross build roboctl"
cross build --release --target "$TARGET" -p roboctl

echo "==> stripping ELFs via $CROSS_IMAGE"
docker run --rm --platform linux/amd64 \
    -v "$PWD/target":/target \
    "$CROSS_IMAGE" \
    sh -c "aarch64-linux-gnu-strip \
        /target/${TARGET}/release/robot-agent \
        /target/${TARGET}/release/roboctl"

echo
echo "Built:"
ls -lh "target/${TARGET}/release/robot-agent" "target/${TARGET}/release/roboctl"
echo
echo "scp to a Pi 5:"
echo "  scp target/${TARGET}/release/{robot-agent,roboctl} pi@<host>:~/"
