---
id: TASK-043
aliases:
- TASK-043
title: 'research: benchmark dora-rs/rustypot vs lerobot Python sidecar (speed + memory)'
slug: research-dora-rustypot-vs-lerobot
status: backlog
priority: 4
owner: ''
projects: []
customers: []
tags:
- deferred
- research
- benchmark
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# research: dora-rs / rustypot vs lerobot Python sidecar

## Why this exists

`so101_sidecar.py` (`../robot-management-system/robot-agent/hardware/so101_sidecar.py`)
is the only Python in our hot path. It imports
`lerobot.robots.so_follower.SO101Follower` which under the hood opens
`/dev/ttyACM0` and speaks the Dynamixel protocol to the SO-101 servos. The
daemon proxies every motion command and every state poll through this process.

Two costs we suspect but have never measured on the Pi:

1. **Memory** — `lerobot` pulls in `torch`, `numpy`, `opencv`, `huggingface_hub`,
   `safetensors`, and friends. Resident set on a Pi 5 8GB is rumored to be
   300–600 MB just to import. That's a lot of headroom we lose for the VLA model.
2. **Latency** — every `get_state()` is a Python call → `lerobot` wrapper →
   pyserial → Dynamixel sync-read → back. We have no number for the round trip.
   The hardware polling loop (TASK-017) will run this at 10–30 Hz.

dora-rs's node-hub ships [`rustypot`](https://github.com/pollen-robotics/rustypot),
a pure-Rust Dynamixel SDK by Pollen Robotics (the Reachy people). It speaks the
same protocol the SO-101 uses. So the real swap is **`lerobot` (Python) →
`rustypot` (Rust)**, with dora as an *optional* orchestration layer on top.

This task is the experiment that decides whether the swap is worth it.

## Hypothesis

A Rust hardware driver using `rustypot` directly (no dora, no Python) will:

- Use **5–10× less memory** than the Python sidecar (target: < 50 MB RSS vs 300–600 MB)
- Achieve **2–5× lower per-call latency** for `get_state` and `send_action`
  (target: < 2 ms vs 5–15 ms estimated)
- Eliminate the Python interpreter as a deployment dependency on the Pi

dora-rs *on top of* rustypot adds shared-memory pub/sub between nodes. That
matters only if we have ≥ 2 consumers of the joint stream (e.g. logger +
controller + VLA). For a single-consumer daemon it's pure overhead.

## Decision this research must answer

**Should TASK-007 (sidecar HTTP client) be replaced by an in-process Rust
hardware driver?** Three possible outcomes:

1. **Keep the sidecar.** The memory/latency win isn't worth the rewrite, or
   `rustypot` doesn't cleanly support SO-101 calibration files, or the VLA call
   path forces us to keep Python in the loop anyway.
2. **Replace with `rustypot` direct (no dora).** Daemon links `rustypot` as a
   library, owns `/dev/ttyACM0`, deletes `so101_sidecar.py`. Simplest win if
   the numbers justify it.
3. **Replace with dora-rs + rustypot node + Python VLA node.** Justified only
   if we *also* want the Arrow shared-memory transport for VLA frame routing,
   which only matters if we move VLA inference in-process (see TASK-040).

## Plan

### Phase 1 — Desk research (no hardware needed)

