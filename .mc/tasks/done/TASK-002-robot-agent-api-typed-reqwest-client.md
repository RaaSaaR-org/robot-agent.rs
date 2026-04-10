---
id: TASK-002
aliases:
- TASK-002
title: 'robot_agent_api: typed reqwest client wrapping the daemon REST surface'
slug: robot-agent-api-typed-reqwest-client
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- foundation
sprint: ''
depends_on:
- "[[TASK-001]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# robot_agent_api: typed reqwest client

## Description

Build a thin async client in `crates/api/src/client.rs` that wraps every endpoint the daemon exposes. Roboctl uses it for every HTTP call; the daemon's integration tests use it instead of hand-rolled request bodies. This is what guarantees the wire format never drifts.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/api/client.ts` — TS HTTP client used by roboctl. Wraps `fetch` with typed methods. Mirror its method names so the port is obvious.

### Rust implementation

- File: `crates/api/src/client.rs`
- Crates: `reqwest`, `anyhow`, `serde`, `serde_json`
- Type: `pub struct RobotAgentClient { base_url: Url, http: reqwest::Client }`
- Constructor: `RobotAgentClient::new(base_url: impl IntoUrl) -> anyhow::Result<Self>` — sets a 5s timeout.
- One async method per endpoint, returning `anyhow::Result<T>` where `T` is a DTO from `crate::types`.

Methods (one per endpoint — full list comes from server call-site research):

```
health() -> ()
api_health() -> HealthResponse
register() -> RegisterInfo
get_robot(id: &str) -> RobotState
get_telemetry(id: &str) -> TelemetrySnapshot
post_command(id: &str, cmd: &Command) -> CommandResult
get_commands(id: &str) -> Vec<CommandResult>
post_task(id: &str, task: &Task) -> Task
get_tasks(id: &str) -> TaskQueueState
delete_task(id: &str, task_id: &str) -> ()
post_skill_execute(id: &str, req: &SkillExecuteRequest) -> SkillExecuteResponse
post_condition_check(id: &str, req: &ConditionCheckRequest) -> ConditionCheckResponse
get_safety(id: &str) -> SafetyStatus
post_safety_heartbeat(id: &str) -> ()
post_estop(id: &str) -> ()
post_estop_reset(id: &str) -> ()
get_vla(id: &str) -> VlaStatus
post_vla_start(id: &str) -> ()
post_vla_stop(id: &str) -> ()
get_vla_model(id: &str) -> VlaModelInfo
post_vla_model_switch(id: &str, model: &str) -> ()
get_vla_metrics(id: &str) -> VlaMetrics
get_agent_card() -> AgentCard
```

### Files to create/modify

- `crates/api/src/client.rs` (replace stub)

## Test Strategy

- `cargo test -p robot_agent_api` — at least one test per method using `wiremock` to stub responses and assert URL + method + body shape.
- Compile-only: every roboctl subcommand in TASK-019..028 will use this client; if a method is missing it will fail to compile.
%% mc-links: [[TASK-001]] %%
