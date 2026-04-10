---
id: TASK-035
aliases:
- TASK-035
title: 'deferred: bilateral teleop WebSocket + frame recorder'
slug: deferred-bilateral-teleop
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

# deferred: bilateral teleop

## Why deferred

`/ws/teleop/bilateral` and `FrameRecorder` exist in TS (`src/api/bilateral-teleop.ts`, `src/teleop/FrameRecorder.ts`) but the **server never connects to either**. The teleop flow on the Pi today is: operator runs `recorder.py` directly via the sidecar's `POST /record/start` (which TASK-014 already proxies). The bilateral WebSocket path is unused.

## If we ever do this

- Bilateral teleop WS path implies a leader → follower joint mapping running in the daemon (not the sidecar). Significant complexity, real-time constraints.
- Source: `../robot-management-system/robot-agent/src/api/bilateral-teleop.ts`, `src/teleop/FrameRecorder.ts`

## Reactivation criteria

- Product brings back live bilateral teleop as a user-facing feature
- A frontend client materializes that connects to `/ws/teleop/bilateral`
