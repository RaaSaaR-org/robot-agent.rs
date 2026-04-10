---
id: TASK-015
aliases:
- TASK-015
title: 'handler: GET /.well-known/agent-card.json (static)'
slug: handler-agent-card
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
- "[[TASK-001]]"
- "[[TASK-004]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# handler: agent-card.json

## Description

Serve a static JSON document at `/.well-known/agent-card.json` describing this agent. The server's `AgentCardResolver` reads it once at robot registration. **No A2A executor, no LLM, no protocol** — just JSON. The full A2A protocol is deferred (TASK-038, dead in production).

## Details

### Endpoint

`GET /.well-known/agent-card.json` → `AgentCard` (DTO from `robot_agent_api::types`)

### Current state (TS)

- `../robot-management-system/robot-agent/src/agent/agent-card.ts` — TS module that builds the card. Read it for the exact field set + ordering.
- Server caller: `../robot-management-system/server/src/services/AgentCardResolver.ts` (search for `agent-card.json`) — it parses this once per robot at registration.

### Rust implementation

- File: `crates/agent/src/api/agent_card.rs`
- Builds the card from `state.config` (robot id, public_url) at startup, holds it in `Arc<AgentCard>` inside `AppState` (no need to rebuild per request).
- Capabilities list: hardcode the same set the TS card declares (navigation, manipulation, status). These are descriptive only — they don't tie to any executor in the Rust port.

### Files to create/modify

- `crates/agent/src/api/agent_card.rs`
- `crates/agent/src/api/mod.rs` — mount route at `/.well-known/agent-card.json`

## Test Strategy

- `cargo test -p robot_agent` — axum-test, GET the endpoint, deserialize the response back into `AgentCard`, assert fields match expected.
- Cross-check: deserialize the body with the **server's** TypeScript zod schema (if you can run the server's tests against the Rust daemon). Otherwise: byte-compare the response with the TS daemon's output for the same robot config.
%% mc-links: [[TASK-001]] [[TASK-004]] %%
