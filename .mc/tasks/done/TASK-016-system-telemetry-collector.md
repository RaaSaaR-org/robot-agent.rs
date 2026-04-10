---
id: TASK-016
aliases:
- TASK-016
title: 'agent: system telemetry collector (sysinfo crate)'
slug: system-telemetry-collector
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- loops
sprint: ''
depends_on:
- "[[TASK-001]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: system telemetry collector

## Description

Collect host metrics (CPU, RAM, uptime, temperature) into a `TelemetrySnapshot` (DTO from TASK-001). Used by the telemetry handler (TASK-009) and — once safety policies need it — by TASK-018.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/robot/telemetry.ts` — uses Node `os.cpus()`, `os.totalmem()`, file reads from `/proc`. Per TASK-152 the Rust port is 3-5x faster with the `sysinfo` crate.

### Rust implementation

- File: `crates/agent/src/telemetry.rs`
- Crates: `sysinfo = "0.32"`
- Pattern: keep one `System` instance in `AppState` (refresh-on-read is fine for the Pi cadence; optimize later if needed).

```rust
pub struct Telemetry {
    sys: Mutex<sysinfo::System>,
}

impl Telemetry {
    pub fn new() -> Self { ... }
    pub fn snapshot(&self) -> TelemetrySnapshot {
        let mut sys = self.sys.lock();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        TelemetrySnapshot {
            cpu_percent: sys.global_cpu_usage(),
            ram_used_mb: sys.used_memory() / 1024 / 1024,
            ram_total_mb: sys.total_memory() / 1024 / 1024,
            uptime_s: sysinfo::System::uptime(),
            temp_c: read_pi_thermal_zone(),  // /sys/class/thermal/thermal_zone0/temp on Pi
            ..Default::default()
        }
    }
}
```

`read_pi_thermal_zone()` reads `/sys/class/thermal/thermal_zone0/temp` and divides by 1000. Returns `None` on non-Pi (don't fail on dev macs).

### Files to create/modify

- `crates/agent/src/telemetry.rs`
- `crates/agent/Cargo.toml` — add `sysinfo = "0.32"`
- `crates/agent/src/api/mod.rs` — `Telemetry` instance in `AppState`

## Test Strategy

- `cargo test -p robot_agent` — `Telemetry::new().snapshot()` returns non-zero CPU/RAM; `temp_c` is `Some` on Linux with the thermal zone, `None` elsewhere.
- Manual: `curl localhost:41243/api/v1/robots/$ROBOT_ID/telemetry` after TASK-009 — assert reasonable values.
%% mc-links: [[TASK-001]] %%
