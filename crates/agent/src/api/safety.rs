//! Safety endpoint handlers (per ISO 10218-1, ISO/TS 15066, MR Annex III).
//!
//!  - `GET    /api/v1/robots/:id/safety`              — full SafetyStatus
//!  - `GET    /api/v1/robots/:id/safety/estop`        — current EStopState
//!  - `POST   /api/v1/robots/:id/safety/estop`        — trigger e-stop
//!  - `POST   /api/v1/robots/:id/safety/estop/reset`  — clear e-stop
//!  - `POST   /api/v1/robots/:id/safety/heartbeat`    — server liveness ping
//!
//! Wire shapes match `robot-agent/src/api/rest-routes.ts:539-707` — every
//! response top-level `robot_id` plus the flattened sub-state. The watchdog
//! that triggers e-stop on missing heartbeats lives in `crate::safety`
//! (TASK-018), separate from these handlers.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::{
    EStopState, EStopTrigger, RobotStatus, SafetyHeartbeatResponse, SafetyStatus,
};
use serde::{Deserialize, Serialize};
use tracing::warn;

use super::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorBody {
    code: &'static str,
    message: String,
}

fn err(status: StatusCode, code: &'static str, message: String) -> axum::response::Response {
    (status, Json(ErrorBody { code, message })).into_response()
}

fn not_found(requested: &str, actual: &str) -> axum::response::Response {
    err(
        StatusCode::NOT_FOUND,
        "ROBOT_NOT_FOUND",
        format!("Robot {requested} not found. This agent serves robot {actual}"),
    )
}

// ---- response shapes ------------------------------------------------------
//
// The TS handlers spread the inner state into the top-level object
// (`{robotId, ...estopState}`). We replicate that with `#[serde(flatten)]`
// over the existing DTOs from `robot_agent_api::types` so we don't have to
// re-declare every field here.

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyResponse {
    robot_id: String,
    #[serde(flatten)]
    inner: SafetyStatus,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EStopResponse {
    robot_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(flatten)]
    inner: EStopState,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct EStopRequestBody {
    reason: Option<String>,
    triggered_by: Option<String>,
}

// ---- handlers --------------------------------------------------------------

/// `GET /api/v1/robots/:id/safety`
pub async fn get_safety(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SafetyResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    Ok(Json(SafetyResponse {
        robot_id: app.config.robot_id.clone(),
        inner: app.safety_state.snapshot(&app.embodiment).await,
    }))
}

/// `GET /api/v1/robots/:id/safety/estop`
pub async fn get_estop(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<EStopResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    Ok(Json(EStopResponse {
        robot_id: app.config.robot_id.clone(),
        message: None,
        inner: app.safety_state.estop().await,
    }))
}

/// `POST /api/v1/robots/:id/safety/estop`
///
/// **Fast path**: must return within milliseconds even if the sidecar is
/// unreachable. The truth of "stopped" is the local state flag — we update
/// it synchronously, then fire-and-forget a sidecar nudge so the Python
/// process can react too. The handler does NOT await the sidecar call.
pub async fn post_estop(
    State(app): State<AppState>,
    Path(id): Path<String>,
    body: Option<Json<EStopRequestBody>>,
) -> Result<Json<EStopResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }

    let body = body.map(|Json(b)| b).unwrap_or_default();
    let triggered_by = parse_trigger(body.triggered_by.as_deref()).unwrap_or(EStopTrigger::Remote);
    let reason = body
        .reason
        .unwrap_or_else(|| "Remote E-stop triggered".to_string());

    let estop = app.safety_state.trigger_estop(triggered_by, reason).await;

    // Drop the robot into Error state so subsequent commands are rejected
    // by the command handler (which already enforces ROBOT_IN_ERROR → 409).
    {
        let mut s = app.state.write().await;
        s.status = RobotStatus::Error;
        s.current_task_name = Some("Emergency stop".to_string());
        s.updated_at = crate::util::time::iso8601_now();
    }

    // Server heartbeat is implicit on receiving any safety call (matches TS
    // line 593).
    app.safety_state.record_heartbeat().await;

    // Fire-and-forget sidecar nudge — empty action body is a no-op as far
    // as motion goes, but it tells the Python side we're alive. We tolerate
    // any error or hang; the local flag is the truth.
    let sidecar = app.sidecar.clone();
    tokio::spawn(async move {
        let empty: std::collections::HashMap<String, f64> = Default::default();
        if let Err(e) = sidecar.send_action(&empty).await {
            warn!(error = %e, "sidecar e-stop nudge failed (state still latched locally)");
        }
    });

    warn!("EMERGENCY STOP triggered");
    Ok(Json(EStopResponse {
        robot_id: app.config.robot_id.clone(),
        message: Some("Emergency stop triggered".to_string()),
        inner: estop,
    }))
}

