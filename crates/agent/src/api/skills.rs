//! Handler: `POST /api/v1/robots/:id/skills/execute`.
//!
//! The server's `SkillExecutionService` (see `server/src/services/
//! SkillExecutionService.ts:586`) POSTs to this endpoint with
//! `{skillId, skillName, skillVersion, parameters, timeout,
//! linkedModelVersionId, artifactUri}` and treats the response as success
//! when `status === "completed"` (or `"success"`).
//!
//! This handler wires the request to the in-process
//! [`crate::skills::registry::SkillRegistry`] and blocks until the
//! closed-loop runner returns a terminal status. That means long-running
//! skills hold the HTTP request open for up to their `timeout`; clients
//! should use the same timeout for their own HTTP call.
//!
//! `/conditions/check` and `/skills/abort` were mentioned in an earlier
//! audit but **don't exist in the current TS rest-routes.ts** and have no
//! live callers. Skipped as dead weight.

use std::time::Duration;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::SkillExecuteRequest;
use serde::Serialize;
use serde_json::json;
use tracing::info;

use super::AppState;
use crate::skills::{SkillContext, SkillResult, SkillStatus, SkillTask, StartError};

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
) -> Result<Json<serde_json::Value>, axum::response::Response> {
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

    // Skill runner needs vla-server. Fail fast with a clear error when
    // the daemon was started without a URL configured.
    let Some(vla) = app.vla_server.clone() else {
        return Err(err(
            StatusCode::SERVICE_UNAVAILABLE,
            "VLA_SERVER_UNCONFIGURED",
            "vla-server URL is not set — skill execution disabled".to_string(),
        ));
    };

    // Map the server's `timeout` (seconds) to the runner's Duration. Default
    // 60s matches the TS `timeoutMs ?? 60_000` fallback.
    let timeout = match req.timeout {
        Some(t) => Duration::from_secs(t),
        None => Duration::from_secs(60),
    };

    // Pull optional extras out of `parameters` (matches TS at
    // rest-routes.ts:217-223). `taskPrompt` falls back to the skill
    // name or id; `maxSteps` defaults to 200.
    let task_prompt = req
        .parameters
        .as_ref()
        .and_then(|p| p.get("taskPrompt"))
        .and_then(|v| v.as_str())
        .map(String::from)
        .or_else(|| req.skill_name.clone())
        .unwrap_or_else(|| format!("Execute skill {skill_id}"));
    let max_steps: u32 = req
        .parameters
        .as_ref()
        .and_then(|p| p.get("maxSteps"))
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(200);

    let task = SkillTask {
        skill_id: skill_id.clone(),
        task_prompt: task_prompt.clone(),
        max_steps,
        timeout,
    };

    let ctx = SkillContext {
        sidecar: app.sidecar.clone(),
        vla,
        safety_state: app.safety_state.clone(),
        embodiment: app.embodiment.clone(),
    };

    info!(
        skill_id = %skill_id,
        skill_name = ?req.skill_name,
        task_prompt = %task_prompt,
        "skills/execute starting"
    );

    match app.skill_registry.start(ctx, task).await {
        Ok(()) => {}
        Err(StartError::Busy { running_skill_id }) => {
            return Err(err(
                StatusCode::CONFLICT,
                "ROBOT_BUSY",
                format!(
                    "another skill is already running: {running_skill_id}"
                ),
            ));
        }
    }

    let result = app
        .skill_registry
        .await_current()
        .await
        .expect("skill was just started");

    Ok(Json(build_response(&result, &skill_id, &req)))
}

