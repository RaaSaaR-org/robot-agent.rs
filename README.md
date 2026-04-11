# robot-agent.rs

Rust rewrite of the NeoDEM robot-agent (currently Node.js/TypeScript at
`../robot-management-system/robot-agent/`). Targets Raspberry Pi running an
SO-101 robot arm via the Python `so101_sidecar.py` HTTP bridge.

> **Status**: scaffold only. Not yet feature-parity. The implementation roadmap
> lives as MissionControl tasks under `.mc/tasks/todo/`. Run `mc task next` to
> pick the next task.

## Why a rewrite

See `../robot-management-system/.mc/tasks/todo/TASK-152-rust-rewrite-roadmap.md`
for the strategic context. TL;DR: lower memory + more predictable latency on
the Pi, single-binary deployment instead of `node_modules/`, and a tiny
production surface (the TS code is mostly dead — see `.mc/tasks/todo/TASK-034`
through `TASK-042` for what we are explicitly **not** porting and why).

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
cargo run -p robot_agent          # start daemon on :41243
cargo run -p roboctl -- --help    # CLI help
cargo run -p roboctl -- status    # CLI stub command

# Smoke test the daemon
curl http://localhost:41243/health     # → ok

# Roadmap (tasks live in .mc/)
mc task board                     # kanban view
mc task next                      # next actionable task
mc show TASK-001                  # task details
mc task move TASK-001 done        # mark complete
```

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