/// `POST /api/v1/robots/:id/safety/estop/reset`
pub async fn post_estop_reset(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<EStopResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    app.safety_state.record_heartbeat().await;

    let Some(estop) = app.safety_state.reset_estop().await else {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "ESTOP_RESET_FAILED",
            "Cannot reset E-stop - safety conditions not met".to_string(),
        ));
    };

    // Bring the robot back online so the next command is accepted.
    {
        let mut s = app.state.write().await;
        if s.status == RobotStatus::Error {
            s.status = RobotStatus::Online;
        }
        s.current_task_name = None;
        s.updated_at = crate::util::time::iso8601_now();
    }

    Ok(Json(EStopResponse {
        robot_id: app.config.robot_id.clone(),
        message: Some("E-stop reset successfully".to_string()),
        inner: estop,
    }))
}

/// `POST /api/v1/robots/:id/safety/heartbeat`
pub async fn post_heartbeat(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SafetyHeartbeatResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let timestamp = app.safety_state.record_heartbeat().await;
    Ok(Json(SafetyHeartbeatResponse {
        robot_id: app.config.robot_id.clone(),
        message: "Heartbeat received".to_string(),
        timestamp,
    }))
}

fn parse_trigger(s: Option<&str>) -> Option<EStopTrigger> {
    match s? {
        "local" => Some(EStopTrigger::Local),
        "remote" => Some(EStopTrigger::Remote),
        "server" => Some(EStopTrigger::Server),
        "zone" => Some(EStopTrigger::Zone),
        "system" => Some(EStopTrigger::System),
        _ => None,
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
    use robot_agent_api::types::{EStopStatus, RobotStatus};
    use serde_json::json;

    fn test_config(sidecar_url: String) -> Config {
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
            hardware_sidecar_url: sidecar_url,
            vla_server_url: None,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn test_app_with_sidecar(sidecar_url: String) -> AppState {
        let cfg = test_config(sidecar_url);
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        AppState::new(cfg, state, embodiment, sidecar, telemetry)
    }

    fn test_app() -> AppState {
        test_app_with_sidecar("http://localhost:65535".into())
    }

    fn server(app: AppState) -> TestServer {
        TestServer::new(build_router(app)).unwrap()
    }

    #[tokio::test]
    async fn get_safety_returns_armed_initial_state() {
        let s = server(test_app());
        let r = s.get("/api/v1/robots/so101-test/safety").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["estop"]["status"], "armed");
        assert_eq!(v["operatingMode"], "automatic");
        assert_eq!(v["serverConnected"], false);
        assert_eq!(v["systemHealthy"], true);
        // so101.yaml safety constants
        assert_eq!(v["activeSpeedLimit"], 0.5);
        assert_eq!(v["activeForceLimit"], 50.0);
    }

    #[tokio::test]
    async fn get_safety_estop_returns_armed() {
        let s = server(test_app());
        let r = s.get("/api/v1/robots/so101-test/safety/estop").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["status"], "armed");
        assert_eq!(v["stopCategory"], 1);
    }

    #[tokio::test]
    async fn post_heartbeat_records_timestamp_and_marks_connected() {
        let app = test_app();
        let s = server(app.clone());
        let r = s
            .post("/api/v1/robots/so101-test/safety/heartbeat")
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["message"], "Heartbeat received");
        assert!(v["timestamp"].is_string());

        // serverConnected should now be true
        let safety: serde_json::Value =
            s.get("/api/v1/robots/so101-test/safety").await.json();
        assert_eq!(safety["serverConnected"], true);
        assert!(safety["lastServerHeartbeat"].is_string());
    }

    #[tokio::test]
    async fn post_estop_triggers_and_drops_robot_into_error() {
        let app = test_app();
        let s = server(app.clone());
        let r = s
            .post("/api/v1/robots/so101-test/safety/estop")
            .json(&json!({ "reason": "test trigger", "triggeredBy": "remote" }))
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["status"], "triggered");
        assert_eq!(v["triggeredBy"], "remote");
        assert_eq!(v["reason"], "test trigger");
        assert_eq!(v["requiresManualReset"], true);
        assert_eq!(v["message"], "Emergency stop triggered");

        let snap = app.state.snapshot().await;
        assert_eq!(snap.status, RobotStatus::Error);
    }

    #[tokio::test]
    async fn post_estop_with_no_body_uses_defaults() {
        let app = test_app();
        let s = server(app.clone());
        let r = s.post("/api/v1/robots/so101-test/safety/estop").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["status"], "triggered");
        assert_eq!(v["triggeredBy"], "remote"); // default
        assert_eq!(v["reason"], "Remote E-stop triggered");
    }

    #[tokio::test]
    async fn post_estop_blocks_subsequent_commands() {
        let app = test_app();
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/safety/estop").await;
        // Now try to send a command — TASK-010 enforces ROBOT_IN_ERROR.
        let r = s
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "stop" }))
            .await;
        r.assert_status(axum::http::StatusCode::CONFLICT);
        let v: serde_json::Value = r.json();
        assert_eq!(v["code"], "ROBOT_IN_ERROR");
    }

    #[tokio::test]
    async fn post_estop_reset_clears_flag_and_returns_online() {
        let app = test_app();
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/safety/estop").await;
        assert_eq!(app.state.snapshot().await.status, RobotStatus::Error);

        let r = s
            .post("/api/v1/robots/so101-test/safety/estop/reset")
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["status"], "armed");
        assert_eq!(v["message"], "E-stop reset successfully");
        assert_eq!(app.state.snapshot().await.status, RobotStatus::Online);

        // Subsequent commands should work again.
        let r = s
            .post("/api/v1/robots/so101-test/command")
            .json(&json!({ "type": "stop" }))
            .await;
        r.assert_status_ok();
    }

    #[tokio::test]
    async fn estop_handler_returns_fast_even_when_sidecar_hangs() {
        // Point the sidecar client at a port nothing listens on so the
        // fire-and-forget /action call hangs/errors. Handler must still
        // return well under the 5s sidecar timeout.
        let app = test_app_with_sidecar("http://127.0.0.1:1".into());
        let s = server(app);
        let start = std::time::Instant::now();
        let r = s.post("/api/v1/robots/so101-test/safety/estop").await;
        let elapsed = start.elapsed();
        r.assert_status_ok();
        assert!(
            elapsed < std::time::Duration::from_millis(500),
            "e-stop handler took {elapsed:?}, must be <500ms"
        );
    }

    #[tokio::test]
    async fn safety_endpoints_404_for_wrong_robot_id() {
        let s = server(test_app());
        s.get("/api/v1/robots/wrong/safety")
            .await
            .assert_status_not_found();
        s.post("/api/v1/robots/wrong/safety/heartbeat")
            .await
            .assert_status_not_found();
        s.post("/api/v1/robots/wrong/safety/estop")
            .await
            .assert_status_not_found();
        s.post("/api/v1/robots/wrong/safety/estop/reset")
            .await
            .assert_status_not_found();
    }

    #[tokio::test]
    async fn estop_status_uses_camel_case_keys_on_wire() {
        let s = server(test_app());
        let r = s
            .post("/api/v1/robots/so101-test/safety/estop")
            .json(&json!({ "triggeredBy": "server" }))
            .await;
        let v: serde_json::Value = r.json();
        // Spread fields show up at the top level alongside robotId/message.
        assert!(v["robotId"].is_string());
        assert!(v["message"].is_string());
        assert!(v["triggeredAt"].is_string());
        assert_eq!(v["triggeredBy"], "server");
        assert!(v["requiresManualReset"].is_boolean());
    }

    #[tokio::test]
    async fn estop_assertion_eq_status_enum() {
        let app = test_app();
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/safety/estop").await;
        let estop = app.safety_state.estop().await;
        assert_eq!(estop.status, EStopStatus::Triggered);
    }
}
