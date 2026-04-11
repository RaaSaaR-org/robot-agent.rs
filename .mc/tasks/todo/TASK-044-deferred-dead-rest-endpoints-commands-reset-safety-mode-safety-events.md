---
id: TASK-044
aliases:
- TASK-044
title: 'deferred: dead REST endpoints (commands, reset, safety/mode, safety/events)'
slug: deferred-dead-rest-endpoints-commands-reset-safety-mode-safety-events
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

# deferred: dead REST endpoints

## Why deferred

Four endpoints exist in the TS daemon (`robot-agent/src/api/rest-routes.ts`)
but have **zero live callers** in the production stack. A grep across
`server/src` and `app/src` was run during a post-TASK-018 audit review:

| Endpoint | TS line | Grep result |
|---|---|---|
| `GET /api/v1/robots/:id/commands` | 92 | Only hit: `app/src/mocks/handlers.ts:83` (MSW frontend mock). No production caller. |
| `POST /api/v1/robots/:id/reset` | 275 | Zero matches. TS comment says "for testing/recovery". |
| `PUT /api/v1/robots/:id/safety/mode` | 444 | Zero matches. |
| `GET /api/v1/robots/:id/safety/events` | 423 | Server has its *own* `/api/safety/events` (backed by DB, `server/src/routes/safety.routes.ts:211`). The server never asks the daemon for events. |

Same dead-code pattern as TASK-034..042. The audit pass that preceded
TASK-001 missed them because it enumerated the TS file top-down rather
than checking callers; a later recheck caught it.

## If we ever do this

All four are trivial ports:

- `GET /commands` — expose `app.commands.snapshot()` paginated. The
  `CommandLog` ring buffer already exists (added in TASK-010 in
  anticipation of this handler).
- `POST /reset` — build a fresh `Robot` from `Config` and `write()` it
  into `SharedState`.
- `PUT /safety/mode` — update `SafetyState.operating_mode` from the
  request body after validating the enum. `SafetyState` already has
  the field.
- `GET /safety/events` — needs a new `SafetyEventLog` (ring buffer of
  `SafetyEvent`). The TS `SafetyMonitor` emits events on each trigger;
  TASK-018's watchdog + TASK-013's e-stop handler would both need to
  push into the log.

## Reactivation criteria

- A real server-side caller appears for any of the four (check with
  `grep -rn "api/v1/robots/.*/commands\|/reset\|/safety/mode\|/safety/events" server/src`)
- Or: a direct integration test or operator tool needs them (e.g.
  roboctl gets a `history` / `reset` / `safety-mode` subcommand that
  would otherwise duplicate state the daemon already holds).
