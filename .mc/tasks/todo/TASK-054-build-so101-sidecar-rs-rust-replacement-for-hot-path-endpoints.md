---
id: TASK-054
aliases:
- TASK-054
title: Build so101-sidecar-rs (Rust replacement for hot-path endpoints)
slug: build-so101-sidecar-rs-rust-replacement-for-hot-path-endpoints
status: backlog
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- deploy
- hardware
sprint: ''
depends_on:
- "[[TASK-053]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# Build so101-sidecar-rs (Rust replacement for hot-path endpoints)

## Status

**BACKLOG** — gated on TASK-053. Do not start until Phase 2
measurements on the Pi confirm the rustypot swap is worth doing
(RSS > 300 MB *or* `/state/fast` p95 > 10 ms). See the decision
gate in TASK-053.

## Why this exists

TASK-043 Phase 1 desk research established that:

- `rustypot v1.4.2` ships first-class Feetech STS3215 support via
  `Sts3215Controller` (`with_protocol_v1()`, baud 1 Mbps,
  `sync_read_present_position`, `sync_write_goal_position`,
  `sync_write_torque_enable`). Zero `tokio`/`pyo3` deps.
- The hot-path contract a Rust sidecar must satisfy is **five
  endpoints byte-for-byte** matching what `crates/agent/src/clients/
  sidecar.rs` already calls. The agent crate (243 green tests) does
  not change.
- The cleanest swap is a **separate Rust binary** (not in-process
  yet) on `:8765`, with the existing Python sidecar moved to `:8766`
  to keep serving `/record/*` and calibration tooling.

The full reasoning, contract tables, and rustypot capability check
live in TASK-043's `## Results — Phase 1` section.

## Scope

Build a new workspace crate `crates/so101-sidecar/` that produces
a binary `so101-sidecar-rs` and serves these five endpoints on
`:8765` (port configurable via env var):

| Endpoint | Wire shape | Side effect |
|---|---|---|
| `GET /state` | `{joints:[{name,position,velocity,effort,simulated}], timestamp, simulated, vla_active, recording_active}` | Calls `disable_torque()` after read |
| `GET /state/fast` | Same as `/state` | No torque toggle (closed-loop hot path) |
| `POST /action` | Body `{joint_name: degrees, ...}` → `{ok: bool}` | Calls `enable_torque()` first |
| `GET /cameras` | `{cameras:[names], width, height}` | — (see Cameras below) |
| `GET /cameras/:name/snapshot` | `{image_b64, width, height, camera}` (base64 JPEG q=60) | — (see Cameras below) |

### Backing implementation

- Wrap a `Mutex<rustypot::servo::feetech::sts3215::Sts3215Controller>`
  initialized with `with_protocol_v1()` and a
  `serialport::new(port, 1_000_000)` open call.
- The serial reads are blocking — call them via
  `tokio::task::spawn_blocking` from the axum handlers, or run a
  dedicated worker thread that owns the controller and accepts
  request structs over a `tokio::sync::mpsc`.
- Six joints, in this order: shoulder_pan, shoulder_lift, elbow_flex,
  wrist_flex, wrist_roll, gripper. Joint IDs 1..6.
- Calibration loader: read
  `~/.cache/huggingface/hub/lerobot/robots/so_follower/<id>.json`
  via `serde_json` into:
  ```rust
  struct JointCal {
      id: u8,
      drive_mode: u8,
      homing_offset: i32,
      range_min: i32,
      range_max: i32,
  }
  type Calibration = HashMap<String, JointCal>;
  ```
- Port lerobot's `_apply_calibration` arithmetic from
  `lerobot/common/robot_devices/motors/feetech.py` into Rust
  (~30–40 LOC). This translates rustypot's raw radian readings
  into the calibrated joint-degree space the rest of the stack
  expects, and inverts it for `send_action`.

### Cameras

Try `nokhwa` (the Rust UVC crate) first. If it doesn't cooperate
on aarch64:

- Gate `/cameras` and `/cameras/:name/snapshot` behind a
  `cameras` Cargo feature (default off).
- Add a `CAMERAS_SIDECAR_URL` env var to the agent's
  `clients::sidecar` so it can fetch camera snapshots from a
  *different* sidecar than the joint state. Default to the same
  URL when unset.
- Leave the Python sidecar serving `/cameras*` on `:8766` while
  the Rust sidecar handles joint state on `:8765`.

The joint-state poll dominates call frequency; cameras are only
hit during VLA prediction loops at ~5 Hz, so a split is acceptable.

### Deployment

- Add a third systemd unit `deploy/so101-sidecar-rs.service`
  alongside the existing two from TASK-030.
- Update `deploy/install-pi.sh` to install all three.
- Move the Python sidecar to `:8766` in its env file. The TS
  daemon (still on `:41243`) and the Rust daemon (on `:41244`
  during the soak) both point at `:8765` for joint state, and
  optionally `:8766` for cameras.
- Both sidecars run side-by-side during the TASK-033 A/B soak —
  the existing runbook in `deploy/shadow-pi.md` already covers
  the dual-port pattern.

### Tests

- Unit tests for the calibration arithmetic (round-trip raw →
  calibrated → raw within 1 step for known offsets).
- Integration test that boots the Rust sidecar without a real
  serial port via a mock `Sts3215Controller` trait abstraction
  (or feature-gate the binary with a `mock-bus` Cargo feature).
- Wire-format compatibility test: spin up `so101-sidecar-rs`
  with the mock bus, hit each endpoint with `reqwest`, assert
  the JSON shape matches what `crates/agent/src/clients/sidecar.rs`
  deserializes today (reuse the existing wiremock fixtures from
  the integration test suite).

## Out of scope

- `/record/*`, `/vla/*`, WebSocket teleop, `/safety/*`, `/health` —
  the Rust sidecar serves only the five hot-path endpoints. The
  Python sidecar continues to serve everything else.
- Reimplementing lerobot's interactive calibration tool. Field
  recalibration stays on the Python venv with `lerobot-calibrate`.
- In-process integration into `crates/agent/`. That's a follow-up
  refactor for later — once this binary is proven, the next step
  is to fold the rustypot calls directly into the agent's
  `clients::sidecar` module and drop the binary entirely.

## Estimated effort

- 1–2 days for the joint hot path (`/state`, `/state/fast`,
  `/action` + calibration loader + tests)
- +1 day for cameras if `nokhwa` works on aarch64; otherwise zero
  (defer behind feature flag)
- +0.5 day for systemd unit + Pi install script update + a smoke
  run on the Pi

## Acceptance criteria

- [ ] `crates/so101-sidecar/` builds with `cargo build --release`
- [ ] Cross-compiles via `scripts/build-pi.sh` to a stripped
      aarch64 ELF under 5 MB
- [ ] Wire-format integration test against the agent crate's
      existing sidecar fixtures passes
- [ ] Calibration arithmetic unit tests pass
- [ ] Deployed alongside the Python sidecar on the Pi via the
      updated `deploy/install-pi.sh`
- [ ] TASK-033 A/B soak repeated with both sidecars side-by-side,
      `/state/fast` p95 measurably lower than the Python baseline
      from TASK-053

## Notes
%% mc-links: [[TASK-053]] %%
