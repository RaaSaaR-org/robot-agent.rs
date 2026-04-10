# CLAUDE.md

This is `robot-agent.rs` — the Rust rewrite of the NeoDEM robot-agent.

## Before you do anything

1. Read `README.md` for the workspace layout and dev commands.
2. Run `mc task next` to pick the next task. The implementation roadmap lives
   in `.mc/tasks/todo/` — every task is self-contained and references the TS
   source it ports from.
3. **Do not add features that are not in the task list.** A lot of TS code is
   intentionally not being ported (LLM/Genkit/A2A executor/federated/WebSocket
   telemetry/teleop). See `TASK-034`–`TASK-042` for the dead-code rationale.

## TS source references

- Daemon: `../robot-management-system/robot-agent/src/`
- CLI: `../robot-management-system/robot-agent/cli/src/`
- Server call sites (defines required endpoints): `../robot-management-system/server/src/`
- Pi deployment (defines runtime env): `../emai-rms/pi/`

## Conventions

- Cargo workspace, three crates: `api` (lib), `agent` (bin), `roboctl` (bin).
- All HTTP types live in `crates/api/src/types.rs`. Both binaries import from
  there. Never duplicate a DTO in the daemon or the CLI.
- Daemon listens on `:41243` by default (`PORT` env var to override).
- The daemon is a thin proxy/orchestrator on top of `so101_sidecar.py` (HTTP
  on `:8765`). It does not talk to hardware directly.

## Workflow

1. `mc task next` → pick a task
2. `mc show TASK-NNN` → read the full body
3. Implement
4. `cargo check && cargo test`
5. `mc task move TASK-NNN done`
