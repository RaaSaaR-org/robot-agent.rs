//! Safety heartbeat watchdog (server → robot communication timeout).
//!
//! Background tokio task that triggers an e-stop if the server stops
//! sending `POST /safety/heartbeat` calls. Per ISO 10218-1 industrial robot
//! safety, a lost server link must drop the robot into a controlled stop
//! within a bounded time. We default to 30 seconds with a 1 Hz check rate
//! (so worst-case reaction is ~31s).
//!
//! This module owns the watchdog loop; the HTTP handlers for the safety
//! endpoints live in `crate::api::safety` and write into the same
//! `SafetyState` that the watchdog reads.
//!
//! Grace period behavior: if the daemon has **never** received a
//! heartbeat since startup, the watchdog is a no-op. Once the first
//! heartbeat arrives, the timer starts. This prevents a freshly-booted
//! daemon from e-stopping itself before the server even registers it
//! (observed during the first live shadow test against the RMS server).

use std::time::Duration;

use robot_agent_api::types::{EStopTrigger, RobotStatus};
use tokio::task::JoinHandle;
use tracing::{info, warn};

use crate::api::AppState;

/// Default communication timeout. ISO 10218-1 doesn't mandate a specific
/// value, but 30s is the threshold the TS SafetyMonitor uses and the
/// number the server's link-health checks are tuned to.
pub const DEFAULT_HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(30);

