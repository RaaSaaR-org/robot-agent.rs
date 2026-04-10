//! Embodiment YAML loader.
//!
//! Loads `embodiments/so101.yaml` (a verbatim copy of
//! `robot-management-system/robot-agent/src/embodiment/configs/so101.yaml`)
//! into a typed `Embodiment` struct via `include_str!`. The YAML ships in the
//! binary so the Pi deploy stays a single artifact — no runtime file lookup.
//!
//! Only `so101` is supported. Other embodiments (h1/g1/generic) are deferred
//! to TASK-041 because no Pi in the current fleet runs them.

use anyhow::{Context, Result};
use serde::Deserialize;

const SO101_YAML: &str = include_str!("../embodiments/so101.yaml");

/// Top-level embodiment description.
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // consumed by safety monitor (TASK-018) + hardware client (TASK-007)
pub struct Embodiment {
    pub embodiment_tag: String,
    pub manufacturer: String,
    pub model: String,
    #[serde(default)]
    pub description: Option<String>,
    pub action: ActionSpec,
    pub proprioception: ProprioSpec,
    pub cameras: Vec<CameraSpec>,
    pub limits: LimitsSpec,
    pub safety: SafetySpec,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct ActionSpec {
    pub dim: u32,
    pub normalization: NormalizationSpec,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct NormalizationSpec {
    pub mean: Vec<f64>,
    pub std: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct ProprioSpec {
    pub dim: u32,
    pub joint_names: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct CameraSpec {
    pub name: String,
    /// `[width, height]` in pixels.
    pub resolution: [u32; 2],
    pub fov: f64,
    /// `[x, y, z]` in metres relative to the robot base.
    pub position: [f64; 3],
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct LimitsSpec {
    pub position: PositionLimits,
    /// Per-joint maximum velocity in rad/s.
    pub velocity: Vec<f64>,
    /// Per-joint maximum torque in Nm.
    pub torque: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct PositionLimits {
    pub lower: Vec<f64>,
    pub upper: Vec<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct SafetySpec {
    /// End-effector max linear speed in m/s.
    pub max_speed: f64,
    pub workspace: Workspace,
    pub collision_margin: f64,
    /// Force limit in Newtons.
    pub force_limit: f64,
}

/// Workspace constraint. Currently only `sphere` is used by so101; flat enum
/// keeps the door open for `box` etc. without breaking deserialization.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(dead_code)]
pub enum Workspace {
    Sphere {
        center: [f64; 3],
        radius: f64,
    },
    Box {
        min: [f64; 3],
        max: [f64; 3],
    },
}

/// Parse the embedded `so101.yaml` into an `Embodiment`.
pub fn load_so101() -> Result<Embodiment> {
    serde_yaml::from_str(SO101_YAML).context("failed to parse embedded so101.yaml")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so101_yaml_parses() {
        let e = load_so101().expect("yaml should parse");
        assert_eq!(e.embodiment_tag, "so101_arm");
        assert_eq!(e.manufacturer, "SO-ARM100");
        assert_eq!(e.model, "SO101");
        assert_eq!(e.version, "1.0.0");
    }

    #[test]
    fn so101_has_six_joints() {
        let e = load_so101().unwrap();
        assert_eq!(e.action.dim, 6);
        assert_eq!(e.proprioception.joint_names.len(), 6);
        assert_eq!(e.proprioception.joint_names[0], "shoulder_pan");
        assert_eq!(e.proprioception.joint_names[5], "gripper");
    }

    #[test]
    fn normalization_arrays_match_action_dim() {
        let e = load_so101().unwrap();
        assert_eq!(e.action.normalization.mean.len() as u32, e.action.dim);
        assert_eq!(e.action.normalization.std.len() as u32, e.action.dim);
    }

    #[test]
    fn position_limits_round_trip() {
        let e = load_so101().unwrap();
        // Per-joint lower/upper present and well-formed.
        assert_eq!(e.limits.position.lower.len(), 6);
        assert_eq!(e.limits.position.upper.len(), 6);
        for (lo, hi) in e
            .limits
            .position
            .lower
            .iter()
            .zip(e.limits.position.upper.iter())
        {
            assert!(lo < hi, "lower {lo} should be < upper {hi}");
        }
        assert_eq!(e.limits.velocity.len(), 6);
        assert_eq!(e.limits.torque.len(), 6);
    }

    #[test]
    fn workspace_is_sphere_for_so101() {
        let e = load_so101().unwrap();
        match e.safety.workspace {
            Workspace::Sphere { center, radius } => {
                assert_eq!(center, [0.0, 0.0, 0.15]);
                assert!((radius - 0.45).abs() < 1e-9);
            }
            other => panic!("expected sphere workspace, got {other:?}"),
        }
        assert!((e.safety.max_speed - 0.5).abs() < 1e-9);
        assert!((e.safety.force_limit - 50.0).abs() < 1e-9);
    }

    #[test]
    fn cameras_present_with_wrist_enabled() {
        let e = load_so101().unwrap();
        assert_eq!(e.cameras.len(), 2);
        let wrist = e
            .cameras
            .iter()
            .find(|c| c.name == "wrist_camera")
            .expect("wrist camera");
        assert!(wrist.enabled);
        assert_eq!(wrist.resolution, [224, 224]);
    }
}
