---
id: TASK-027
aliases:
- TASK-027
title: 'roboctl: interactive REPL mode'
slug: roboctl-repl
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
- "[[TASK-021]]"
- "[[TASK-022]]"
- "[[TASK-023]]"
- "[[TASK-024]]"
- "[[TASK-025]]"
- "[[TASK-026]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# roboctl: REPL mode

## Description

`roboctl` (no args) drops into an interactive REPL where the user can issue subcommands repeatedly without re-establishing the HTTP client. Mirrors TS roboctl repl.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/repl.ts` — uses `readline` (Node built-in). Read for the prompt format and any special meta-commands (`exit`, `help`, `clear`).

### Rust implementation

- File: `crates/roboctl/src/repl.rs`
- Crate: `rustyline = "14"`
- Loop: read line → parse with `Cli::try_parse_from(["roboctl", *split_line])` → dispatch (reuse the same dispatch table as `main`). `exit` / `quit` / ctrl-d to leave.
- Persist history in `~/.config/roboctl/history`.

### Files to create/modify

- `crates/roboctl/src/repl.rs`
- `crates/roboctl/src/main.rs` — when `Cli.command.is_none()`, drop into REPL
- `crates/roboctl/Cargo.toml` — add `rustyline = "14"`

## Test Strategy

- Hard to unit-test interactively. Add a `repl::dispatch_line(client, "status")` function that's pure async + line-string in / Result out. Test that.
- Manual: `roboctl`, type `status`, type `help`, type `exit`.
%% mc-links: [[TASK-021]] [[TASK-022]] [[TASK-023]] [[TASK-024]] [[TASK-025]] [[TASK-026]] %%
