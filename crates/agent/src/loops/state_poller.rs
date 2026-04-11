//! Background poller for `so101_sidecar.py` `/state/fast`.
//!
//! Replaces the TS `SimulationEngine` 100ms tick — on the Pi the truth is
//! the real arm via the sidecar. Ticks every `interval` (500ms in
//! production), caches the converted joint readings on
//! `AppState.joint_readings` for the telemetry handler, and refreshes
//! `Robot.last_seen` as a liveness marker.
//!
//! Uses `/state/fast` rather than `/state` so the sidecar doesn't call
//! `disable_torque()` after reading — required for the closed-loop
//! runner (TASK-051) to be able to coexist with the poller without the
//! arm going limp between iterations.
//!
//! The loop never exits. Sidecar errors are logged at WARN with a
//! rate-limiter (first failure and every 60s thereafter) so a missing
//! sidecar doesn't flood the daemon's output; sustained outages are
//! detected by `safety_watchdog`, not here.

use std::time::Duration;

use robot_agent_api::types::JointState as ApiJointState;
use tokio::task::JoinHandle;
use tracing::{debug, info, warn};

use crate::clients::sidecar::{JointReadings, SidecarClient, SidecarJoint};
use crate::state::SharedState;
use crate::util::time::iso8601_now;

/// Spawn the background polling loop. Returns the `JoinHandle` so tests
/// can abort deterministically; production callers drop it.
pub fn spawn_state_poller(
    sidecar: SidecarClient,
    state: SharedState,
    joint_readings: JointReadings,
    interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(interval);
        // Skip-if-late so we don't try to catch up after a slow tick.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        debug!(?interval, "sidecar state poller started");

        // Rate-limit failure logs: WARN on the first failure and on every
        // recovery (failure → success transition); after that, suppress
        // until either a recovery happens OR a minute has elapsed since the
        // last log. Without this, a missing sidecar produces 2 lines/sec
        // forever and drowns the rest of the daemon's output.
        let mut consecutive_failures: u64 = 0;
        let mut last_failure_log = std::time::Instant::now() - Duration::from_secs(120);

        loop {
            tick.tick().await;
            match sidecar.state_fast().await {
                Ok(hw_state) => {
                    if consecutive_failures > 0 {
                        info!(
                            failures_suppressed = consecutive_failures - 1,
                            "sidecar recovered"
                        );
                        consecutive_failures = 0;
                    }
                    let joints: Vec<ApiJointState> = hw_state
                        .joints
                        .into_iter()
                        .map(SidecarJoint::into_api)
                        .collect();
                    joint_readings.replace(joints).await;
                    let mut s = state.write().await;
                    s.last_seen = iso8601_now();
                }
                Err(e) => {
                    consecutive_failures += 1;
                    let now = std::time::Instant::now();
                    if consecutive_failures == 1
                        || now.duration_since(last_failure_log) >= Duration::from_secs(60)
                    {
                        warn!(
                            error = %e,
                            consecutive_failures,
                            "sidecar /state/fast poll failed (suppressing further identical errors for up to 60s)"
                        );
                        last_failure_log = now;
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_config(sidecar_uri: String) -> Config {
        Config {
            port: 41243,
            robot_id: "r1".into(),
            robot_name: "n".into(),
            robot_model: "m".into(),
            robot_type: "so101".into(),
            robot_class: "lightweight".into(),
            robot_description: "d".into(),
            max_payload_kg: 0.5,
            server_url: "x".into(),
            public_url: "x".into(),
            hardware_sidecar_url: sidecar_uri,
            vla_server_url: None,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "z".into(),
            initial_floor: "f".into(),
        }
    }

    #[tokio::test]
    async fn poller_updates_joint_readings_within_200ms() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/state/fast"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "joints": [
                    {"name": "shoulder_pan", "position": 0.5, "velocity": 0.1, "effort": 0.0, "simulated": false},
                    {"name": "gripper", "position": 28.6, "velocity": 0.0, "effort": 0.0, "simulated": false}
                ],
                "timestamp": 1.0,
                "simulated": false
            })))
            .mount(&server)
            .await;

        let sidecar = SidecarClient::new(&server.uri()).unwrap();
        let cfg = test_config(server.uri());
        let state = SharedState::from_config(&cfg);
        let readings = JointReadings::new();
        let _handle = spawn_state_poller(
            sidecar,
            state.clone(),
            readings.clone(),
            Duration::from_millis(20),
        );

        let mut joints = None;
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if let Some(j) = readings.snapshot().await {
                joints = Some(j);
                break;
            }
        }
        let joints = joints.expect("polling loop should populate joint readings");
        assert_eq!(joints.len(), 2);
        assert_eq!(joints[0].name, "shoulder_pan");
        assert!((joints[0].position - 0.5).abs() < 1e-9);
        assert_eq!(joints[0].velocity, Some(0.1));

        let snap = state.snapshot().await;
        assert!(!snap.last_seen.is_empty());
    }

    #[tokio::test]
    async fn poller_survives_sidecar_500() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/state/fast"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;

        let sidecar = SidecarClient::new(&server.uri()).unwrap();
        let cfg = test_config(server.uri());
        let state = SharedState::from_config(&cfg);
        let readings = JointReadings::new();
        let handle =
            spawn_state_poller(sidecar, state, readings.clone(), Duration::from_millis(20));

        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(readings.snapshot().await.is_none());
        assert!(!handle.is_finished(), "polling loop must not exit on 500");
        handle.abort();
    }
}
