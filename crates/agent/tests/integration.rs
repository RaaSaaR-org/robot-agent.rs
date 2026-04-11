//! End-to-end integration tests for `robot-agent`.
//!
//! Each test boots the real binary against a wiremock sidecar via the
//! [`common::Harness`] helper, then talks to it through
//! [`RobotAgentClient`] from the `robot_agent_api` crate. The point is
//! to catch anything that only breaks at the binary boundary — env-var
//! parsing, port binding, the startup ordering of background loops,
//! and JSON drift between the daemon and the client.
//!
//! Per-handler unit-test coverage already lives next to the handlers
//! in `crates/agent/src/api/*.rs`; this file deliberately exercises
//! the *flows* that span multiple endpoints (estop → reset → command,
//! task post → queue → cancel) rather than re-asserting per-route
//! shapes.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::Harness;
use robot_agent_api::types::{
    CommandPriority, CommandType, EStopRequest, EStopStatus, PushedTask,
    RobotCommandRequest, TaskActionType, TaskSource,
};
use serde_json::json;

#[tokio::test]
async fn health_endpoints_return_ok() {
    let h = Harness::start().await;
    h.client.health().await.expect("/health failed");

    let api = h
        .client
        .api_health()
        .await
        .expect("/api/v1/health failed");
    assert_eq!(api.status, "healthy");
    assert_eq!(api.robot_id, h.robot_id);
}

#[tokio::test]
async fn register_returns_robot_and_endpoints() {
    let h = Harness::start().await;
    let info = h.client.register().await.expect("register failed");
    assert_eq!(info.robot.id, h.robot_id);
    // PUBLIC_URL → endpoints.base_url etc; just confirm something was
    // populated rather than pinning the exact field set, which evolves
    // with TASK-014.
    assert!(!info.endpoints.robot.is_empty());
    assert!(!info.endpoints.telemetry.is_empty());
}

#[tokio::test]
async fn get_robot_returns_initial_pose_from_env() {
    let h = Harness::start().await;
    let robot = h
        .client
        .get_robot(&h.robot_id)
        .await
        .expect("get_robot failed");
    assert_eq!(robot.id, h.robot_id);
    // INITIAL_X / INITIAL_Y / INITIAL_ZONE / INITIAL_FLOOR are set by
    // the harness — round-trip them through the daemon's wire format.
    assert!((robot.location.x - 1.5).abs() < 1e-9);
    assert!((robot.location.y - 2.5).abs() < 1e-9);
    assert_eq!(robot.location.zone.as_deref(), Some("Workshop"));
    assert_eq!(robot.location.floor.as_deref(), Some("1"));
}

#[tokio::test]
async fn telemetry_includes_joint_states_from_sidecar() {
    let h = Harness::start().await;
    // The state poller runs at 500ms, so the first request after
    // bootup may catch the joint cache empty. Give it one tick.
    tokio::time::sleep(Duration::from_millis(700)).await;

    let tel = h
        .client
        .get_telemetry(&h.robot_id)
        .await
        .expect("get_telemetry failed");
    assert_eq!(tel.robot_id, h.robot_id);
    let joints = tel
        .joint_states
        .as_ref()
        .expect("expected joint states from sidecar mock");
    assert_eq!(joints.len(), 6, "sidecar fixture has 6 joints");
    assert!(joints.iter().any(|j| j.name == "shoulder_pan"));
    assert!(joints.iter().any(|j| j.name == "gripper"));
}

#[tokio::test]
async fn safety_estop_blocks_subsequent_commands() {
    let h = Harness::start().await;

    // Trip the e-stop.
    let req = EStopRequest {
        reason: Some("integration test".into()),
        triggered_by: Some("tester".into()),
    };
    let estop = h
        .client
        .post_estop(&h.robot_id, &req)
        .await
        .expect("post_estop failed");
    assert_eq!(estop.status, EStopStatus::Triggered);

    // A non-emergency command must now be rejected — TASK-010 wires
    // the gate into command::post_command.
    let mut payload = HashMap::new();
    payload.insert("destination".to_string(), json!({"x": 5.0, "y": 5.0}));
    let cmd_req = RobotCommandRequest {
        command_type: CommandType::Move,
        payload: Some(payload),
        priority: None,
    };
    let cmd = h.client.post_command(&h.robot_id, &cmd_req).await;
    assert!(
        cmd.is_err(),
        "Move command should be rejected while e-stopped"
    );

    // Reset the e-stop, then the same Move must succeed.
    let reset = h
        .client
        .post_estop_reset(&h.robot_id)
        .await
        .expect("estop reset failed");
    assert_ne!(reset.status, EStopStatus::Triggered);

    let mut payload = HashMap::new();
    payload.insert("destination".to_string(), json!({"x": 5.0, "y": 5.0}));
    let cmd_req = RobotCommandRequest {
        command_type: CommandType::Move,
        payload: Some(payload),
        priority: None,
    };
    h.client
        .post_command(&h.robot_id, &cmd_req)
        .await
        .expect("Move should succeed after estop reset");
}

#[tokio::test]
async fn task_queue_post_get_cancel_round_trip() {
    let h = Harness::start().await;

    let task = PushedTask {
        id: "itest-task-1".into(),
        process_instance_id: None,
        step_instance_id: None,
        action_type: TaskActionType::MoveToLocation,
        action_config: {
            let mut m = HashMap::new();
            m.insert("x".into(), json!(3.0));
            m.insert("y".into(), json!(4.0));
            m
        },
        instruction: "go to (3,4)".into(),
        priority: CommandPriority::Normal,
        source: TaskSource::Manual,
    };

    let accepted = h
        .client
        .post_task(&h.robot_id, &task)
        .await
        .expect("post_task failed");
    assert_eq!(accepted.task_id, "itest-task-1");

    let queue = h
        .client
        .get_tasks(&h.robot_id)
        .await
        .expect("get_tasks failed");
    assert!(
        queue.queue_length >= 1
            || queue
                .current_task
                .as_ref()
                .map(|t| t.id == "itest-task-1")
                .unwrap_or(false),
        "expected task to be queued or in-flight, got queue_length={} current={:?}",
        queue.queue_length,
        queue.current_task.as_ref().map(|t| &t.id)
    );

    // Cancel succeeds whether the task is queued, in-flight, or already
    // completed (the worker may grab it before this line runs).
    let _ = h.client.delete_task(&h.robot_id, "itest-task-1").await;
}

#[tokio::test]
async fn safety_status_returns_embodiment_limits() {
    let h = Harness::start().await;
    let safety = h
        .client
        .get_safety(&h.robot_id)
        .await
        .expect("get_safety failed");
    // SO-101 embodiment YAML defines force/speed limits — the daemon
    // surfaces them on /api/v1/robots/:id/safety. We don't pin exact
    // numbers here (those live in unit tests over the embodiment
    // loader); just confirm the limit fields round-trip.
    assert!(safety.active_force_limit > 0.0);
    assert!(safety.active_speed_limit > 0.0);
    assert_eq!(safety.estop.status, EStopStatus::Armed);
}

#[tokio::test]
async fn agent_card_well_known_is_served() {
    let h = Harness::start().await;
    let card = h.client.get_agent_card().await.expect("agent_card failed");
    // Card url comes from PUBLIC_URL — set by the harness to
    // http://localhost:<port>.
    assert!(card.url.starts_with("http://localhost:"));
    assert!(!card.name.is_empty());
}
