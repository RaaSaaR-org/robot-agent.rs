# robot-agent.rs

Rust rewrite of the NeoDEM robot-agent (currently Node.js/TypeScript at
`../robot-management-system/robot-agent/`). Targets Raspberry Pi running an
SO-101 robot arm via the Python `so101_sidecar.py` HTTP bridge.

> **Status**: feature-complete against the TS daemon's live surface
> area. 15 REST endpoints, 243 tests green, both binaries cross-compile
> to ARM and ship as ~5 MB stripped ELFs. The only remaining `todo/`
> items are the Pi A/B soak run (TASK-033) and an optional rustypot
> research spike (TASK-043). Run `mc task next` for the current state.

## Why a rewrite

See `../robot-management-system/.mc/tasks/todo/TASK-152-rust-rewrite-roadmap.md`
for the strategic context. TL;DR: lower memory + more predictable latency on
the Pi, single-binary deployment instead of `node_modules/`, and a tiny
production surface (the TS code is mostly dead — see
`.mc/tasks/deferred/TASK-034` through `TASK-042` and `TASK-044` for what we
are explicitly **not** porting and why).

## Workspace layout

```
robot-agent.rs/
├── crates/
│   ├── api/        # robot_agent_api  — DTOs + reqwest client (shared)
│   ├── agent/      # robot-agent      — the daemon (axum on :41243)
│   └── roboctl/    # roboctl          — CLI client
└── .mc/            # embedded MissionControl — implementation roadmap
```

The `robot_agent_api` crate is the single source of truth for HTTP types. The
daemon and the CLI both depend on it; this is how we prevent JSON-shape drift.

## Dev commands

```bash
# Build / check
cargo check                       # whole workspace
cargo test --workspace            # 243 tests across 6 binaries/libs
cargo clippy --workspace --all-targets   # lint (zero warnings)
cargo run -p robot_agent          # start daemon on :41243
cargo run -p roboctl -- --help    # CLI help
cargo run -p roboctl -- status    # one-shot CLI
cargo run -p roboctl              # interactive REPL

# Smoke test the daemon
curl http://localhost:41243/health     # → ok

# Roadmap (tasks live in .mc/)
mc task board                     # kanban view
mc task next                      # next actionable task
mc show TASK-033                  # task details
```

## Deploy to Pi

After the build below, the systemd units + install script in `deploy/`
land both binaries on a Pi 5 with one command:

```bash
scp deploy/install-pi.sh deploy/*.service deploy/.env.example pi@robot:~/deploy/
scp target/aarch64-unknown-linux-gnu/release/robot-agent pi@robot:~/
ssh pi@robot 'sudo bash ~/deploy/install-pi.sh ~/robot-agent'
```

The shadow A/B runbook for cutting over from the TS daemon lives in
`deploy/shadow-pi.md`.

## Build for Pi (aarch64 cross-compile)

Cross-compile both binaries from macOS to a Raspberry Pi 5 using
[`cross`](https://github.com/cross-rs/cross) (Docker-based, no host
toolchain). Install once:

```bash
# 0.2.5 from crates.io is too old for Apple Silicon hosts — use main
cargo install cross --git https://github.com/cross-rs/cross --locked
```

Then:

```bash
./scripts/build-pi.sh
```

Builds + strips both binaries to ~5–6 MB:

```
target/aarch64-unknown-linux-gnu/release/robot-agent
target/aarch64-unknown-linux-gnu/release/roboctl
```

`scp` them to a Pi 5:

```bash
scp target/aarch64-unknown-linux-gnu/release/{robot-agent,roboctl} pi@<host>:~/
```

## Reference (TS sources we are porting from)

- Daemon: `../robot-management-system/robot-agent/src/`
- CLI: `../robot-management-system/robot-agent/cli/src/`
- Pi deployment: `../emai-rms/pi/`
- Python sidecar (NOT ported, called over HTTP): `../robot-management-system/robot-agent/hardware/so101_sidecar.py`
