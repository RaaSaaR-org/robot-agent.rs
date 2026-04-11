---
id: TASK-020
aliases:
- TASK-020
title: 'roboctl: persistent config (selected robot, default identity)'
slug: roboctl-persistent-config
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



# roboctl: persistent config

## Description

Persist the user's selected robot URL and default identity across invocations. TS uses the `conf` npm package; Rust port uses `confy` + `directories`.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/cli/src/utils/config.ts` — uses `conf` package, stores under platform config dir. Read for the schema (probably {selected_robot, robots[], default_format}).

### Rust implementation

- File: `crates/roboctl/src/config.rs`
- Crates: `confy = "0.6"`, `directories = "5"` (transitively via confy), `serde`

```rust
#[derive(Serialize, Deserialize, Default)]
pub struct RoboctlConfig {
    pub selected_robot: Option<String>,
    pub robots: HashMap<String, RobotEntry>,
    pub default_format: OutputFormat,
}

pub fn load() -> anyhow::Result<RoboctlConfig> {
    confy::load("roboctl", None).map_err(Into::into)
}

pub fn save(cfg: &RoboctlConfig) -> anyhow::Result<()> {
    confy::store("roboctl", None, cfg).map_err(Into::into)
}
```

Stored at `~/Library/Application Support/roboctl/default-config.toml` (mac), `~/.config/roboctl/default-config.toml` (linux). Config flag resolution chain in TASK-019 reads this between env and built-in default.

Add subcommands `roboctl config get/set/list` for editing.

### Files to create/modify

- `crates/roboctl/src/config.rs`
- `crates/roboctl/src/cli.rs` — add `Config { ... }` subcommand
- `crates/roboctl/Cargo.toml` — add `confy = "0.6"`

## Test Strategy

- `cargo test -p roboctl` — load/save round-trip in a tempdir (override `XDG_CONFIG_HOME`).
- Manual: `roboctl config set selected_robot http://localhost:41243`, then `roboctl status` (after TASK-021) uses it.
%% mc-links: [[TASK-019]] %%
