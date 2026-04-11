//! Handlers + worker for the server-pushed task queue.
//!
//!  - `POST   /api/v1/robots/:id/tasks`           — enqueue (202 / 503 / 400)
//!  - `GET    /api/v1/robots/:id/tasks`           — current queue + running task
//!  - `DELETE /api/v1/robots/:id/tasks/:task_id`  — cancel queued or running
//!
//! Behavior mirrors `robot-agent/src/robot/TaskQueue.ts` and the route
//! handlers in `rest-routes.ts:420-532`. The queue is FIFO with priority
//! sort (`critical > high > normal > low`), capped at 5.
//!
//! The TS daemon also POSTs task status updates back to the server
//! (`/api/processes/tasks/:id/status`); we omit that callback for now —
//! shadow testing only needs the handler shapes to match. If/when the
//! server's task lifecycle becomes load-bearing for the Rust port, the
//! worker is the place to add it.

use std::time::Duration;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::{
    PushedTask, RobotStatus, TaskAcceptedResponse, TaskCancelledResponse, TaskQueueResponse,
};
use serde::Serialize;
use tracing::{debug, info};

use super::AppState;
use crate::state::CancelResult;
use crate::util::time::iso8601_now;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    robot_status: Option<RobotStatus>,
}

fn err(
    status: StatusCode,
    code: &'static str,
    message: String,
) -> axum::response::Response {
    (
        status,
        Json(ErrorBody {
            code,
            message,
            robot_status: None,
        }),
    )
        .into_response()
}

fn err_with_status(
    status: StatusCode,
    code: &'static str,
    message: String,
    robot_status: RobotStatus,
) -> axum::response::Response {
    (
        status,
        Json(ErrorBody {
            code,
            message,
            robot_status: Some(robot_status),
        }),
    )
        .into_response()
}

fn not_found(requested: &str, actual: &str) -> axum::response::Response {
    err(
        StatusCode::NOT_FOUND,
        "ROBOT_NOT_FOUND",
        format!("Robot {requested} not found. This agent serves robot {actual}"),
    )
}

/// `POST /api/v1/robots/:id/tasks`
pub async fn post_task(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(task): Json<PushedTask>,
) -> Result<(StatusCode, Json<TaskAcceptedResponse>), axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }

    if task.id.is_empty() {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "INVALID_TASK",
            "Task id and actionType are required".to_string(),
        ));
    }

    let robot_status = app.state.read().await.status.clone();
    let task_id = task.id.clone();
    let accepted = app.tasks.try_accept(task, robot_status.clone()).await;

    if !accepted {
        return Err(err_with_status(
            StatusCode::SERVICE_UNAVAILABLE,
            "ROBOT_UNAVAILABLE",
            "Robot cannot accept tasks at this time".to_string(),
            robot_status,
        ));
    }

    let position = app.tasks.len().await as u32;
    info!(task_id = %task_id, position, "task accepted");
    Ok((
        StatusCode::ACCEPTED,
        Json(TaskAcceptedResponse {
            task_id,
            status: "accepted".to_string(),
            message: "Task queued for execution".to_string(),
            queue_position: position,
        }),
    ))
}

/// `GET /api/v1/robots/:id/tasks`
pub async fn get_tasks(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<TaskQueueResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let (items, current) = app.tasks.snapshot().await;
    Ok(Json(TaskQueueResponse {
        robot_id: app.config.robot_id.clone(),
        queue_length: items.len() as u32,
        tasks: items,
        current_task: current,
    }))
}

/// `DELETE /api/v1/robots/:id/tasks/:task_id`
pub async fn delete_task(
    State(app): State<AppState>,
    Path((id, task_id)): Path<(String, String)>,
) -> Result<Json<TaskCancelledResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    match app.tasks.cancel(&task_id).await {
        CancelResult::Cancelled => Ok(Json(TaskCancelledResponse {
            task_id,
            status: "cancelled".to_string(),
            message: "Task cancelled successfully".to_string(),
        })),
        CancelResult::NotFound => Err(err(
            StatusCode::NOT_FOUND,
            "TASK_NOT_FOUND",
            format!("Task {task_id} not found or already completed"),
        )),
    }
}

