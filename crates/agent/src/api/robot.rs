//! Read-only handlers: `GET /api/v1/robots/:id` and
//! `GET /api/v1/robots/:id/telemetry`.
//!
//! Both validate `:id` against `config.robot_id` (the daemon manages
//! exactly one robot) and return a 404 with the same `ROBOT_NOT_FOUND`
//! error body the TS implementation uses
//! (`robot-agent/src/api/rest-routes.ts:79-84`).

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::{Robot, RobotTelemetry};
use serde::Serialize;

use super::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NotFoundError {
    code: &'static str,
    message: String,
}

fn not_found(requested: &str, actual: &str) -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Json(NotFoundError {
            code: "ROBOT_NOT_FOUND",
            message: format!(
                "Robot {requested} not found. This agent serves robot {actual}"
            ),
        }),
    )
}

/// `GET /api/v1/robots/:id`
pub async fn get_robot(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Robot>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id).into_response());
    }
    Ok(Json(app.state.snapshot().await))
}

/// `GET /api/v1/robots/:id/telemetry`
pub async fn get_telemetry(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<RobotTelemetry>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id).into_response());
    }
    let mut snap = app.telemetry.snapshot();
    snap.joint_states = app.joint_readings.snapshot().await;
    Ok(Json(snap))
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
    use robot_agent_api::types::{Robot, RobotTelemetry, RobotStatus};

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
            initial_x: 1.5,
            initial_y: 2.5,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn test_server() -> TestServer {
        let cfg = test_config();
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        let app_state = AppState::new(cfg, state, embodiment, sidecar, telemetry);
        TestServer::new(build_router(app_state)).unwrap()
    }

    #[tokio::test]
    async fn get_robot_returns_snapshot() {
        let server = test_server();
        let r = server.get("/api/v1/robots/so101-test").await;
        r.assert_status_ok();
        let robot: Robot = r.json();
        assert_eq!(robot.id, "so101-test");
        assert_eq!(robot.model, "SO-101");
        assert_eq!(robot.status, RobotStatus::Online);
        assert!((robot.location.x - 1.5).abs() < 1e-9);
    }

    #[tokio::test]
    async fn get_robot_wrong_id_returns_404() {
        let server = test_server();
        let r = server.get("/api/v1/robots/other-robot").await;
        r.assert_status_not_found();
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "ROBOT_NOT_FOUND");
        assert!(body["message"].as_str().unwrap().contains("other-robot"));
        assert!(body["message"].as_str().unwrap().contains("so101-test"));
    }

    #[tokio::test]
    async fn get_telemetry_returns_metrics() {
        let server = test_server();
        let r = server.get("/api/v1/robots/so101-test/telemetry").await;
        r.assert_status_ok();
        let t: RobotTelemetry = r.json();
        assert_eq!(t.robot_id, "so101-test");
        assert!(t.memory_usage >= 0.0 && t.memory_usage <= 100.0);
        assert!(t.cpu_usage >= 0.0);
        assert!(!t.timestamp.is_empty());
    }

    #[tokio::test]
    async fn get_telemetry_wrong_id_returns_404() {
        let server = test_server();
        let r = server.get("/api/v1/robots/wrong/telemetry").await;
        r.assert_status_not_found();
    }

    #[tokio::test]
    async fn telemetry_uses_camel_case_keys() {
        let server = test_server();
        let r = server.get("/api/v1/robots/so101-test/telemetry").await;
        let v: serde_json::Value = r.json();
        assert!(v["robotId"].is_string());
        assert!(v["cpuUsage"].is_number());
        assert!(v["memoryUsage"].is_number());
    }
}
