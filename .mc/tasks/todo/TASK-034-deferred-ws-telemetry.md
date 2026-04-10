---
id: TASK-034
aliases:
- TASK-034
title: 'deferred: WebSocket telemetry stream'
slug: deferred-ws-telemetry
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

# deferred: WebSocket telemetry stream

## Why deferred

`/ws/telemetry/:robotId` exists in TS (`../robot-management-system/robot-agent/src/api/websocket.ts`) and broadcasts every 2s. But the **server never connects to it** — verified by grepping `server/src/` for `ws://`/`/ws/telemetry`. The frontend may use it directly someday, but currently nobody does.

The `roboctl telemetry --watch` command (TASK-022) uses HTTP polling, matching the TS roboctl. If/when a real consumer needs sub-second push, revisit.

## If we ever do this

- Use `axum::extract::ws::WebSocketUpgrade`
- Mirror the TS shape: 2s tick, telemetry snapshot frame + alert frames on state change
- Source: `../robot-management-system/robot-agent/src/api/websocket.ts`

## Reactivation criteria

- A real frontend or service starts polling for sub-second updates
- The HTTP polling load on the daemon becomes measurable (> 5% CPU)
