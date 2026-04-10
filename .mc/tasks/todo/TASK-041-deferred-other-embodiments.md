---
id: TASK-041
aliases:
- TASK-041
title: 'deferred: embodiment configs for h1, g1, generic'
slug: deferred-other-embodiments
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

# deferred: other embodiments

## Why deferred

`../emai-rms/pi/.env.example` sets `ROBOT_TYPE=so101`. h1 / g1 / generic embodiments exist in TS but no Pi in the fleet currently runs them. TASK-006 ports only `so101.yaml`. Adding more embodiments is mechanical (copy YAML, deserialize) but unjustified until a non-so101 robot enters the fleet.

## If we ever do this

- Source: `../robot-management-system/robot-agent/src/embodiment/configs/{h1,g1,generic}.yaml`
- TASK-006's loader is already a single function that reads `so101.yaml` via `include_str!`. Generalize to a `match config.robot_type` and load from a static map of `(robot_type → yaml str)`.

## Reactivation criteria

- A new robot type lands in the fleet
- A second `ROBOT_TYPE` value appears in any production env file
