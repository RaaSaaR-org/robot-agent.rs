---
id: TASK-042
aliases:
- TASK-042
title: 'deferred: local simulation engine (100ms tick) for hardware-less dev'
slug: deferred-local-simulation-engine
status: backlog
priority: 4
owner: ''
projects: []
customers: []
tags:
- deferred
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# deferred: local simulation engine

## Why deferred

The TS `SimulationEngine` runs a 100ms tick that simulates kinematics + battery drain when there's no real arm attached — purely a dev convenience for working on the daemon without a Pi or arm. On the production Pi the truth comes from `so101_sidecar.py` reading the real arm, so the simulator is dead weight there.

For Rust, dev work can either: (a) run against a mock sidecar (TASK-031 already provides one), or (b) run the existing TS daemon as the dev fixture. Either is cheaper than porting the simulator.

## If we ever do this

- Source: `../robot-management-system/robot-agent/src/robot/SimulationEngine.ts`
- Implement as a `--sim` CLI flag that disables the hardware polling loop (TASK-017) and instead runs a tokio task ticking the state forward.
- Keep it feature-gated (`--features sim`) so the production binary doesn't include simulation code.

## Reactivation criteria

- Devs report friction running the daemon locally without a real sidecar
- The mock-sidecar approach in `crates/agent/tests/common/mod.rs` proves insufficient for interactive development
