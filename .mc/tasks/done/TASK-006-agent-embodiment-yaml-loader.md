---
id: TASK-006
aliases:
- TASK-006
title: 'agent: embodiment YAML loader (so101 only)'
slug: agent-embodiment-yaml-loader
status: done
priority: 2
owner: ''
projects: []
customers: []
tags:
- core
- foundation
sprint: ''
depends_on:
- "[[TASK-003]]"
due_date: ''
created: 2026-04-11
updated: 2026-04-11
---



# agent: embodiment YAML loader

## Description

Load `so101.yaml` at startup into a typed `Embodiment` struct. Provides joint names, limits, safety bounds, and camera config to the safety monitor and hardware client. **Only so101** — h1, g1, generic embodiments are deferred (TASK-041) because they aren't in the current Pi production target.

## Details

### Current state (TS)

- `../robot-management-system/robot-agent/src/embodiment/embodiment-loader.ts` — TS loader, parses YAML with `yaml` package, instantiates `JointMapper` and `CameraConfigManager`.
- `../robot-management-system/robot-agent/src/embodiment/configs/so101.yaml` — the source YAML. **Copy this file verbatim** into `crates/agent/embodiments/so101.yaml` (or load via `include_str!` from the original path — see Files section).
- `../robot-management-system/robot-agent/src/embodiment/normalizer.ts`, `joint-mapper.ts` — joint normalization helpers. Port the math one-to-one once `Embodiment` is loadable; the math is small (mean/std normalization).

### Rust implementation

- File: `crates/agent/src/embodiment.rs`
- Crates: `serde`, `serde_yaml = "0.9"`, `anyhow`

```rust
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct Embodiment {
    pub embodiment_tag: String,
    pub manufacturer: String,
    pub model: String,
    pub description: Option<String>,
    pub action: ActionSpec,           // dim, normalization { mean, std }
    pub proprioception: ProprioSpec,  // dim, joint_names
    pub cameras: Vec<CameraSpec>,
    pub limits: LimitsSpec,           // position, velocity, torque
    pub safety: SafetySpec,           // max_speed, workspace box, force_limit, collision_margin
    pub version: String,
}
```

Load:

```rust
pub fn load_so101() -> anyhow::Result<Embodiment> {
    let yaml = include_str!("../embodiments/so101.yaml");
    Ok(serde_yaml::from_str(yaml)?)
}
```

Embed via `include_str!` so the YAML ships in the binary — no runtime file lookup, important for the single-binary Pi deploy story.

`AppState` from TASK-005 grows an `embodiment: Arc<Embodiment>` field.

### Files to create/modify

- `crates/agent/embodiments/so101.yaml` (copy from `../../robot-management-system/robot-agent/src/embodiment/configs/so101.yaml`)
- `crates/agent/src/embodiment.rs`
- `crates/agent/Cargo.toml` — add `serde_yaml = "0.9"`
- `crates/agent/src/api/mod.rs` — add `embodiment` field to `AppState`

## Test Strategy

- `cargo test -p robot_agent` — `test_load_so101` asserts the embedded YAML deserializes and `embodiment_tag == "so101"`, `proprioception.joint_names.len() == 6`.
- Spot-check that `safety.workspace` and `limits.position` round-trip correctly (these get used by the safety monitor).
%% mc-links: [[TASK-003]] %%
