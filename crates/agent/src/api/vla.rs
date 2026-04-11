//! VLA (Vision-Language-Action) handlers. Six endpoints, all wired
//! in-process:
//!
//! - `GET  /api/v1/robots/:id/vla`               → skill registry state
//! - `POST /api/v1/robots/:id/vla/start`         → start skill via registry
//! - `POST /api/v1/robots/:id/vla/stop`          → abort current skill
//! - `GET  /api/v1/robots/:id/vla/model`         → vla-server health
//! - `POST /api/v1/robots/:id/vla/model/switch`  → vla-server /load-adapter
//! - `GET  /api/v1/robots/:id/vla/metrics`       → stub (counters not yet)
//!
//! Before TASK-052 these all proxied to the sidecar's orphaned `/vla/*`
//! endpoints. They now talk to the in-process skill runner
//! (`crate::skills`) for start/stop/status and the vla-server client
//! (`crate::clients::vla_server`) for model management. The TS
//! `vla-model-manager` that lived in the daemon is dead; real model
//! state lives in vla-server and we read it back through `/health`.
//!
//! `/vla/start` is the legacy control path that the server uses as a
//! back-door into the runner — it spawns a skill with the well-known id
//! `"legacy-vla"`. `/vla/stop` aborts whatever skill is currently
//! running (by id, looked up from the registry), so it doubles as an
//! any-skill cancel for `/skills/execute`.

use std::time::Duration;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::VlaInferenceMetrics;
use serde::Serialize;
use serde_json::{json, Value};
use tracing::info;

use super::AppState;
use crate::clients::vla_server::LoadAdapterRequest;
use crate::skills::{SkillContext, SkillRunState, SkillTask, StartError};
use crate::util::time::iso8601_now;

/// Well-known skill id the legacy `/vla/start` control path runs under.
const LEGACY_VLA_SKILL_ID: &str = "legacy-vla";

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

/// `GET /api/v1/robots/:id/vla` — report the current skill registry
/// state. Matches the TS wrapping shape `{robotId, active, status}`.
pub async fn get_vla(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    match app.skill_registry.state().await {
        SkillRunState::Idle => Ok(Json(json!({
            "robotId": app.config.robot_id,
            "active": false,
            "status": null,
        }))),
        SkillRunState::Running { skill_id, started_at } => {
            let elapsed_ms = started_at.elapsed().as_millis() as u64;
            Ok(Json(json!({
                "robotId": app.config.robot_id,
                "active": true,
                "status": {
                    "mode": "active",
                    "skillId": skill_id,
                    "elapsedMs": elapsed_ms,
                },
            })))
        }
    }
}

/// `POST /api/v1/robots/:id/vla/start` — legacy back-door into the
/// skill runner. Spawns a skill with id `"legacy-vla"` and the body's
/// `instruction` as the task prompt. Returns immediately after start —
/// does **not** block on completion. Use `GET /vla` to poll state.
pub async fn post_start(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let instruction = body
        .get("instruction")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(String::from);
    let Some(instruction) = instruction else {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "instruction is required to start VLA control".to_string(),
        ));
    };

    let Some(vla) = app.vla_server.clone() else {
        return Err(err(
            StatusCode::SERVICE_UNAVAILABLE,
            "VLA_SERVER_UNCONFIGURED",
            "vla-server URL is not set — VLA control disabled".to_string(),
        ));
    };

    let ctx = SkillContext {
        sidecar: app.sidecar.clone(),
        vla,
        safety_state: app.safety_state.clone(),
        embodiment: app.embodiment.clone(),
    };
    let task = SkillTask {
        skill_id: LEGACY_VLA_SKILL_ID.to_string(),
        task_prompt: instruction.clone(),
        max_steps: u32::MAX, // legacy loop runs until stopped
        timeout: Duration::from_secs(3600),
    };

    match app.skill_registry.start(ctx, task).await {
        Ok(()) => {
            info!(instruction = %instruction, "legacy VLA control started");
            Ok(Json(json!({
                "robotId": app.config.robot_id,
                "message": "VLA control started",
                "instruction": instruction,
                "status": {
                    "mode": "active",
                    "instruction": instruction,
                },
            })))
        }
        Err(StartError::Busy { running_skill_id }) => Err(err(
            StatusCode::CONFLICT,
            "ROBOT_BUSY",
            format!("another skill is already running: {running_skill_id}"),
        )),
    }
}

/// `POST /api/v1/robots/:id/vla/stop` — abort whichever skill is
/// currently running in the registry (any id). Idempotent: returns
/// success even when already idle. This doubles as a kill-switch for
/// skills started via `/skills/execute`.
pub async fn post_stop(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let running = match app.skill_registry.state().await {
        SkillRunState::Running { skill_id, .. } => Some(skill_id),
        SkillRunState::Idle => None,
    };
    if let Some(skill_id) = running {
        app.skill_registry.abort(&skill_id).await;
        info!(skill_id = %skill_id, "VLA control stopped");
    }
    Ok(Json(json!({
        "robotId": app.config.robot_id,
        "message": "VLA control stopped",
        "active": false,
    })))
}

