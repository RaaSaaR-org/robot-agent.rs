//! Host system metrics collector built on `sysinfo`.
//!
//! Produces a `RobotTelemetry` snapshot from the host (CPU, RAM, SoC
//! temperature). The Pi exposes its SoC temperature at
//! `/sys/class/thermal/thermal_zone0/temp` (millidegrees Celsius); on dev
//! macs that path is absent and `temperature` falls back to `0.0` rather
//! than failing — host metrics must never block a telemetry response.
//!
//! `RobotTelemetry::sensors` is left empty here — domain-specific sensor
//! data (joint positions, forces, etc.) comes from the sidecar's `/state`
//! readings that the state poller caches, not the host metrics.
//!
//! Was previously named `telemetry.rs`; renamed in TASK-048 because the
//! overloaded term conflicted with the wire-format `RobotTelemetry` DTO.

use std::sync::Mutex;

use robot_agent_api::types::{PowerSource, RobotTelemetry, RobotType};
use sysinfo::{MemoryRefreshKind, RefreshKind, System};

use crate::config::Config;
use crate::util::time::iso8601_now;

/// Cached `sysinfo::System` plus the robot identity. Held in `AppState` so
/// snapshots are cheap; sysinfo deltas need at least one prior refresh, so
/// we never throw the instance away.
pub struct HostMetrics {
    sys: Mutex<System>,
    robot_id: String,
    robot_type: Option<RobotType>,
}

impl HostMetrics {
    /// Create a new collector for `robot_id`. The first refresh primes the
    /// CPU counters; subsequent `snapshot()` calls produce real deltas.
    pub fn new(robot_id: String, robot_type: Option<RobotType>) -> Self {
        let mut sys = System::new_with_specifics(
            RefreshKind::new()
                .with_cpu(sysinfo::CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self {
            sys: Mutex::new(sys),
            robot_id,
            robot_type,
        }
    }

    /// Convenience constructor that reads robot identity from `Config` —
    /// saves every test fixture + `main.rs` from repeating the same two
    /// lines.
    pub fn from_config(config: &Config) -> Self {
        Self::new(config.robot_id.clone(), parse_robot_type(&config.robot_type))
    }

    /// Read fresh CPU + memory counters and emit a `RobotTelemetry` snapshot.
    pub fn snapshot(&self) -> RobotTelemetry {
        let mut sys = self.sys.lock().expect("host metrics mutex poisoned");
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let total = sys.total_memory();
        let used = sys.used_memory();
        let memory_usage = if total > 0 {
            (used as f64 / total as f64) * 100.0
        } else {
            0.0
        };

        // SO-101 is AC-powered → no battery readings.
        let power_source = match self.robot_type {
            Some(RobotType::So101) => Some(PowerSource::AcPowered),
            _ => None,
        };

        RobotTelemetry {
            robot_id: self.robot_id.clone(),
            robot_type: self.robot_type.clone(),
            battery_level: None,
            battery_voltage: None,
            battery_temperature: None,
            power_source,
            cpu_usage: sys.global_cpu_usage() as f64,
            memory_usage,
            disk_usage: None,
            temperature: read_pi_thermal_zone().unwrap_or(0.0),
            humidity: None,
            speed: None,
            sensors: Default::default(),
            joint_states: None,
            errors: None,
            warnings: None,
            timestamp: iso8601_now(),
        }
    }
}

/// Read `/sys/class/thermal/thermal_zone0/temp` and convert millidegrees to
/// degrees Celsius. Returns `None` on platforms without that path (dev macs)
/// or if the file is unreadable for any reason — host metrics must never
/// fail the request, just degrade.
fn read_pi_thermal_zone() -> Option<f64> {
    let raw = std::fs::read_to_string("/sys/class/thermal/thermal_zone0/temp").ok()?;
    let millidegrees: f64 = raw.trim().parse().ok()?;
    Some(millidegrees / 1000.0)
}

/// Map a `robot_type` config string to the typed enum. Private helper —
/// callers should use `HostMetrics::from_config` instead of calling this
/// directly.
fn parse_robot_type(s: &str) -> Option<RobotType> {
    match s {
        "so101" => Some(RobotType::So101),
        "h1" => Some(RobotType::H1),
        "g1" => Some(RobotType::G1),
        "generic" => Some(RobotType::Generic),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_populates_identity() {
        let t = HostMetrics::new("so101-test".into(), Some(RobotType::So101));
        let snap = t.snapshot();
        assert_eq!(snap.robot_id, "so101-test");
        assert_eq!(snap.robot_type, Some(RobotType::So101));
        assert_eq!(snap.power_source, Some(PowerSource::AcPowered));
        assert_eq!(snap.battery_level, None);
        assert!(!snap.timestamp.is_empty());
    }

    #[test]
    fn snapshot_reports_real_memory() {
        let t = HostMetrics::new("r".into(), None);
        let snap = t.snapshot();
        assert!(snap.memory_usage >= 0.0 && snap.memory_usage <= 100.0);
    }

    #[test]
    fn snapshot_cpu_in_range() {
        let t = HostMetrics::new("r".into(), None);
        let snap = t.snapshot();
        assert!(snap.cpu_usage >= 0.0);
        // No platform legitimately reports above 100% per-core normalized.
        assert!(snap.cpu_usage <= 12_800.0); // generous cross-platform bound
    }

    #[test]
    fn parse_robot_type_known_values() {
        assert_eq!(parse_robot_type("so101"), Some(RobotType::So101));
        assert_eq!(parse_robot_type("h1"), Some(RobotType::H1));
        assert_eq!(parse_robot_type("g1"), Some(RobotType::G1));
        assert_eq!(parse_robot_type("generic"), Some(RobotType::Generic));
        assert_eq!(parse_robot_type("nope"), None);
    }

    #[test]
    fn thermal_zone_returns_some_only_on_pi() {
        let r = read_pi_thermal_zone();
        if let Some(t) = r {
            // Pi SoC realistic range: -10..=120 °C.
            assert!(t > -50.0 && t < 200.0);
        }
    }
}
