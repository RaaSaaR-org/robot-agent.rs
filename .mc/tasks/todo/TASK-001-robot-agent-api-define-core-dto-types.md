---
id: TASK-001
aliases:
- TASK-001
title: 'robot_agent_api: define core DTO types'
slug: robot-agent-api-define-core-dto-types
status: backlog
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- foundation
sprint: ''
depends_on: []
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---

# robot_agent_api: define core DTO types

## Description

Define every REST DTO the daemon and the CLI exchange, in `crates/api/src/types.rs`. This is the single source of truth for wire format — both `crates/agent` (handler return types) and `crates/roboctl` (parsed responses) depend on it. Without this, the two binaries will drift.

## Details

### Current state (TS)

Types are scattered across:
- `../robot-management-system/robot-agent/src/robot/types.ts` — `RobotState`, `Pose`, `JointState`, `BatteryStatus`, `OperationalStatus`
- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — request/response shapes for each endpoint (inline TS interfaces)
- `../robot-management-system/robot-agent/src/safety/types.ts` — `SafetyStatus`, `SafetyEvent`
- `../robot-management-system/robot-agent/src/agent/agent-card.ts` — `AgentCard` shape (A2A discovery JSON)
- `../robot-management-system/robot-agent/src/vla/types.ts` — `VlaStatus`, `VlaModelInfo`, `VlaMetrics`
- `../robot-management-system/robot-agent/cli/src/api/types.ts` — what the TS CLI parses

### Rust implementation

- File: `crates/api/src/types.rs`
- Crates: `serde` (Serialize + Deserialize, derive), `serde_json::Value` for opaque payloads
- Conventions: `#[serde(rename_all = "camelCase")]` on every struct so the wire format matches the existing TS server. Use `Option<T>` for nullable fields. Timestamps as `String` (ISO 8601) for now — no chrono dependency until something needs to math on them.

Top-level types to define (read the TS files above to get the exact field set):

- `RobotState { id, name, model, robot_type, status, pose, joints, battery, last_update, ... }`
- `Pose { x, y, z, theta, zone, floor }`
- `JointState { name, position, velocity, effort }`
- `BatteryStatus { percent, charging, voltage }`
- `OperationalStatus` (enum: `idle`, `moving`, `executing`, `error`, `estopped`)
- `Command { kind, payload }` and `CommandResult { id, status, started_at, finished_at, error }`
- `TelemetrySnapshot { cpu_percent, ram_used_mb, ram_total_mb, uptime_s, temp_c, ... }` (TASK-016 will fill the producer)
- `Task { id, kind, payload, priority, created_at }` and `TaskQueueState { items, max_size }`
- `SafetyStatus { estopped, last_heartbeat, violations: Vec<SafetyViolation> }` and `SafetyViolation`
- `VlaStatus { running, model, started_at }`, `VlaModelInfo`, `VlaMetrics`
- `SkillExecuteRequest`, `SkillExecuteResponse`, `ConditionCheckRequest`, `ConditionCheckResponse` — read TS first, semantics not in TASK-152
- `AgentCard { name, description, version, capabilities, endpoints, ... }` — match the JSON the server's `AgentCardResolver` parses
- `RegisterInfo { robot_id, public_url, agent_card_url, endpoints }`

### Files to create/modify

- `crates/api/src/types.rs` (replace stub)
- `crates/api/src/lib.rs` already re-exports `pub mod types;` — no change

## Test Strategy

- `cargo test -p robot_agent_api` — add round-trip tests: `serde_json::to_string` then `from_str`, assert equality, for at least one instance of every top-level struct.
- Manual: `cargo doc -p robot_agent_api --open` and confirm every type is documented.
- Cross-check against the TS server: pick three random TS interfaces and confirm field names + types match exactly (camelCase).