/// Background worker — drains the queue sequentially. Spawned once at
/// startup from `main.rs`. The TS version recurses; we use a simple loop
/// driven by a `Notify` so the worker stays asleep when the queue is empty.
///
/// Each task "execution" mirrors the in-memory simulation in
/// `CommandExecutor.ts`: we set `current_task_id` / `current_task_name` on
/// the shared state, wait briefly to model the action duration, and then
/// clear the slot. Real arm motion happens through the VLA loop, not here.
pub async fn run_worker(app: AppState) {
    let notify = app.tasks.notify_handle();
    info!("task queue worker started");
    loop {
        notify.notified().await;
        while let Some(task) = app.tasks.pop_for_execution().await {
            let task_id = task.id.clone();
            debug!(task_id = %task_id, instruction = %task.instruction, "executing task");

            {
                let mut s = app.state.write().await;
                s.current_task_id = Some(task_id.clone());
                s.current_task_name = Some(task.instruction.clone());
                s.updated_at = iso8601_now();
            }

            // Simulate the action. Wait actions get their durationMs honoured;
            // everything else returns "instantly" (50ms) like the TS in-memory
            // simulation.
            let duration = match task.action_type {
                robot_agent_api::types::TaskActionType::Wait => task
                    .action_config
                    .get("durationMs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(1_000),
                _ => 50,
            };
            tokio::time::sleep(Duration::from_millis(duration)).await;

            // If cancel() cleared the current slot under us, drop the task
            // silently — the cancellation already returned 200 to the caller.
            if app.tasks.current_is(&task_id).await {
                app.tasks.complete().await;
            }

            {
                let mut s = app.state.write().await;
                if s.current_task_id.as_deref() == Some(task_id.as_str()) {
                    s.current_task_id = None;
                    s.current_task_name = None;
                    s.updated_at = iso8601_now();
                }
            }
        }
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
        CommandPriority, PushedTask, RobotStatus, TaskActionType, TaskQueueResponse, TaskSource,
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

    fn server(app: AppState) -> TestServer {
        TestServer::new(build_router(app)).unwrap()
    }

    fn task_body(id: &str, priority: &str) -> serde_json::Value {
        json!({
            "id": id,
            "actionType": "wait",
            "actionConfig": { "durationMs": 1 },
            "instruction": format!("instr-{id}"),
            "priority": priority,
            "source": "manual"
        })
    }

    #[tokio::test]
    async fn post_task_returns_202_accepted() {
        let app = test_app();
        let s = server(app.clone());
        let r = s
            .post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("t1", "normal"))
            .await;
        r.assert_status(axum::http::StatusCode::ACCEPTED);
        let body: serde_json::Value = r.json();
        assert_eq!(body["taskId"], "t1");
        assert_eq!(body["status"], "accepted");
        assert_eq!(body["queuePosition"], 1);
    }

    #[tokio::test]
    async fn post_task_full_queue_returns_503() {
        let app = test_app();
        let s = server(app.clone());
        for i in 0..5 {
            s.post("/api/v1/robots/so101-test/tasks")
                .json(&task_body(&format!("t{i}"), "normal"))
                .await
                .assert_status(axum::http::StatusCode::ACCEPTED);
        }
        let r = s
            .post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("t5", "normal"))
            .await;
        r.assert_status(axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "ROBOT_UNAVAILABLE");
    }

    #[tokio::test]
    async fn post_task_missing_id_returns_400() {
        let app = test_app();
        let s = server(app);
        let r = s
            .post("/api/v1/robots/so101-test/tasks")
            .json(&json!({
                "id": "",
                "actionType": "wait",
                "actionConfig": {},
                "instruction": "x",
                "priority": "normal",
                "source": "manual"
            }))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "INVALID_TASK");
    }

    #[tokio::test]
    async fn post_task_when_robot_in_error_returns_503() {
        let app = test_app();
        {
            let mut w = app.state.write().await;
            w.status = RobotStatus::Error;
        }
        let s = server(app);
        let r = s
            .post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("t1", "normal"))
            .await;
        r.assert_status(axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let body: serde_json::Value = r.json();
        assert_eq!(body["robotStatus"], "error");
    }

    #[tokio::test]
    async fn get_tasks_returns_queue_and_current() {
        let app = test_app();
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("a", "normal"))
            .await
            .assert_status(axum::http::StatusCode::ACCEPTED);
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("b", "normal"))
            .await
            .assert_status(axum::http::StatusCode::ACCEPTED);

        let r = s.get("/api/v1/robots/so101-test/tasks").await;
        r.assert_status_ok();
        let body: TaskQueueResponse = r.json();
        assert_eq!(body.robot_id, "so101-test");
        assert_eq!(body.queue_length, 2);
        assert_eq!(body.tasks.len(), 2);
        assert_eq!(body.current_task, None);
    }

    #[tokio::test]
    async fn priority_sort_critical_first() {
        let app = test_app();
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("low", "low"))
            .await;
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("normal", "normal"))
            .await;
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("critical", "critical"))
            .await;
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("high", "high"))
            .await;

        let body: TaskQueueResponse =
            s.get("/api/v1/robots/so101-test/tasks").await.json();
        let ids: Vec<&str> = body.tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["critical", "high", "normal", "low"]);
    }

    #[tokio::test]
    async fn delete_queued_task_succeeds() {
        let app = test_app();
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/tasks")
            .json(&task_body("t1", "normal"))
            .await;
        let r = s.delete("/api/v1/robots/so101-test/tasks/t1").await;
        r.assert_status_ok();
        let body: serde_json::Value = r.json();
        assert_eq!(body["status"], "cancelled");
        assert_eq!(app.tasks.len().await, 0);
    }

    #[tokio::test]
    async fn delete_unknown_task_returns_404() {
        let s = server(test_app());
        let r = s.delete("/api/v1/robots/so101-test/tasks/nope").await;
        r.assert_status_not_found();
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "TASK_NOT_FOUND");
    }

    #[tokio::test]
    async fn wrong_robot_id_returns_404_on_all_endpoints() {
        let s = server(test_app());
        s.post("/api/v1/robots/wrong/tasks")
            .json(&task_body("t1", "normal"))
            .await
            .assert_status_not_found();
        s.get("/api/v1/robots/wrong/tasks")
            .await
            .assert_status_not_found();
        s.delete("/api/v1/robots/wrong/tasks/t1")
            .await
            .assert_status_not_found();
    }

    #[tokio::test]
    async fn worker_drains_queue_and_clears_current() {
        let app = test_app();

        // Drive the worker logic synchronously rather than spawning it —
        // tests that try to race against a real spawned worker get flaky.
        let task = PushedTask {
            id: "w1".into(),
            process_instance_id: None,
            step_instance_id: None,
            action_type: TaskActionType::Wait,
            action_config: Default::default(),
            instruction: "wait".into(),
            priority: CommandPriority::Normal,
            source: TaskSource::Manual,
        };
        app.tasks.try_accept(task, RobotStatus::Online).await;
        let popped = app.tasks.pop_for_execution().await.unwrap();
        assert_eq!(popped.id, "w1");
        assert!(app.tasks.current_is("w1").await);
        app.tasks.complete().await;
        assert!(!app.tasks.current_is("w1").await);
        let (queue, current) = app.tasks.snapshot().await;
        assert!(queue.is_empty());
        assert!(current.is_none());
    }

    #[tokio::test]
    async fn cancel_current_task_clears_slot() {
        let app = test_app();
        let task = PushedTask {
            id: "running".into(),
            process_instance_id: None,
            step_instance_id: None,
            action_type: TaskActionType::Wait,
            action_config: Default::default(),
            instruction: "wait".into(),
            priority: CommandPriority::Normal,
            source: TaskSource::Manual,
        };
        app.tasks.try_accept(task, RobotStatus::Online).await;
        app.tasks.pop_for_execution().await;
        assert!(app.tasks.current_is("running").await);

        let s = server(app.clone());
        let r = s
            .delete("/api/v1/robots/so101-test/tasks/running")
            .await;
        r.assert_status_ok();
        assert!(!app.tasks.current_is("running").await);
    }
}
