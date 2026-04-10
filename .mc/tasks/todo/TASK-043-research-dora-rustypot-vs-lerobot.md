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