/// `GET /api/v1/robots/:id/vla/model` — report the currently-loaded
/// model version by asking vla-server `/health`. Returns
/// `currentModelVersion: null` when no adapter is loaded or when
/// vla-server isn't configured.
pub async fn get_model(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let current = match app.vla_server.as_ref() {
        Some(vla) => match vla.health().await {
            Ok(h) => h.active_adapter_id,
            Err(_) => None,
        },
        None => None,
    };
    Ok(Json(json!({
        "robotId": app.config.robot_id,
        "currentModelVersion": current,
        "timestamp": iso8601_now(),
    })))
}

/// `POST /api/v1/robots/:id/vla/model/switch` — hot-swap a LoRA adapter
/// on vla-server. Returns the real `switchTimeMs` from the server
/// (not a hardcoded 0 like the earlier stub).
pub async fn post_model_switch(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let model_version_id = body
        .get("modelVersionId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let artifact_uri = body
        .get("artifactUri")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let (Some(model_version_id), Some(artifact_uri)) = (model_version_id, artifact_uri) else {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "modelVersionId and artifactUri are required".to_string(),
        ));
    };

    let Some(vla) = app.vla_server.as_ref() else {
        return Err(err(
            StatusCode::SERVICE_UNAVAILABLE,
            "VLA_SERVER_UNCONFIGURED",
            "vla-server URL is not set — model switch disabled".to_string(),
        ));
    };

    let previous = vla.health().await.ok().and_then(|h| h.active_adapter_id);

    let req = LoadAdapterRequest {
        adapter_path: artifact_uri.to_string(),
        adapter_id: Some(model_version_id.to_string()),
    };
    match vla.load_adapter(&req).await {
        Ok(resp) => Ok(Json(json!({
            "robotId": app.config.robot_id,
            "previousModelVersion": previous,
            "newModelVersion": resp.adapter_id,
            "status": "switched",
            "switchTimeMs": resp.load_time_ms,
            "timestamp": iso8601_now(),
        }))),
        Err(e) => Err(err(
            StatusCode::BAD_GATEWAY,
            "MODEL_SWITCH_FAILED",
            format!("vla-server /load-adapter failed: {e}"),
        )),
    }
}

