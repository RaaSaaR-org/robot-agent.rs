---
id: TASK-025
aliases:
- TASK-025
title: 'roboctl: robot (detail / register info)'
slug: roboctl-robot
status: done
priority: 3
owner: ''
projects: []
customers: []
tags:
- core
- roboctl
sprint: ''
depends_on:
- "[[TASK-019]]"
- "[[TASK-028]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# roboctl: robot

## Description

`roboctl robot` subcommands for inspecting the robot itself (not its task state). Mirrors TS roboctl.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/commands/robot.ts` — read for the full subcommand set.

Likely subcommands (verify against TS):
- `roboctl robot info` — `client.get_robot()` → pretty table
- `roboctl robot register` — `client.register()` → endpoints + agent card URL
- `roboctl robot card` — `client.get_agent_card()` → agent card JSON

### Rust implementation

- File: `crates/roboctl/src/commands/robot.rs`
- Each verb is a clap nested subcommand under `Command::Robot { ... }`.

### Files to create/modify

- `crates/roboctl/src/commands/robot.rs`
- `crates/roboctl/src/cli.rs`

## Test Strategy

- `cargo test -p roboctl` — wiremock for each verb, assert correct request.
- Manual: `roboctl robot info`, `roboctl robot card | jq` (the latter pipes through `jq`, so output must be valid JSON).
%% mc-links: [[TASK-019]] [[TASK-028]] %%
