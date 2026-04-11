---
id: TASK-026
aliases:
- TASK-026
title: 'roboctl: lerobot (sidecar passthroughs — vla, record)'
slug: roboctl-lerobot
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
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# roboctl: lerobot

## Description

LeRobot/sidecar control verbs: start/stop VLA inference, start/stop teleop recording, query VLA metrics. These all map to the daemon's `/api/v1/robots/:id/vla/*` proxy endpoints from TASK-014.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/commands/lerobot.ts` — read for the full verb set.

Likely subcommands (verify):
- `roboctl lerobot vla start --model X --task Y`
- `roboctl lerobot vla stop`
- `roboctl lerobot vla status`
- `roboctl lerobot vla metrics`
- `roboctl lerobot record start --episode N`
- `roboctl lerobot record stop`

### Rust implementation

- File: `crates/roboctl/src/commands/lerobot.rs`
- Pure passthrough to `client.post_vla_*` / `client.get_vla_*` methods.

### Files to create/modify

- `crates/roboctl/src/commands/lerobot.rs`
- `crates/roboctl/src/cli.rs`

## Test Strategy

- `cargo test -p roboctl` — wiremock for each verb, assert correct daemon endpoint hit.
- Manual: against a real Pi (sidecar + daemon running), `roboctl lerobot vla status`.
%% mc-links: [[TASK-019]] %%
