---
id: TASK-038
aliases:
- TASK-038
title: 'deferred: full A2A protocol executor (@a2a-js/sdk equivalent)'
slug: deferred-a2a-protocol-executor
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

# deferred: A2A protocol executor

## Why deferred

The server only reads `/.well-known/agent-card.json` (TASK-015) for discovery. It then sends commands via plain REST (`/api/v1/robots/:id/command`), not via the A2A protocol's message schema. The `@a2a-js/sdk` `RequestHandler` and `A2AExpressApp` in TS are wired at boot but never receive a request in production — verified by grepping `server/src/` for A2A SDK imports.

## If we ever do this

- Means implementing or finding a Rust crate compatible with the A2A spec (Google's Agent2Agent protocol)
- Need to host the request handler at a documented URL, agent-card.json gains `endpoints.message_send`, etc.
- Source: `../robot-management-system/robot-agent/src/agent/agent-executor.ts`, `src/agent/agent-card.ts`

## Reactivation criteria

- Server adopts A2A as the actual transport for command pushes (replacing the REST `/command` endpoint)
- A Rust A2A SDK appears, or we hand-roll the protocol against the spec
