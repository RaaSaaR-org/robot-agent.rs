---
id: TASK-036
aliases:
- TASK-036
title: 'deferred: federated learning bridge (port 41244)'
slug: deferred-federated-learning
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

# deferred: federated learning

## Why deferred

`FEDERATED_ENABLED` is **not set** in `../emai-rms/pi/.env.example`. The TS `RoundLifecycle` only starts polling when the flag is true (`src/index.ts` gates it). The server-side `FederatedLearningService` exists but never pushes rounds to robot-agent in production. Pure dead code on the Pi today.

If federated learning becomes a product feature, this is also non-trivial: it spawns/talks to `federated_bridge.py` (Python sidecar), aggregates local episodes, and coordinates rounds with the server.

## If we ever do this

- Source: `../robot-management-system/robot-agent/src/federated/RoundLifecycle.ts`, `src/federated/types.ts`
- Python sidecar: `../robot-management-system/robot-agent/hardware/federated_bridge.py`
- Server side: search `server/src/services/` for `Federated`

## Reactivation criteria

- Product wants federated learning as a real feature on the Pi
- `FEDERATED_ENABLED=true` lands in the production env file