fn build_response(
    result: &SkillResult,
    skill_id: &str,
    req: &SkillExecuteRequest,
) -> serde_json::Value {
    let status_str = result.status.as_wire_str();
    let message = match result.status {
        SkillStatus::Completed => "Skill completed".to_string(),
        SkillStatus::Aborted => "Skill aborted".to_string(),
        SkillStatus::Timeout => "Skill timed out".to_string(),
        SkillStatus::Failed => result
            .error
            .clone()
            .unwrap_or_else(|| "Skill failed".to_string()),
    };

    let mut output = json!({
        "stub": false,
        "skillId": skill_id,
        "skillName": req.skill_name,
        "linkedModelVersionId": req.linked_model_version_id,
        "steps": result.steps,
        "durationMs": result.duration_ms,
        "message": message,
    });
    if let Some(last) = &result.last_action {
        output["lastAction"] = serde_json::to_value(last).unwrap_or(serde_json::Value::Null);
    }
    if let Some(e) = &result.error {
        output["error"] = serde_json::Value::String(e.clone());
    }

    json!({
        "status": status_str,
        "output": output,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{build_router, AppState};
    use crate::clients::sidecar::SidecarClient;
    use crate::clients::vla_server::VlaServerClient;
    use crate::config::Config;
    use crate::embodiment::load_so101;
    use crate::host_metrics::HostMetrics;
    use crate::state::SharedState;
    use axum_test::TestServer;
    use serde_json::json;
    use wiremock::matchers::{method, path, path_regex};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_config(sidecar_uri: String, vla_uri: Option<String>) -> Config {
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
            hardware_sidecar_url: sidecar_uri,
            vla_server_url: vla_uri,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn test_server_no_vla() -> TestServer {
        let cfg = test_config("http://localhost:8765".into(), None);
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let host_metrics = HostMetrics::from_config(&cfg);
        let app = AppState::new(cfg, state, embodiment, sidecar, None, host_metrics);
        TestServer::new(build_router(app)).unwrap()
    }

    async fn stub_sidecar() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/state/fast"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "joints": [
                    {"name": "shoulder_pan",  "position": 0.0},
                    {"name": "shoulder_lift", "position": 0.0},
                    {"name": "elbow_flex",    "position": 0.0},
                    {"name": "wrist_flex",    "position": 0.0},
                    {"name": "wrist_roll",    "position": 0.0},
                    {"name": "gripper",       "position": 0.0}
                ],
                "timestamp": 0.0,
                "simulated": false
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/cameras"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "cameras": ["front"], "width": 320, "height": 240
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"^/cameras/[^/]+/snapshot$"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "image_b64": "Zm9v", "width": 320, "height": 240, "camera": "front"
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/action"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        server
    }

    async fn stub_vla() -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/reset"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/predict"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "actions": [
                    [0.05, 0.05, 0.05, 0.05, 0.05, 0.05],
                    [0.10, 0.10, 0.10, 0.10, 0.10, 0.10],
                    [0.15, 0.15, 0.15, 0.15, 0.15, 0.15]
                ],
                "timestamp": 0.0,
                "inference_time_ms": 10.0
            })))
            .mount(&server)
            .await;
        server
    }

    async fn test_server_with_stubs() -> (TestServer, MockServer, MockServer) {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let cfg = test_config(sidecar.uri(), Some(vla.uri()));
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar_client = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let vla_client = VlaServerClient::new(cfg.vla_server_url.as_deref().unwrap()).unwrap();
        let host_metrics = HostMetrics::from_config(&cfg);
        let app = AppState::new(
            cfg,
            state,
            embodiment,
            sidecar_client,
            Some(vla_client),
            host_metrics,
        );
        (TestServer::new(build_router(app)).unwrap(), sidecar, vla)
    }

    #[tokio::test]
    async fn execute_runs_closed_loop_and_returns_completed() {
        let (s, _sidecar, _vla) = test_server_with_stubs().await;
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({
                "skillId": "pick-red-cube",
                "skillName": "Pick Red Cube",
                "skillVersion": "1.0",
                "parameters": {
                    "taskPrompt": "pick the red cube",
                    "maxSteps": 3
                },
                "timeout": 5,
                "linkedModelVersionId": "mv-42",
                "artifactUri": "s3://bucket/model"
            }))
            .await;
        r.assert_status_ok();
        let body: serde_json::Value = r.json();
        assert_eq!(body["status"], "completed");
        assert_eq!(body["output"]["stub"], false);
        assert_eq!(body["output"]["skillId"], "pick-red-cube");
        assert_eq!(body["output"]["skillName"], "Pick Red Cube");
        assert_eq!(body["output"]["linkedModelVersionId"], "mv-42");
        assert!(body["output"]["steps"].as_u64().unwrap() > 0);
        assert!(body["output"]["durationMs"].as_u64().is_some());
        assert!(body["output"]["lastAction"].is_array());
    }

    #[tokio::test]
    async fn execute_missing_skill_id_returns_400() {
        let s = test_server_no_vla();
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({ "skillName": "nameless" }))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "INVALID_SKILL");
    }

    #[tokio::test]
    async fn execute_without_vla_server_returns_503() {
        let s = test_server_no_vla();
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({
                "skillId": "x",
                "skillName": "X"
            }))
            .await;
        r.assert_status(axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let body: serde_json::Value = r.json();
        assert_eq!(body["code"], "VLA_SERVER_UNCONFIGURED");
    }

    #[tokio::test]
    async fn execute_wrong_robot_id_returns_404() {
        let s = test_server_no_vla();
        let r = s
            .post("/api/v1/robots/wrong/skills/execute")
            .json(&json!({ "skillId": "x" }))
            .await;
        r.assert_status_not_found();
    }

    #[tokio::test]
    async fn execute_response_uses_camel_case_keys() {
        let (s, _sidecar, _vla) = test_server_with_stubs().await;
        let r = s
            .post("/api/v1/robots/so101-test/skills/execute")
            .json(&json!({
                "skillId": "s",
                "skillName": "n",
                "linkedModelVersionId": "mv",
                "parameters": { "maxSteps": 2 },
                "timeout": 5
            }))
            .await;
        let v: serde_json::Value = r.json();
        assert_eq!(v["status"], "completed");
        assert_eq!(v["output"]["stub"], false);
        assert_eq!(v["output"]["skillId"], "s");
        assert_eq!(v["output"]["skillName"], "n");
        assert_eq!(v["output"]["linkedModelVersionId"], "mv");
        assert!(v["output"]["durationMs"].is_number());
        assert!(v["output"]["lastAction"].is_array());
    }
}