/// `GET /api/v1/robots/:id/vla/metrics` — still a zero-valued stub.
/// Real per-request metrics need an in-process counter that TASK-052
/// doesn't pull in; the server-side effect of having fresh numbers
/// isn't load-bearing for any current caller.
pub async fn get_metrics(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    let now = iso8601_now();
    let metrics = VlaInferenceMetrics {
        model_version: "none".to_string(),
        total_requests: 0,
        successful_requests: 0,
        failed_requests: 0,
        avg_latency_ms: 0.0,
        p50_latency_ms: 0.0,
        p95_latency_ms: 0.0,
        p99_latency_ms: 0.0,
        task_successes: 0,
        task_failures: 0,
        last_updated: now.clone(),
    };
    Ok(Json(json!({
        "robotId": app.config.robot_id,
        "metrics": metrics,
        "timestamp": now,
    })))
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

    fn test_config(sidecar: String, vla: Option<String>) -> Config {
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
            hardware_sidecar_url: sidecar,
            vla_server_url: vla,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn build_app(sidecar: String, vla: Option<String>) -> AppState {
        let cfg = test_config(sidecar, vla);
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar_client = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let vla_client = cfg
            .vla_server_url
            .as_deref()
            .map(|u| VlaServerClient::new(u).unwrap());
        let host_metrics = HostMetrics::from_config(&cfg);
        AppState::new(
            cfg,
            state,
            embodiment,
            sidecar_client,
            vla_client,
            host_metrics,
        )
    }

    fn server(app: AppState) -> TestServer {
        TestServer::new(build_router(app)).unwrap()
    }

    /// Sidecar stub with just enough endpoints that a skill runner can
    /// make progress (for /vla/start tests that spawn the runner).
    async fn stub_sidecar_for_runner() -> MockServer {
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

    async fn stub_vla_server() -> MockServer {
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
                    [0.10, 0.10, 0.10, 0.10, 0.10, 0.10]
                ],
                "timestamp": 0.0,
                "inference_time_ms": 10.0
            })))
            .mount(&server)
            .await;
        server
    }

    #[tokio::test]
    async fn get_vla_reports_idle_when_no_skill_running() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app).get("/api/v1/robots/so101-test/vla").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["active"], false);
        assert!(v["status"].is_null());
    }

    #[tokio::test]
    async fn post_start_without_instruction_returns_400() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/start")
            .json(&json!({ "instruction": "" }))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
        let v: serde_json::Value = r.json();
        assert_eq!(v["code"], "INVALID_REQUEST");
    }

    #[tokio::test]
    async fn post_start_without_vla_server_returns_503() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/start")
            .json(&json!({ "instruction": "pick" }))
            .await;
        r.assert_status(axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let v: serde_json::Value = r.json();
        assert_eq!(v["code"], "VLA_SERVER_UNCONFIGURED");
    }

    #[tokio::test]
    async fn post_start_then_get_vla_shows_running() {
        let sidecar = stub_sidecar_for_runner().await;
        let vla = stub_vla_server().await;
        let app = build_app(sidecar.uri(), Some(vla.uri()));
        let s = server(app.clone());
        let r = s
            .post("/api/v1/robots/so101-test/vla/start")
            .json(&json!({ "instruction": "pick the red cube" }))
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["message"], "VLA control started");
        assert_eq!(v["instruction"], "pick the red cube");

        // Runner is still executing — state should report running.
        let r = s.get("/api/v1/robots/so101-test/vla").await;
        let v: serde_json::Value = r.json();
        assert_eq!(v["active"], true);
        assert_eq!(v["status"]["skillId"], "legacy-vla");

        // Clean up so the test doesn't leave a runner leaking.
        app.skill_registry.abort("legacy-vla").await;
    }

    #[tokio::test]
    async fn post_stop_aborts_running_skill() {
        let sidecar = stub_sidecar_for_runner().await;
        let vla = stub_vla_server().await;
        let app = build_app(sidecar.uri(), Some(vla.uri()));
        let s = server(app.clone());
        s.post("/api/v1/robots/so101-test/vla/start")
            .json(&json!({ "instruction": "pick" }))
            .await
            .assert_status_ok();

        // Stop it.
        let r = s.post("/api/v1/robots/so101-test/vla/stop").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["message"], "VLA control stopped");
        assert_eq!(v["active"], false);

        // State should be idle now.
        let r = s.get("/api/v1/robots/so101-test/vla").await;
        let v: serde_json::Value = r.json();
        assert_eq!(v["active"], false);
    }

    #[tokio::test]
    async fn post_stop_when_idle_is_idempotent() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app).post("/api/v1/robots/so101-test/vla/stop").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["active"], false);
    }

    #[tokio::test]
    async fn get_model_without_vla_server_returns_null() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app).get("/api/v1/robots/so101-test/vla/model").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert!(v["currentModelVersion"].is_null());
    }

    #[tokio::test]
    async fn get_model_reads_active_adapter_from_vla_server_health() {
        let vla = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "ok",
                "model": "smolvla",
                "model_loaded": true,
                "device": "mps",
                "active_adapter_id": "mv-42"
            })))
            .mount(&vla)
            .await;
        let app = build_app("http://127.0.0.1:1".into(), Some(vla.uri()));
        let r = server(app).get("/api/v1/robots/so101-test/vla/model").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["currentModelVersion"], "mv-42");
    }

    #[tokio::test]
    async fn post_model_switch_without_vla_server_returns_503() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/model/switch")
            .json(&json!({
                "modelVersionId": "mv-42",
                "artifactUri": "s3://bucket/model"
            }))
            .await;
        r.assert_status(axum::http::StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn post_model_switch_calls_vla_load_adapter() {
        let vla = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "ok",
                "model": "smolvla",
                "model_loaded": true,
                "device": "mps",
                "active_adapter_id": "old-adapter"
            })))
            .mount(&vla)
            .await;
        Mock::given(method("POST"))
            .and(path("/load-adapter"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "adapter_id": "mv-42",
                "loaded_at": 0.0,
                "load_time_ms": 237.5,
                "info": {}
            })))
            .mount(&vla)
            .await;

        let app = build_app("http://127.0.0.1:1".into(), Some(vla.uri()));
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/model/switch")
            .json(&json!({
                "modelVersionId": "mv-42",
                "artifactUri": "s3://bucket/model"
            }))
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["status"], "switched");
        assert_eq!(v["newModelVersion"], "mv-42");
        assert_eq!(v["previousModelVersion"], "old-adapter");
        // Real switch time, not a hardcoded 0.
        assert!((v["switchTimeMs"].as_f64().unwrap() - 237.5).abs() < 1e-9);
    }

    #[tokio::test]
    async fn post_model_switch_validates_body() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/model/switch")
            .json(&json!({}))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn get_metrics_returns_zero_stub() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let r = server(app)
            .get("/api/v1/robots/so101-test/vla/metrics")
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["metrics"]["modelVersion"], "none");
    }

    #[tokio::test]
    async fn all_vla_endpoints_404_for_wrong_robot_id() {
        let app = build_app("http://127.0.0.1:1".into(), None);
        let s = server(app);
        s.get("/api/v1/robots/wrong/vla")
            .await
            .assert_status_not_found();
        s.post("/api/v1/robots/wrong/vla/start")
            .json(&json!({ "instruction": "x" }))
            .await
            .assert_status_not_found();
        s.post("/api/v1/robots/wrong/vla/stop")
            .await
            .assert_status_not_found();
        s.get("/api/v1/robots/wrong/vla/model")
            .await
            .assert_status_not_found();
        s.post("/api/v1/robots/wrong/vla/model/switch")
            .json(&json!({ "modelVersionId": "m", "artifactUri": "a" }))
            .await
            .assert_status_not_found();
        s.get("/api/v1/robots/wrong/vla/metrics")
            .await
            .assert_status_not_found();
    }
}
