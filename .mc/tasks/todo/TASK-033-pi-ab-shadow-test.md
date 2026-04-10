---
id: TASK-033
aliases:
- TASK-033
title: 'deploy: A/B shadow run on Pi (Rust daemon alongside TS)'
slug: pi-ab-shadow-test
status: backlog
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- deploy
sprint: ''
depends_on:
- '[[TASK-030]]'
- '[[TASK-031]]'
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# deploy: A/B shadow run on Pi

## Description

Final go/no-go before cutting over. Run the Rust daemon on the Pi on a non-default port (e.g. 41244) **alongside** the existing TS daemon on 41243. Point a duplicate of the server's robot-registration at the Rust port and verify behavior parity for at least one full work session.

## Details

### Setup

- Build with TASK-029
- Install via TASK-030 but override `PORT=41244` in the unit's env file
- Both daemons share the same `so101_sidecar.py` (it can serve both — read+state are idempotent; commands need to be coordinated, see below)
- Register a "shadow" robot id with the server pointing at `:41244`

### Validation matrix

| Scenario | Pass criteria |
|---|---|
| Server polls `/telemetry` for 1h | No timeouts, sysinfo values plausible |
| Server pushes 50 commands sequentially | All return same `CommandResult` shape as TS |
| Server pushes a task queue | Queue fills, drains in order, parity with TS |
| Skill execute (every skill TS supports) | Same response shape |
| Heartbeat watchdog | Disable server heartbeat → Rust daemon e-stops within 30s |
| Memory after 24h | < TS daemon's RSS (TS baseline: measure first) |

### Caveats

- **Don't run both daemons sending actions simultaneously.** Either: (a) put the TS daemon in passive/observer mode, or (b) give the Rust daemon its own physical sidecar+arm. Two daemons commanding the same arm = bad.
- This is a soak test, not a 5-minute check. Plan a half-day session.

### Files to create/modify

- `deploy/shadow-pi.md` — runbook for the A/B
- (optional) `scripts/compare-rss.sh` — diff `pgrep -f robot-agent` RSS over time

## Test Strategy

Pass: 24h shadow soak with no crash, parity on every server-driven endpoint, lower RSS than TS.
Fail: any wire-format mismatch, missing endpoint, or crash → file a follow-up task and fix before cutover.
