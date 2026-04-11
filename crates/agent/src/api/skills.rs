//! Handler: `POST /api/v1/robots/:id/skills/execute` (+ `/skills/abort`).
//!
//! The server's `SkillExecutionService` (see `server/src/services/
//! SkillExecutionService.ts:586`) POSTs to this endpoint with
//! `{skillId, skillName, skillVersion, parameters, timeout,
//! linkedModelVersionId, artifactUri}` and treats the response as success
//! when `status === "completed"` (or `"success"`).
//!
//! **Current implementation is a stub**: we accept the request, reject
//! missing `skillId` with 400, and return a `completed` response with
//! `output.stub = true`. The full closed-loop VLA execution (observe →
//! /predict → execute → repeat) that the TS `SkillExecutor` does is the
//! job of TASK-014 (VLA proxy) + a future closed-loop runner task — we
//! can't run it until the VLA client is wired up. The stub is wire-
//! compatible so the server's skill-dispatch machinery doesn't break.
//!
//! The task body also mentions `/conditions/check`. **That endpoint does
//! not exist in the TS source** (rest-routes.ts defines no such handler
//! and the server's SkillExecutionService never calls one). Skipped.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::{SkillExecuteOutput, SkillExecuteRequest, SkillExecuteResponse};
use serde::Serialize;
use tracing::info;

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

/// `POST /api/v1/robots/:id/skills/execute`
pub async fn post_execute(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<SkillExecuteRequest>,
) -> Result<Json<SkillExecuteResponse>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }

    let Some(skill_id) = req.skill_id.clone() else {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "INVALID_SKILL",
            "skillId is required".to_string(),
        ));
    };

    info!(
        skill_id = %skill_id,
        skill_name = ?req.skill_name,
        linked_model = ?req.linked_model_version_id,
        "skills/execute accepted (stub — closed-loop VLA pending TASK-014)"
    );

    Ok(Json(SkillExecuteResponse {
        status: "completed".to_string(),
        output: SkillExecuteOutput {
            stub: true,
            skill_id,
            skill_name: req.skill_name,
            linked_model_version_id: req.linked_model_version_id,
            message:
                "Skill accepted (stub — closed-loop VLA execution pending TASK-014)"
                    .to_string(),
        },
    }))
}

/// `POST /api/v1/robots/:id/skills/abort`
///
/// There's no closed-loop runner yet, so there's never an active execution
/// to cancel. Mirrors the TS behavior when no executor is registered:
/// return 404 with an `error` field. When TASK-014's runner lands, this
/// handler will look up the skillId in an abort registry and SIGINT it.
pub async fn post_abort(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<AbortRequest>,
) -> Result<StatusCode, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let Some(skill_id) = body.skill_id else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "skillId is required" })),
        )
            .into_response());
    };
    Err((
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({
            "error": format!("No active execution for skill {skill_id}")
        })),
    )
        .into_response())
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AbortRequest {
    pub skill_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::super::{build_router, AppState};
    use crate::config::Config;
    use crate::embodiment::load_so101;
    use crate::hardware::HardwareClient;
    use crate::state::SharedState;
    use crate::telemetry::{parse_robot_type, Telemetry};
    use axum_test::TestServer;
    use robot_agent_api::types::SkillExecuteResponse;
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

    fn test_server() -> TestServer {
        let cfg = test_config();
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let hardware = HardwareClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        let app = AppState::new(cfg, state, embodiment, hardware, telemetry);
        TestServer::new(build_router(app)).unwrap()
    }

    #[tokio::test]
    async fn execute_returns_completed_stub() {
        let s = test_server();
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({
                "skillId": "pick-red-cube",
                "skillName": "Pick Red Cube",
                "skillVersion": "1.0",
                "parameters": { "target": "red_cube" },
                "timeout": 60,
                "linkedModelVersionId": "mv-42",
                "artifactUri": "s3://bucket/model"
            }))
            .await;
        r.assert_status_ok();
        let body: SkillExecuteResponse = r.json();
        assert_eq!(body.status, "completed");
        assert!(body.output.stub);
        assert_eq!(body.output.skill_id, "pick-red-cube");
        assert_eq!(body.output.skill_name.as_deref(), Some("Pick Red Cube"));
        assert_eq!(body.output.linked_model_version_id.as_deref(), Some("mv-42"));
    }

    #[tokio::test]
    async fn execute_missing_skill_id_returns_400() {
        let s = test_server();
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({ "skillName": "nameless" }))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "INVALID_SKILL");
    }

    #[tokio::test]
    async fn execute_wrong_robot_id_returns_404() {
        let s = test_server();
        let r = s
            .post("/api/v1/robots/wrong/skills/execute")
            .json(&json!({ "skillId": "x" }))
            .await;
        r.assert_status_not_found();
    }

    #[tokio::test]
    async fn execute_response_uses_camel_case_keys() {
        let s = test_server();
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({
                "skillId": "s",
                "skillName": "n",
                "linkedModelVersionId": "mv"
            }))
            .await;
        let v: serde_json::Value = r.json();
        assert_eq!(v["status"], "completed");
        assert_eq!(v["output"]["stub"], true);
        assert_eq!(v["output"]["skillId"], "s");
        assert_eq!(v["output"]["skillName"], "n");
        assert_eq!(v["output"]["linkedModelVersionId"], "mv");
    }

    #[tokio::test]
    async fn abort_with_unknown_skill_id_returns_404() {
        let s = test_server();
        let r = s
            .post("/api/v1/robots/so101-test/skills/abort")
            .json(&json!({ "skillId": "nothing-to-abort" }))
            .await;
        r.assert_status_not_found();
        let body: serde_json::Value = r.json();
        assert!(body["error"]
            .as_str()
            .unwrap()
            .contains("No active execution"));
    }

    #[tokio::test]
    async fn abort_missing_skill_id_returns_400() {
        let s = test_server();
        let r = s
            .post("/api/v1/robots/so101-test/skills/abort")
            .json(&json!({}))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
    }
}
