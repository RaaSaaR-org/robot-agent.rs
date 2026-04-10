---
id: TASK-029
aliases:
- TASK-029
title: 'deploy: cross-compile both bins to aarch64-unknown-linux-gnu'
slug: cross-compile-aarch64
status: backlog
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- deploy
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# deploy: cross-compile to ARM64

## Description

Build both binaries (`robot-agent`, `roboctl`) for `aarch64-unknown-linux-gnu` from a macOS dev machine. Both must produce single static-ish binaries that can be scp'd to a Pi 5 and run without installing dependencies.

## Details

### Approach

Two viable options — pick one based on what works first:

1. **`cross`** (`cargo install cross`): Docker-based cross-compile. Reliable for `aarch64-unknown-linux-gnu`. Slower first build, no toolchain setup.
   ```bash
   cross build --release --target aarch64-unknown-linux-gnu
   ```
2. **`cargo-zigbuild` + zig**: lighter, no docker. Uses zig's bundled C cross-compiler.
   ```bash
   cargo install cargo-zigbuild
   brew install zig
   rustup target add aarch64-unknown-linux-gnu
   cargo zigbuild --release --target aarch64-unknown-linux-gnu
   ```

`reqwest` is configured for `rustls-tls` (no native OpenSSL) in the workspace `Cargo.toml`, so the linker dance is minimal. If something pulls in OpenSSL transitively, switch the offending dep to a `rustls` feature.

### Output

After build:
```
target/aarch64-unknown-linux-gnu/release/robot-agent
target/aarch64-unknown-linux-gnu/release/roboctl
```

Both should be < 20 MB stripped. `strip` them post-build.

### Files to create/modify

- `scripts/build-pi.sh` — one-liner that runs the chosen tool and strips
- `README.md` — add a "Build for Pi" section
- (Optional) `Cross.toml` if using `cross` and any per-target tweaks are needed

## Test Strategy

- After build: `file target/aarch64-unknown-linux-gnu/release/robot-agent` reports `ELF 64-bit LSB ... ARM aarch64`.
- `scp` to a Pi, run, `curl localhost:41243/health → ok`. Same for `roboctl --help`.
