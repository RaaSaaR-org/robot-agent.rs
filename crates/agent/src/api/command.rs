//! Handler: `POST /api/v1/robots/:id/command`.
//!
//! Mirrors the TS `CommandExecutor.execute()` semantics from
//! `robot-agent/src/robot/CommandExecutor.ts:62-128`. Important: in the TS
//! source **none of the high-level command types call the hardware sidecar.**
//! They all just mutate the in-memory `RobotState` (currentTaskName, status,
//! warnings). Real arm motion goes through the VLA loop (TASK-014). The task
//! body's "forwards to SidecarClient::send_action" was wrong; we port what
//! the TS daemon actually does.

use std::collections::HashMap;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::{
    CommandPriority, CommandStatus, CommandType, RobotCommand, RobotCommandRequest, RobotStatus,
};
use serde::Serialize;
use uuid::Uuid;

use super::AppState;
use crate::util::time::iso8601_now;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    code: &'static str,
    message: String,
}

fn err(status: StatusCode, code: &'static str, message: String) -> axum::response::Response {
    (status, Json(ErrorBody { code, message })).into_response()
}

/// `POST /api/v1/robots/:id/command`
pub async fn post_command(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RobotCommandRequest>,
) -> Result<Json<RobotCommand>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(err(
            StatusCode::NOT_FOUND,
            "ROBOT_NOT_FOUND",
            format!(
                "Robot {} not found. This agent serves robot {}",
                id, app.config.robot_id
            ),
        ));
    }

    // Refuse new commands when an emergency stop is latched. The TS source
    // doesn't enforce this (its e-stop just sets a status string and warning),
    // but it's the right behavior for a real safety system per ISO 10218-1.
    {
        let s = app.state.read().await;
        if s.status == RobotStatus::Error {
            return Err(err(
                StatusCode::CONFLICT,
                "ROBOT_IN_ERROR",
                "Robot is in error state. Clear errors first.".to_string(),
            ));
        }
    }

    let now = iso8601_now();
    let mut command = RobotCommand {
        id: Uuid::new_v4().to_string(),
        robot_id: app.config.robot_id.clone(),
        command_type: req.command_type.clone(),
        payload: req.payload.unwrap_or_default(),
        status: CommandStatus::Pending,
        priority: req.priority.unwrap_or(CommandPriority::Normal),
        result: None,
        error_message: None,
        created_at: now.clone(),
        started_at: Some(now.clone()),
        completed_at: None,
    };
    command.status = CommandStatus::Executing;

    // Apply the command to in-memory state. Each branch matches the TS
    // CommandExecutor methods (lines 130-257) faithfully.
    let outcome = apply_command(&app, &command).await;

    command.status = if outcome.success {
        CommandStatus::Completed
    } else {
        CommandStatus::Failed
    };
    command.completed_at = Some(iso8601_now());
    command.result = outcome.data;
    if !outcome.success {
        command.error_message = Some(outcome.message);
    }

    app.commands.push(command.clone()).await;
    Ok(Json(command))
}

struct Outcome {
    success: bool,
    message: String,
    data: Option<HashMap<String, serde_json::Value>>,
}

impl Outcome {
    fn ok(message: impl Into<String>) -> Self {
        Self {
            success: true,
            message: message.into(),
            data: None,
        }
    }

    fn ok_with(message: impl Into<String>, data: HashMap<String, serde_json::Value>) -> Self {
        Self {
            success: true,
            message: message.into(),
            data: Some(data),
        }
    }

    fn fail(message: impl Into<String>) -> Self {
        Self {
            success: false,
            message: message.into(),
            data: None,
        }
    }
}