- [ ] Read [`rustypot` docs](https://github.com/pollen-robotics/rustypot) and
      check whether SO-101 / STS3215 servos are on the supported model list.
      LeRobot's `so_follower` uses Feetech STS3215 — confirm `rustypot` speaks
      Feetech, not just Dynamixel-brand.
- [ ] Find out how `lerobot` stores calibration. Look at
      `~/.cache/huggingface/lerobot/calibration/robots/so101_follower/<id>.json`
      on the Pi. Document the field set so a Rust loader can read the same file
      (no recalibration needed for the swap).
- [ ] Check dora node-hub for an existing SO-101 / Feetech node we can copy.
      Last checked April 2026: there is none. Re-verify before building.
- [ ] Read [`rustypot` examples](https://github.com/pollen-robotics/rustypot/tree/main/examples)
      for the sync-read pattern (read all 6 joint positions in one bus
      transaction — this is the latency-critical path).

### Phase 2 — Baseline measurement on the Pi (current sidecar)

Run on `robot@192.168.178.45`. Arm connected, calibrated, idle.

- [ ] **Memory.** `systemctl status neodem-so101.service` then
      `cat /proc/$(pgrep -f so101_sidecar)/status | grep Vm` — record VmRSS,
      VmSize, VmData. Sample three times after a fresh start, after 1 min idle,
      after 100 `/state` requests.
- [ ] **Cold-start time.** `systemctl restart neodem-so101.service` then
      time-to-first-successful-`/health`-200. Want both: import time (Python
      starting) and first-hardware-contact time (`_connect_unlocked` returning).
- [ ] **`/state` latency.** From the Pi itself (eliminate network):
      `for i in $(seq 1 1000); do curl -s -o /dev/null -w "%{time_total}\n" \
      http://localhost:8765/state; done | sort -n`. Report p50, p95, p99, max.
      Repeat from another machine on the LAN to capture HTTP+network overhead
      separately.
- [ ] **`/action` latency.** Same pattern, POST a small joint delta. Report p50,
      p95, p99.
- [ ] **CPU under load.** Run a 30 Hz polling loop for 60 s, capture
      `pidstat -p $(pgrep -f so101_sidecar) 1 60`.

### Phase 3 — Rust prototype with `rustypot` direct

Write a minimal standalone binary in `crates/agent-hw-prototype/` (do not merge
into the daemon yet — this is throwaway). Goal: smallest possible thing that
reads all 6 joint positions in a loop.

- [ ] `cargo new --bin agent-hw-prototype`, add `rustypot` dependency
- [ ] Open `/dev/ttyACM0` at the right baud (1 Mbps for Feetech STS3215, verify
      against `lerobot` source)
- [ ] Load the existing calibration JSON (offsets per joint)
- [ ] Sync-read 6 joint positions in a loop, print elapsed
- [ ] Cross-compile aarch64 (use the same toolchain TASK-029 will set up — can
      borrow from `cross` or `cargo-zigbuild`), scp to Pi
- [ ] **Stop the Python sidecar first** (`sudo systemctl stop neodem-so101`) so
      the prototype owns the serial port

Record the same metrics as Phase 2:

- [ ] Memory (`/proc/<pid>/status` VmRSS — expect single-digit MB)
- [ ] Cold-start time (binary launch → first successful read)
- [ ] Per-call latency for sync-read all 6 joints (p50/p95/p99/max over 1000 samples)
- [ ] Per-call latency for a position write to one joint
- [ ] CPU under a 30 Hz loop

### Phase 4 — (Optional) dora-rs prototype

Only worth doing if Phase 3 shows a meaningful win **and** we also want to
evaluate dora's pub/sub layer for the VLA path.

- [ ] Wrap the Phase 3 prototype as a dora node (`DoraNode::init_from_env()`,
      emit joint state on a stream, accept action commands on an input)
- [ ] Write a minimal `dataflow.yml` with one Rust producer node and a no-op
      Python consumer
- [ ] Measure end-to-end latency: rustypot read → Arrow shared-mem → Python
      consumer ack
- [ ] Measure dora's overhead: total memory of `dora-coordinator` +
      `dora-daemon` + node vs. the bare prototype
- [ ] Decide: does the shared-memory transport buy us anything we can't get
      from a tokio broadcast channel inside one daemon process?

### Phase 5 — Decision memo

Write a one-page memo to this file (append "## Results" section). Required
content:

- [ ] Table: lerobot sidecar vs rustypot direct vs (optionally) dora+rustypot
      across memory, cold-start, p50/p95/p99 read latency, write latency, CPU
- [ ] Honest list of what `rustypot` does NOT do that `lerobot` does (calibration
      tooling, error recovery, teleop helpers, recording integration). Each item
      is work we'd have to write ourselves.
- [ ] Recommendation: keep / swap to rustypot / swap to dora+rustypot
- [ ] If "swap": new tasks to file (driver, calibration loader, port of recording
      flow, port of teleop WS, deletion of Python sidecar from the Pi image)

## Cost forecast

- Phase 1: 2–4 hours desk research
- Phase 2: 1 hour on the Pi
- Phase 3: 1–2 days (most of it is calibration parsing and figuring out the
  Feetech sync-read register layout)
- Phase 4: 1 day if we do it
- Phase 5: 2 hours

Total: ~3–4 days of focused work. Do not start until TASK-001..018 are done —
we need the daemon working as-is first so we have a real baseline to compare
against, and so a "swap" decision has somewhere to land.

## Reactivation criteria

Pull this out of deferred when **any** of:

- The Pi is memory-pressured by the VLA model (sidecar's 300–600 MB matters)
- Hardware polling latency shows up as a measurable problem in real use
- We decide to run the VLA model in-process on the Pi (see TASK-040) — at that
  point we'd be redesigning the hot path anyway and the sidecar swap can ride
  along
- A SO-101 / Feetech node lands in dora-rs node-hub upstream (would cut Phase 3
  effort to near zero)

## Related

- TASK-007 — current sidecar HTTP client (what would be replaced)
- TASK-017 — hardware state polling loop (the hot path this affects)
- TASK-040 — deferred gRPC VLA client (the other half of the in-process story)
- TASK-029 — aarch64 cross-compile (Phase 3 needs this toolchain)

---

## Results — Phase 1 (desk research)

*Performed 2026-04-11 from the dev mac with the dora-rs repo cloned at
`../robot-management-system/temp/dora` (no Pi access). All numbers in
this section are paper specs and source-code reads — no measurements.
Phase 2/3 are still required to validate the hypotheses below.*

### 1. rustypot capability check

`rustypot v1.4.2` ([repo](https://github.com/pollen-robotics/rustypot),
default branch `develop`, last updated 2026-02-12, Apache-2.0,
maintained by Pollen Robotics) ships first-class Feetech STS3215
support. The crate has zero `tokio` / `pyo3` runtime deps — it pulls
in only `serialport 4.2`, `log`, `paste`, `num_enum 0.7`, `clap 4`,
and `signal-hook`. The serial I/O is blocking; from inside the
agent's tokio runtime it would be called via `spawn_blocking` (or
from a dedicated thread holding the `Mutex<Sts3215Controller>`).

The `Sts3215Controller` is generated by the `generate_servo!` macro
in `src/servo/feetech/sts3215.rs`, which exposes `read_*`,
`write_*`, `sync_read_*`, and `sync_write_*` methods for every
register declared in the macro invocation. The relevant registers
for SO-101 hot-path operations:

| sidecar.py op | rustypot symbol | Notes |
|---|---|---|
| `bus.read("Present_Position", ...)` (sync read all 6 joints) | `Sts3215Controller::sync_read_present_position(&ids)` | Returns `Vec<f64>` in radians (`AnglePosition` conversion built in). The example `examples/feetech_controller.rs` runs this in a tight loop at 1 Mbps. |
| `bus.write("Goal_Position", ...)` | `sync_write_goal_position(&ids, &positions_rad)` | Auto-generated; takes radians. |
| `bus.enable_torque()` / `disable_torque()` | `sync_write_torque_enable(&ids, &[true; 6])` (or `[false; 6]`) | The `torque_enable` register is declared `bool` so the macro generates a typed setter. |
| `bus.read("Present_Velocity", ...)` | `sync_read_present_speed(&ids)` | Optional — sidecar reports 0.0 today. |
| `bus.read("Present_Load", ...)` | `sync_read_present_load(&ids)` | Optional — sidecar reports 0.0 today. |
| Connect | `Sts3215Controller::new().with_protocol_v1().with_serial_port(serial_port)` | Protocol v1 is the Feetech variant; baud is **1 Mbps** per the example. |

**The one MISSING piece** is calibration application. rustypot's
`AnglePosition` conversion gives you raw radians from the servo's
4096-step encoder centered on its mechanical zero. lerobot's
`feetech.py::_apply_calibration` then applies `drive_mode`,
`homing_offset`, and `range_min`/`range_max` clamping to translate
that into the calibrated joint-degree space the rest of the stack
expects. That's roughly 30–40 lines of arithmetic per the lerobot
source — straightforward to port, but it's not free.

The calibration JSON the existing arm uses lives at
`~/.cache/huggingface/hub/lerobot/robots/so_follower/<id>.json` on
the Pi. Per-joint shape (6 joints: shoulder_pan, shoulder_lift,
elbow_flex, wrist_flex, wrist_roll, gripper):

```json
{ "shoulder_pan": { "id": 1, "drive_mode": 0, "homing_offset": -1623,
                    "range_min": 676, "range_max": 3360 }, ... }
```

A Rust loader is `serde_json::from_reader` over a 6-entry
`HashMap<String, JointCal>` — trivial.

### 2. dora-rs verdict

**Skip dora.** Three reasons, in priority order:

1. **No prebuilt SO-101 / Feetech node.** A grep across the local
   dora-rs clone for `so101`, `so_follower`, `so_arm`, `feetech`,
   `sts3215`, `dynamixel`, and `rustypot` returned **zero matches**
   in any `.rs` or `.toml`. The README mentions a `dora-rustypot`
   node living in the separate `dora-rs/dora-hub` repo (not cloned
   here), but that's a generic rustypot wrapper — it would not
   know what an SO-101 is. We'd be writing the SO-101 node from
   scratch either way, on top of the same rustypot calls option (b)
   would use directly.
2. **Always-on overhead, single consumer.** dora ships two
   long-lived processes: `dora-coordinator` (control plane,
   spawns/stops per dataflow) and `dora-daemon` (always-on per
   machine, manages shared-memory IPC). Pulls in Apache Arrow 54.2,
   Tokio 1.24, Zenoh 1.1, `shared_memory_extended`. Estimated
   ~10 MB RSS for the daemon alone before any node runs. The
   robot-agent has exactly *one* consumer of joint state today
   (the closed-loop runner inside the agent itself). dora's
   shared-memory pub/sub buys nothing here that a `tokio::sync::watch`
   channel inside one process doesn't already give us.
3. **No second consumer on the horizon.** The only scenario that
   would justify dora's overhead is moving VLA inference in-process
   on the Pi (currently TASK-040, deferred). If/when that lands and
   we need 2+ consumers of the camera+state stream — VLA model,
   logger, controller — re-evaluate. Until then, dora is solving
   a problem we don't have.

dora node API for the record (in case we revisit): a Rust node is
`let (mut node, mut events) = DoraNode::init_from_env()?;` then a
`while let Some(event) = events.recv()` loop, with
`node.send_output(id, metadata, arrow_array)`. About 30–50 lines
of boilerplate plus a YAML dataflow definition. The boilerplate
itself is fine — it's everything around it (Arrow encoding cost,
daemon RSS, deployment of the coordinator on the Pi) that fails
the cost/benefit test for our setup.

### 3. Sidecar contract a Rust replacement must satisfy

These are the endpoints `crates/agent/src/clients/sidecar.rs`
already calls. A Rust replacement must serve **exactly** these
shapes on `:8765` so the agent crate doesn't need to change at
all (no risk to the 243 green tests).

| Endpoint | Wire shape | Side effect on the bus |
|---|---|---|
| `GET /state` | `{joints:[{name,position,velocity,effort,simulated}], timestamp, simulated, vla_active, recording_active}` | Calls `bus.disable_torque()` after the read (manual handling safe) |
| `GET /state/fast` | Identical to `/state` | **No** torque toggle — closed-loop hot path |
| `POST /action` | Body `{joint_name: degrees, ...}` → `{ok: bool}` | Calls `bus.enable_torque()` first |
| `GET /cameras` | `{cameras:[names], width, height}` | — |
| `GET /cameras/:name/snapshot` | `{image_b64, width, height, camera}` (base64 JPEG @ quality 60) | OpenCV `cv2.VideoCapture` |

Non-hot-path endpoints `so101_sidecar.py` exposes today that the
Rust agent does **not** call: `/health`, `/disconnect`, `/safety/*`,
`/record/*`, `/vla/*`, the keyboard teleop WebSocket. None of these
need to be reimplemented in the Rust replacement; the sidecar
swap is scoped to the five hot-path endpoints above.

LeRobot calls today (so the swap surface is exact):
`SO101Follower(SO101FollowerConfig{port,id,disable_torque_on_disconnect=True}).connect(calibrate=False)`,
then `get_observation()` returns `{f"{joint}.pos": float}` per
joint, `send_action({f"{joint}.pos": float})`, `bus.enable_torque()`
/ `disable_torque()`, `disconnect()`. The bus is guarded by a single
`threading.Lock`; an idle watchdog auto-disconnects after 5 s of
no requests. The Rust port serializes through one
`Mutex<Sts3215Controller>` instead — same model.

Cameras: USB UVC via OpenCV's `cv2.VideoCapture`. **Not** picamera2.
The picamera2 path lives in `vla_runner.py` and is the bug that
prompted the closed-loop refactor (TASK-049..052) — unrelated to
this task.

### 4. What stays in Python regardless of the swap

A Rust sidecar wins the runtime RSS battle but does **not** remove
the Python venv from the Pi image, because:

- **`/record/*`** spawns the `lerobot-record` CLI as a subprocess,
  which captures synchronized leader+follower joint streams + camera
  video and writes a parquet dataset (`data/*.parquet`,
  `videos/*.mp4`, `meta/info.json`), then auto-uploads to RustFS.
  Reimplementing this in Rust is weeks of work and not justified —
  recording happens once per training session, not in the hot path.
- **lerobot's interactive calibration tool** is the only sane way
  to recalibrate an arm in the field. We need `lerobot-calibrate`
  to remain runnable on the Pi.
- **`/vla/*`** is already orphaned by TASK-049..052 (the closed
  loop now lives inside the Rust agent). These will be deleted in
  a future Python cleanup pass on the `robot-management-system`
  side; do not reimplement them.
- **WebSocket teleop** — keyboard teleop loop in the existing
  sidecar. Not in the hot path; can stay Python or be deleted
  alongside `/vla/*`.

So the swap is "split, not replace": a small Rust binary handles
the five hot-path endpoints; the Python sidecar stays installed
on the Pi for `/record/*` and calibration tooling. Both can run
side-by-side on different ports.

### 5. Drop-in path (provisional recommendation)

Build a new Rust binary at `crates/so101-sidecar/` that:

- Listens on `:8765` (the port the Rust agent already calls).
- Serves the five hot-path endpoints from §3 byte-for-byte.
- Backs them with a `Mutex<rustypot::servo::feetech::sts3215::Sts3215Controller>`
  initialized with `with_protocol_v1()` and a `serialport::new(...,
  1_000_000)` open call.
- Loads calibration from
  `~/.cache/huggingface/hub/lerobot/robots/so_follower/<id>.json`
  via `serde_json` and applies the lerobot `_apply_calibration`
  arithmetic in Rust (~40 LOC port).
- For cameras: try `nokhwa` first; if it doesn't cooperate on
  aarch64, gate `/cameras` and `/cameras/:name/snapshot` behind a
  build flag and let the Python sidecar continue serving them on
  a different port (`:8766`). The agent's
  `clients::sidecar::camera_snapshot` URL is configurable via
  `HARDWARE_SIDECAR_URL`; we'd need a second `CAMERAS_SIDECAR_URL`
  env var if cameras stay split.
- Move the Python sidecar to `:8766` for `/record/*` and friends.
  Both daemons live behind their own systemd units.

This minimizes risk because:

- The agent crate (243 green tests) does not change at all.
- Both sidecars can run simultaneously on the same Pi during the
  TASK-033 A/B soak — the existing runbook in `deploy/shadow-pi.md`
  already documents the dual-port pattern.
- A future "fully in-process" upgrade is straightforward: drop the
  `so101-sidecar` binary and have `crates/agent/src/clients/sidecar.rs`
  call `rustypot` directly. Doing it as a separate binary first
  lets us prove out the rustypot integration with the simple HTTP
  surface we already understand, before cutting it into the
  daemon's hot path.

Estimated effort once Phase 2 numbers justify it: **1–2 days** for
the joint hot path (`/state`, `/state/fast`, `/action`); **+1 day**
for cameras if `nokhwa` works on aarch64.

### Hard gate

**Do not start Phase 3 (Rust prototype) until Phase 2 measurements
exist on the Pi.** The task body's "5–10× memory, 2–5× latency"
hypotheses are educated guesses, not data. If `so101_sidecar.py`
turns out to use < 100 MB RSS at idle and < 3 ms p95 on `/state/fast`,
the swap saves nothing measurable and isn't worth the second binary
to maintain. Phase 2 is the reactivation criterion for Phases 3–5.

### Phase 2 commands (for the next Pi session)

Run on `robot@192.168.178.45` with the arm idle and the existing
TS daemon running through the Python sidecar:

```bash
# 1. Memory baseline — three samples after a fresh start, after 1 min idle,
#    and after 100 /state requests
sudo systemctl restart neodem-so101.service
sleep 5
cat /proc/$(pgrep -f so101_sidecar)/status | grep -E '^Vm(RSS|Size|Data)'
sleep 60
cat /proc/$(pgrep -f so101_sidecar)/status | grep -E '^Vm(RSS|Size|Data)'
for i in $(seq 1 100); do curl -s http://localhost:8765/state > /dev/null; done
cat /proc/$(pgrep -f so101_sidecar)/status | grep -E '^Vm(RSS|Size|Data)'

# 2. Cold-start time — service restart to first /health 200
sudo systemctl restart neodem-so101.service
time bash -c 'until curl -sf http://localhost:8765/health >/dev/null; do sleep 0.05; done'

# 3. /state/fast latency, p50/p95/p99 over 1000 samples
for i in $(seq 1 1000); do
  curl -s -o /dev/null -w "%{time_total}\n" http://localhost:8765/state/fast
done | sort -n | awk '
  { t[NR]=$1 } END {
    print "n=" NR
    print "p50=" t[int(NR*0.50)]
    print "p95=" t[int(NR*0.95)]
    print "p99=" t[int(NR*0.99)]
    print "max=" t[NR]
  }'

# 4. /action latency — same shape, against a small joint delta
#    (build your own POST body for one joint, repeat 1000 times)

# 5. CPU under a 30 Hz polling loop for 60 s
pidstat -p $(pgrep -f so101_sidecar) 1 60 > /tmp/sidecar-cpu.log &
for i in $(seq 1 1800); do
  curl -s http://localhost:8765/state/fast > /dev/null
  sleep 0.033
done
wait
```

Append the resulting numbers as a `## Results — Phase 2` section
under this one when they're collected. If Phase 2 confirms the
5–10× memory and 2–5× latency hypotheses, file new tasks for the
`so101-sidecar` Rust crate, the calibration loader, and the
A/B soak update. If it doesn't, mark this task done with a
`## Decision — keep the Python sidecar` note and move on.

### What this section does **not** answer

- Actual Pi RSS / latency / CPU numbers (Phase 2)
- Whether `nokhwa` works on aarch64 with USB UVC cameras
- Whether the rustypot serial port read survives a 30 Hz loop for
  hours without dropping packets
- How much time the lerobot calibration arithmetic actually saves
  vs. running a quick manual recal on a fresh arm

All four are Phase 2/3 questions. They are not blockers for the
recommendation above — they're inputs to the go/no-go decision
that lives in the (still unwritten) Phase 5 memo.