/// Spawn the watchdog. Checks once per `check_interval` (1s in production,
/// much shorter in tests). If `heartbeat_age() > timeout` and the e-stop
/// is not already latched, trigger a system-sourced e-stop and drop the
/// robot into Error state so subsequent commands are rejected.
///
/// Idempotent: once e-stopped, no further triggers until reset.
/// Returns the `JoinHandle` so tests can abort the task deterministically.
pub fn spawn_watchdog(
    app: AppState,
    timeout: Duration,
    check_interval: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(check_interval);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        info!(
            timeout_s = timeout.as_secs_f64(),
            interval_ms = check_interval.as_millis() as u64,
            "safety heartbeat watchdog started"
        );

        loop {
            tick.tick().await;

            // Skip entirely while e-stopped — reset clears the flag and the
            // next heartbeat rearms the check.
            if app.safety_state.is_triggered().await {
                continue;
            }

            // Grace period: no heartbeat ever received → do not trigger.
            let Some(age) = app.safety_state.heartbeat_age().await else {
                continue;
            };

            if age >= timeout {
                warn!(
                    age_s = age.as_secs_f64(),
                    timeout_s = timeout.as_secs_f64(),
                    "heartbeat timeout — triggering system e-stop"
                );
                app.safety_state
                    .trigger_estop(
                        EStopTrigger::System,
                        format!(
                            "Communication timeout: no server heartbeat for {}s",
                            age.as_secs()
                        ),
                    )
                    .await;
                app.safety_state.mark_server_disconnected().await;

                // Drop the robot into Error state so the command handler's
                // existing ROBOT_IN_ERROR check rejects subsequent commands
                // with 409, exactly like a manual /safety/estop call.
                {
                    let mut s = app.state.write().await;
                    s.status = RobotStatus::Error;
                    s.current_task_name =
                        Some("Safety: communication timeout".to_string());
                    s.updated_at = crate::util::time::iso8601_now();
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::embodiment::load_so101;
    use crate::clients::sidecar::SidecarClient;
    use crate::state::SharedState;
    use crate::telemetry::{parse_robot_type, Telemetry};
    use robot_agent_api::types::EStopStatus;

    fn test_app() -> AppState {
        let cfg = Config {
            port: 41243,
            robot_id: "so101-test".into(),
            robot_name: "Test".into(),
            robot_model: "SO-101".into(),
            robot_type: "so101".into(),
            robot_class: "lightweight".into(),
            robot_description: "test".into(),
            max_payload_kg: 0.5,
            server_url: "http://server:3001".into(),
            public_url: "http://pi:41243".into(),
            hardware_sidecar_url: "http://127.0.0.1:1".into(),
            vla_server_url: None,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        };
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        AppState::new(cfg, state, embodiment, sidecar, telemetry)
    }

    #[tokio::test]
    async fn heartbeat_age_is_none_before_any_heartbeat() {
        let app = test_app();
        assert!(app.safety_state.heartbeat_age().await.is_none());
    }

    #[tokio::test]
    async fn heartbeat_age_is_near_zero_after_record() {
        let app = test_app();
        app.safety_state.record_heartbeat().await;
        let age = app.safety_state.heartbeat_age().await.unwrap();
        assert!(age < Duration::from_millis(50), "age = {age:?}");
    }

    #[tokio::test]
    async fn watchdog_is_no_op_without_heartbeat() {
        let app = test_app();
        // Short timeout + fast tick — if the grace period isn't respected,
        // this would e-stop within 50ms.
        let handle = spawn_watchdog(
            app.clone(),
            Duration::from_millis(20),
            Duration::from_millis(5),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(!app.safety_state.is_triggered().await);
        assert_eq!(app.state.snapshot().await.status, RobotStatus::Online);
        handle.abort();
    }

    #[tokio::test]
    async fn watchdog_triggers_after_timeout() {
        let app = test_app();
        app.safety_state.record_heartbeat().await;
        let handle = spawn_watchdog(
            app.clone(),
            Duration::from_millis(50),  // very short for the test
            Duration::from_millis(10),
        );
        // Wait > timeout + at least one tick.
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(app.safety_state.is_triggered().await);
        let estop = app.safety_state.estop().await;
        assert_eq!(estop.status, EStopStatus::Triggered);
        assert_eq!(estop.triggered_by, Some(EStopTrigger::System));
        assert!(estop
            .reason
            .as_deref()
            .unwrap()
            .contains("Communication timeout"));
        assert_eq!(app.state.snapshot().await.status, RobotStatus::Error);
        handle.abort();
    }

    #[tokio::test]
    async fn watchdog_reaction_within_2_ticks_of_crossing_threshold() {
        let app = test_app();
        app.safety_state.record_heartbeat().await;

        let timeout = Duration::from_millis(100);
        let interval = Duration::from_millis(20);
        let handle = spawn_watchdog(app.clone(), timeout, interval);

        // Start measuring at the point where the heartbeat is fresh. We
        // expect a trigger no later than timeout + 2*interval after that.
        let start = std::time::Instant::now();
        loop {
            if app.safety_state.is_triggered().await {
                break;
            }
            if start.elapsed() > Duration::from_millis(500) {
                panic!("watchdog didn't trigger within 500ms");
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let elapsed = start.elapsed();
        // timeout is 100ms, interval is 20ms → strict upper bound ~140ms.
        assert!(
            elapsed <= timeout + 2 * interval + Duration::from_millis(50),
            "reaction took {elapsed:?}, max = {:?}",
            timeout + 2 * interval + Duration::from_millis(50)
        );
        handle.abort();
    }

    #[tokio::test]
    async fn watchdog_is_idempotent_once_triggered() {
        let app = test_app();
        app.safety_state
            .trigger_estop(EStopTrigger::Server, "prior trigger".into())
            .await;
        let handle = spawn_watchdog(
            app.clone(),
            Duration::from_millis(10),
            Duration::from_millis(5),
        );
        tokio::time::sleep(Duration::from_millis(60)).await;
        // Reason should still be the prior one, not overwritten.
        let estop = app.safety_state.estop().await;
        assert_eq!(estop.triggered_by, Some(EStopTrigger::Server));
        assert_eq!(estop.reason.as_deref(), Some("prior trigger"));
        handle.abort();
    }

    #[tokio::test]
    async fn fresh_heartbeat_resets_age_and_prevents_trigger() {
        let app = test_app();
        app.safety_state.record_heartbeat().await;
        let handle = spawn_watchdog(
            app.clone(),
            Duration::from_millis(80),
            Duration::from_millis(10),
        );
        // Heartbeat every 30ms — stays well under the 80ms timeout.
        for _ in 0..8 {
            tokio::time::sleep(Duration::from_millis(30)).await;
            app.safety_state.record_heartbeat().await;
        }
        assert!(!app.safety_state.is_triggered().await);
        handle.abort();
    }
}