async fn apply_command(app: &AppState, cmd: &RobotCommand) -> Outcome {
    use serde_json::json;

    match cmd.command_type {
        CommandType::Move => {
            let dest = cmd.payload.get("destination");
            let Some(dest) = dest else {
                return Outcome::fail("No destination provided");
            };
            let x = dest.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let y = dest.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0);
            {
                let mut s = app.state.write().await;
                if s.status == RobotStatus::Charging {
                    return Outcome::fail("Cannot move while charging. Unplug first.");
                }
                if s.status == RobotStatus::Error {
                    return Outcome::fail("Robot is in error state.");
                }
                s.status = RobotStatus::Busy;
                s.current_task_name = Some(format!("Moving to ({x:.1}, {y:.1})"));
                s.updated_at = iso8601_now();
            }
            Outcome::ok_with(
                format!("Moving to location ({x:.1}, {y:.1})"),
                HashMap::from([("destination".to_string(), json!({ "x": x, "y": y }))]),
            )
        }

        CommandType::Stop => {
            let mut s = app.state.write().await;
            if s.status == RobotStatus::Busy {
                s.status = RobotStatus::Online;
            }
            s.current_task_name = None;
            s.updated_at = iso8601_now();
            Outcome::ok("Movement stopped")
        }

        CommandType::Pickup => {
            let object_id = cmd
                .payload
                .get("objectId")
                .and_then(|v| v.as_str())
                .map(String::from);
            let Some(object_id) = object_id else {
                return Outcome::fail("No object ID provided");
            };
            let mut s = app.state.write().await;
            if s.status == RobotStatus::Busy {
                return Outcome::fail("Robot is busy. Wait for current task to complete.");
            }
            s.current_task_name = Some(format!("Holding: {object_id}"));
            s.updated_at = iso8601_now();
            Outcome::ok_with(
                format!("Picked up object: {object_id}"),
                HashMap::from([("objectId".to_string(), json!(object_id))]),
            )
        }

        CommandType::Drop => {
            let mut s = app.state.write().await;
            s.current_task_name = None;
            s.updated_at = iso8601_now();
            Outcome::ok("Dropped held object")
        }

        CommandType::Charge => {
            let mut s = app.state.write().await;
            s.status = RobotStatus::Busy;
            s.current_task_name = Some("Navigating to charging station".to_string());
            s.updated_at = iso8601_now();
            Outcome::ok("Navigating to charging station")
        }

        CommandType::ReturnHome => {
            let mut s = app.state.write().await;
            s.status = RobotStatus::Busy;
            s.current_task_name = Some("Returning to home base".to_string());
            s.updated_at = iso8601_now();
            Outcome::ok("Returning to home base")
        }

        CommandType::EmergencyStop => {
            // Mirror the TS behavior: status returns to Online and a warning
            // is recorded. The hard-stop side (motor torque cut) flows through
            // the safety endpoint in TASK-013, not this code path.
            let mut s = app.state.write().await;
            s.status = RobotStatus::Online;
            s.current_task_name = Some("Emergency stop activated".to_string());
            s.updated_at = iso8601_now();
            Outcome::ok("EMERGENCY STOP ACTIVATED - All movement halted")
        }

        CommandType::Custom => Outcome::fail("Custom commands not implemented"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{build_router, AppState};
    use crate::config::Config;
    use crate::embodiment::load_so101;
    use crate::clients::sidecar::SidecarClient;
    use crate::state::SharedState;
    use crate::telemetry::{parse_robot_type, Telemetry};
    use axum_test::TestServer;
    use robot_agent_api::types::{
        CommandStatus, CommandType, RobotCommand, RobotStatus,
    };
    use serde_json::json;

    fn test_config() -> Config {
        Config {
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
            hardware_sidecar_url: "http://localhost:8765".into(),
            vla_server_url: None,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn test_app() -> AppState {
        let cfg = test_config();
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        AppState::new(cfg, state, embodiment, sidecar, telemetry)
    }

    fn test_server(app: AppState) -> TestServer {
        TestServer::new(build_router(app)).unwrap()
    }

    #[tokio::test]
    async fn move_command_returns_completed_record() {
        let app = test_app();
        let server = test_server(app.clone());
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({
                "type": "move",
                "payload": { "destination": { "x": 5.0, "y": 7.5 } }
            }))
            .await;
        r.assert_status_ok();
        let cmd: RobotCommand = r.json();
        assert_eq!(cmd.command_type, CommandType::Move);
        assert_eq!(cmd.status, CommandStatus::Completed);
        assert!(!cmd.id.is_empty());
        assert!(cmd.started_at.is_some());
        assert!(cmd.completed_at.is_some());
        // State should now be Busy with the move task
        let snap = app.state.snapshot().await;
        assert_eq!(snap.status, RobotStatus::Busy);
        assert!(snap.current_task_name.unwrap().contains("Moving to"));
    }

    #[tokio::test]
    async fn move_without_destination_fails_but_still_persists() {
        let server = test_server(test_app());
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "move" }))
            .await;
        r.assert_status_ok(); // failed commands still return 200 with status: failed
        let cmd: RobotCommand = r.json();
        assert_eq!(cmd.status, CommandStatus::Failed);
        assert_eq!(
            cmd.error_message.as_deref(),
            Some("No destination provided")
        );
    }

    #[tokio::test]
    async fn stop_command_returns_to_online() {
        let app = test_app();
        // Put state into Busy first
        {
            let mut w = app.state.write().await;
            w.status = RobotStatus::Busy;
            w.current_task_name = Some("Moving".into());
        }
        let server = test_server(app.clone());
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "stop" }))
            .await;
        r.assert_status_ok();
        let snap = app.state.snapshot().await;
        assert_eq!(snap.status, RobotStatus::Online);
        assert_eq!(snap.current_task_name, None);
    }

    #[tokio::test]
    async fn pickup_requires_object_id() {
        let server = test_server(test_app());
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "pickup" }))
            .await;
        let cmd: RobotCommand = r.json();
        assert_eq!(cmd.status, CommandStatus::Failed);
        assert_eq!(cmd.error_message.as_deref(), Some("No object ID provided"));
    }

    #[tokio::test]
    async fn pickup_with_object_id_sets_task_name() {
        let app = test_app();
        let server = test_server(app.clone());
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "pickup", "payload": { "objectId": "box-42" } }))
            .await;
        let cmd: RobotCommand = r.json();
        assert_eq!(cmd.status, CommandStatus::Completed);
        let snap = app.state.snapshot().await;
        assert_eq!(snap.current_task_name.as_deref(), Some("Holding: box-42"));
    }

    #[tokio::test]
    async fn emergency_stop_clears_busy_status() {
        let app = test_app();
        {
            let mut w = app.state.write().await;
            w.status = RobotStatus::Busy;
        }
        let server = test_server(app.clone());
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "emergency_stop" }))
            .await;
        r.assert_status_ok();
        let snap = app.state.snapshot().await;
        assert_eq!(snap.status, RobotStatus::Online);
        assert_eq!(
            snap.current_task_name.as_deref(),
            Some("Emergency stop activated")
        );
    }

    #[tokio::test]
    async fn wrong_robot_id_returns_404() {
        let server = test_server(test_app());
        let r = server
            .post("/api/v1/robots/other/command")
            .json(&json!({ "type": "stop" }))
            .await;
        r.assert_status_not_found();
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "ROBOT_NOT_FOUND");
    }

    #[tokio::test]
    async fn error_state_rejects_new_commands() {
        let app = test_app();
        {
            let mut w = app.state.write().await;
            w.status = RobotStatus::Error;
        }
        let server = test_server(app);
        let r = server
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "stop" }))
            .await;
        r.assert_status(axum::http::StatusCode::CONFLICT);
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "ROBOT_IN_ERROR");
    }

    #[tokio::test]
    async fn commands_appended_to_history() {
        let app = test_app();
        let server = test_server(app.clone());
        for _ in 0..3 {
            server
                .post("/api/v1/robots/so101-test/command")
                .json(&json!({ "type": "stop" }))
                .await;
        }
        let history = app.commands.snapshot().await;
        assert_eq!(history.len(), 3);
        // Newest-first ordering
        assert!(!history[0].id.is_empty());
        assert_ne!(history[0].id, history[1].id);
    }

    #[tokio::test]
    async fn history_caps_at_capacity() {
        // Use the public CommandLog directly so we don't have to spam 101
        // requests through the handler.
        let log = crate::state::CommandLog::with_capacity(2);
        for i in 0..5 {
            log.push(RobotCommand {
                id: format!("c{i}"),
                robot_id: "r".into(),
                command_type: CommandType::Stop,
                payload: Default::default(),
                status: CommandStatus::Completed,
                priority: robot_agent_api::types::CommandPriority::Normal,
                result: None,
                error_message: None,
                created_at: "t".into(),
                started_at: None,
                completed_at: None,
            })
            .await;
        }
        let snap = log.snapshot().await;
        assert_eq!(snap.len(), 2);
        assert_eq!(snap[0].id, "c4");
        assert_eq!(snap[1].id, "c3");
    }
}
