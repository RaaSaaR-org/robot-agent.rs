---
id: TASK-012
aliases:
- TASK-012
title: 'handlers: skills + conditions'
slug: handlers-skills-conditions
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- rest
sprint: ''
depends_on:
- "[[TASK-010]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# handlers: skills + conditions

## Description

Two endpoints the server's `SkillExecutionService` calls. Semantics are not documented in TASK-152 (these were added after the original roadmap), so **read the TS implementation first** before porting.

## Details

### Endpoints

- `POST /api/v1/robots/:id/skills/execute` — execute a high-level skill (a named, parameterized action). Probably maps to a sequence of low-level commands, possibly with retries.
- `POST /api/v1/robots/:id/conditions/check` — evaluate a precondition (e.g. "is gripper holding an object?", "is robot in zone X?") and return boolean + reason.

### Current state (TS)

**Read these first to understand semantics:**

- `../robot-management-system/robot-agent/src/api/rest-routes.ts` — find `/skills/execute` and `/conditions/check` handlers, capture request/response shapes
- Look for `SkillRegistry` or similar in `src/robot/` or `src/skills/` (path may not exist — discover)
- Server caller: `../robot-management-system/server/src/services/SkillExecutionService.ts:545` — read this carefully, it defines the contract from the server side

### Rust implementation

- File: `crates/agent/src/api/skills.rs`
- DTOs already added in TASK-001 (`SkillExecuteRequest/Response`, `ConditionCheckRequest/Response`)
- Implementation strategy depends on what TS does:
  - If it's a registry of skill names → port the registry as a `HashMap<&'static str, fn(...) -> ...>`
  - If skills are scripts/configs → load on startup

**Open question** for the implementer: do skills need access to the embodiment YAML (e.g. for joint limits)? Probably yes — pass `state.embodiment` in.

### Files to create/modify

- `crates/agent/src/api/skills.rs`
- `crates/agent/src/api/mod.rs`

## Test Strategy

- `cargo test -p robot_agent` — for each known skill (enumerate from TS), happy-path test.
- For conditions: test true case + false case.
- E2E: server-side `SkillExecutionService` exists in tests; if there's a fixture, point it at the Rust daemon and confirm parity.
%% mc-links: [[TASK-010]] %%
