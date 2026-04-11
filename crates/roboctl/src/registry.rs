//! Persistent robot profile registry for the `lerobot` wrapper
//! commands.
//!
//! Separate from [`crate::config`] — that holds user preferences
//! (`default-config.toml`); this holds robot profiles keyed by name
//! (`robots.toml`). Matches the TS split in
//! `robot-agent/cli/src/utils/registry.ts`.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Confy app name (shared with `crate::config`).
const APP_NAME: &str = "roboctl";
/// Confy `config_name` — becomes `robots.toml` on disk.
const CONFIG_NAME: &str = "robots";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CameraConfig {
    pub name: String,
    /// Camera backend (e.g. `opencv`, `picamera2`).
    #[serde(rename = "type")]
    pub camera_type: String,
    pub index: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TeleopConfig {
    #[serde(rename = "type")]
    pub teleop_type: String,
    pub port: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RobotProfile {
    pub name: String,
    /// LeRobot robot type (e.g. `so101_follower`).
    #[serde(rename = "type")]
    pub robot_type: String,
    /// Serial port path (e.g. `/dev/ttyACM0`).
    pub port: String,
    /// Robot id passed to LeRobot. Defaults to `name` if unset.
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calibration_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<CameraConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teleop: Option<TeleopConfig>,
}

/// On-disk schema. A `BTreeMap` gives stable ordering for `list`
/// output without a secondary sort.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RobotRegistry {
    #[serde(default)]
    pub robots: BTreeMap<String, RobotProfile>,
}

pub fn load() -> Result<RobotRegistry> {
    confy::load(APP_NAME, Some(CONFIG_NAME))
        .with_context(|| "failed to load roboctl robots registry")
}

pub fn save(reg: &RobotRegistry) -> Result<()> {
    confy::store(APP_NAME, Some(CONFIG_NAME), reg)
        .with_context(|| "failed to save roboctl robots registry")
}

/// Return the on-disk path confy uses for `robots.toml`. Currently
/// only called by `roboctl robot show` debug output paths that don't
/// exist yet — a future task may surface it via
/// `roboctl robot path`.
#[allow(dead_code)]
pub fn registry_path() -> Result<std::path::PathBuf> {
    confy::get_configuration_file_path(APP_NAME, Some(CONFIG_NAME))
        .with_context(|| "failed to resolve roboctl robots registry path")
}

/// Insert-or-update. Returns `true` if a profile with this name
/// already existed (caller can then print "Updated" instead of
/// "Added").
pub fn upsert(reg: &mut RobotRegistry, profile: RobotProfile) -> bool {
    let existed = reg.robots.contains_key(&profile.name);
    reg.robots.insert(profile.name.clone(), profile);
    existed
}

pub fn get<'a>(reg: &'a RobotRegistry, name: &str) -> Option<&'a RobotProfile> {
    reg.robots.get(name)
}

pub fn remove(reg: &mut RobotRegistry, name: &str) -> bool {
    reg.robots.remove(name).is_some()
}

/// Render a profile for `roboctl robot show` and the `add` confirmation.
pub fn print_profile(profile: &RobotProfile) {
    println!("  Type:    {}", profile.robot_type);
    println!("  Port:    {}", profile.port);
    println!("  ID:      {}", profile.id);
    if let Some(dir) = &profile.calibration_dir {
        println!("  CalDir:  {dir}");
    }
    if let Some(tel) = &profile.teleop {
        let tail = tel
            .id
            .as_deref()
            .map(|i| format!(" ({i})"))
            .unwrap_or_default();
        println!("  Teleop:  {} @ {}{tail}", tel.teleop_type, tel.port);
    }
    for cam in &profile.cameras {
        println!("  Camera:  {} ({}:{})", cam.name, cam.camera_type, cam.index);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> RobotProfile {
        RobotProfile {
            name: "my-so101".into(),
            robot_type: "so101_follower".into(),
            port: "/dev/ttyACM0".into(),
            id: "my-so101".into(),
            calibration_dir: Some("/tmp/cal".into()),
            cameras: vec![CameraConfig {
                name: "wrist".into(),
                camera_type: "opencv".into(),
                index: 0,
                width: Some(320),
                height: Some(240),
                fps: Some(10),
            }],
            teleop: Some(TeleopConfig {
                teleop_type: "so101_leader".into(),
                port: "/dev/ttyACM1".into(),
                id: Some("leader-01".into()),
            }),
        }
    }

    #[test]
    fn toml_round_trip_with_full_profile() {
        let mut reg = RobotRegistry::default();
        upsert(&mut reg, sample());
        let s = toml::to_string(&reg).unwrap();
        let back: RobotRegistry = toml::from_str(&s).unwrap();
        assert_eq!(back.robots.len(), 1);
        assert_eq!(back.robots.get("my-so101"), Some(&sample()));
    }

    #[test]
    fn toml_preserves_type_rename() {
        // `type` is a Rust keyword, so the struct fields are
        // `robot_type` / `camera_type` / `teleop_type` but the on-disk
        // key is `type`. Confirm the rename round-trips both ways.
        let mut reg = RobotRegistry::default();
        upsert(&mut reg, sample());
        let s = toml::to_string(&reg).unwrap();
        assert!(s.contains("type = \"so101_follower\""));
        assert!(s.contains("type = \"opencv\""));
        assert!(s.contains("type = \"so101_leader\""));
    }

    #[test]
    fn upsert_returns_existed_flag() {
        let mut reg = RobotRegistry::default();
        assert!(!upsert(&mut reg, sample())); // first insert → false
        assert!(upsert(&mut reg, sample())); // second → true
    }

    #[test]
    fn remove_returns_false_for_unknown() {
        let mut reg = RobotRegistry::default();
        upsert(&mut reg, sample());
        assert!(remove(&mut reg, "my-so101"));
        assert!(!remove(&mut reg, "my-so101"));
        assert!(!remove(&mut reg, "nonexistent"));
    }

    #[test]
    fn get_returns_reference() {
        let mut reg = RobotRegistry::default();
        upsert(&mut reg, sample());
        let got = get(&reg, "my-so101").unwrap();
        assert_eq!(got.port, "/dev/ttyACM0");
    }

    #[test]
    fn empty_cameras_vec_is_skipped_in_toml() {
        let mut p = sample();
        p.cameras.clear();
        let mut reg = RobotRegistry::default();
        upsert(&mut reg, p);
        let s = toml::to_string(&reg).unwrap();
        assert!(!s.contains("cameras = "));
    }

    #[test]
    fn missing_teleop_is_none_on_load() {
        // Older profiles without a `teleop` section should still parse.
        let minimal = r#"
[robots.simple]
name = "simple"
type = "so101_follower"
port = "/dev/ttyACM0"
id = "simple"
"#;
        let reg: RobotRegistry = toml::from_str(minimal).unwrap();
        let p = reg.robots.get("simple").unwrap();
        assert!(p.teleop.is_none());
        assert_eq!(p.calibration_dir, None);
        assert_eq!(p.cameras.len(), 0);
    }
}
