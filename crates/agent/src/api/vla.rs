//! VLA (Vision-Language-Action) proxy handlers. Six endpoints, three of
//! which forward to the Python sidecar and three of which are local stubs.
//!
//! - `GET  /api/v1/robots/:id/vla`               → forward to sidecar
//! - `POST /api/v1/robots/:id/vla/start`         → forward to sidecar
//! - `POST /api/v1/robots/:id/vla/stop`          → forward to sidecar
//! - `GET  /api/v1/robots/:id/vla/model`         → local stub (no manager)
//! - `POST /api/v1/robots/:id/vla/model/switch`  → local stub (no manager)
//! - `GET  /api/v1/robots/:id/vla/metrics`       → local stub (no metrics)
//!
//! The TS daemon runs a full `vla-model-manager` + metrics ring in-process,
//! but the deep-research analysis found that it's dead on the live data
//! path: the sidecar spawns `vla_runner.py` which talks to `vla-server`
//! directly, and the daemon-level manager is a leftover. The Rust port
//! returns wire-compatible stubs for those three endpoints so the server's
//! skill machinery doesn't break — if/when the manager becomes load-bearing
//! we revisit.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use robot_agent_api::types::VlaInferenceMetrics;
use serde::Serialize;
use serde_json::{json, Value};
use tracing::warn;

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

fn not_found(requested: &str, actual: &str) -> axum::response::Response {
    err(
        StatusCode::NOT_FOUND,
        "ROBOT_NOT_FOUND",
        format!("Robot {requested} not found. This agent serves robot {actual}"),
    )
}

/// `GET /api/v1/robots/:id/vla` — forward to sidecar `/vla/status` and
/// wrap in `{robotId, active, status}`. Matches
/// `rest-routes.ts:713-731`.
pub async fn get_vla(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    match app.sidecar.vla_status().await {
        Ok(status) => {
            let active = status.get("active").and_then(|v| v.as_bool()).unwrap_or(false);
            Ok(Json(json!({
                "robotId": app.config.robot_id,
                "active": active,
                "status": status,
            })))
        }
        Err(e) => {
            warn!(error = %e, "sidecar vla/status failed — returning idle");
            Ok(Json(json!({
                "robotId": app.config.robot_id,
                "active": false,
                "status": null,
            })))
        }
    }
}

/// `POST /api/v1/robots/:id/vla/start` — forward to sidecar. Matches
/// `rest-routes.ts:733-770`. Body is parsed as a generic `Value` so a
/// missing `instruction` returns 400 (TS behavior) instead of serde's
/// default 422.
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

    let sidecar_body = crate::clients::sidecar::VlaStartBody {
        instruction: instruction.clone(),
        ..Default::default()
    };
    match app.sidecar.vla_start(&sidecar_body).await {
        Ok(_) => Ok(Json(json!({
            "robotId": app.config.robot_id,
            "message": "VLA control started",
            "instruction": instruction,
            "status": {
                "mode": "active",
                "instruction": instruction,
            },
        }))),
        Err(e) => Err(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "VLA_START_FAILED",
            e.to_string(),
        )),
    }
}

/// `POST /api/v1/robots/:id/vla/stop` — forward to sidecar.
pub async fn post_stop(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    match app.sidecar.vla_stop().await {
        Ok(_) => Ok(Json(json!({
            "robotId": app.config.robot_id,
            "message": "VLA control stopped",
            "active": false,
        }))),
        Err(e) => Err(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "VLA_STOP_FAILED",
            e.to_string(),
        )),
    }
}

/// `GET /api/v1/robots/:id/vla/model` — local stub. The Rust port doesn't
/// carry a vla-model-manager; the model lives inside `vla_runner.py` /
/// vla-server. Returns `currentModelVersion: null` until a real manager
/// lands.
pub async fn get_model(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, axum::response::Response> {
    if id != app.config.robot_id {
        return Err(not_found(&id, &app.config.robot_id));
    }
    Ok(Json(json!({
        "robotId": app.config.robot_id,
        "currentModelVersion": null,
        "timestamp": iso8601_now(),
    })))
}

/// `POST /api/v1/robots/:id/vla/model/switch` — local stub. Validates body
/// (matches TS 400 on missing fields), returns a wire-compatible "switched"
/// response so the server's skill dispatch (which calls this before a skill
/// runs) doesn't fail. A real switch would forward to vla-server's
/// `/load-adapter`; that's deferred.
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
    let (Some(model_version_id), Some(_)) = (model_version_id, artifact_uri) else {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "INVALID_REQUEST",
            "modelVersionId and artifactUri are required".to_string(),
        ));
    };
    Ok(Json(json!({
        "robotId": app.config.robot_id,
        "previousModelVersion": null,
        "newModelVersion": model_version_id,
        "status": "switched",
        "switchTimeMs": 0,
        "timestamp": iso8601_now(),
    })))
}

/// `GET /api/v1/robots/:id/vla/metrics` — local stub, all zeros. Real
/// metrics accumulate in `vla_runner.py`; the TS daemon-level metrics
/// ring is dead.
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
    use crate::config::Config;
    use crate::embodiment::load_so101;
    use crate::clients::sidecar::SidecarClient;
    use crate::state::SharedState;
    use crate::telemetry::{parse_robot_type, Telemetry};
    use axum_test::TestServer;
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn test_config(sidecar: String) -> Config {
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
            vla_server_url: None,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn build_app(sidecar: String) -> AppState {
        let cfg = test_config(sidecar);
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

    #[tokio::test]
    async fn get_vla_forwards_to_sidecar_and_wraps() {
        let sidecar = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/vla/status"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "active": true,
                "instruction": "pick",
                "step": 42
            })))
            .mount(&sidecar)
            .await;

        let app = build_app(sidecar.uri());
        let r = server(app).get("/api/v1/robots/so101-test/vla").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["active"], true);
        assert_eq!(v["status"]["step"], 42);
    }

    #[tokio::test]
    async fn get_vla_returns_idle_when_sidecar_down() {
        let app = build_app("http://127.0.0.1:1".into());
        let r = server(app).get("/api/v1/robots/so101-test/vla").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["active"], false);
        assert!(v["status"].is_null());
    }

    #[tokio::test]
    async fn post_start_forwards_instruction_to_sidecar() {
        let sidecar = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/vla/start"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&sidecar)
            .await;

        let app = build_app(sidecar.uri());
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/start")
            .json(&json!({ "instruction": "pick the red cube" }))
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["instruction"], "pick the red cube");
        assert_eq!(v["message"], "VLA control started");
    }

    #[tokio::test]
    async fn post_start_without_instruction_returns_400() {
        let app = build_app("http://127.0.0.1:1".into());
        let r = server(app)
            .post("/api/v1/robots/so101-test/vla/start")
            .json(&json!({ "instruction": "" }))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);
        let v: serde_json::Value = r.json();
        assert_eq!(v["code"], "INVALID_REQUEST");
    }

    #[tokio::test]
    async fn post_stop_forwards_to_sidecar() {
        let sidecar = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/vla/stop"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&sidecar)
            .await;

        let app = build_app(sidecar.uri());
        let r = server(app).post("/api/v1/robots/so101-test/vla/stop").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["message"], "VLA control stopped");
        assert_eq!(v["active"], false);
    }

    #[tokio::test]
    async fn get_model_returns_stub() {
        let app = build_app("http://127.0.0.1:1".into());
        let r = server(app).get("/api/v1/robots/so101-test/vla/model").await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert!(v["currentModelVersion"].is_null());
        assert!(v["timestamp"].is_string());
    }

    #[tokio::test]
    async fn post_model_switch_validates_body() {
        let app = build_app("http://127.0.0.1:1".into());
        let r = server(app.clone())
            .post("/api/v1/robots/so101-test/vla/model/switch")
            .json(&json!({}))
            .await;
        r.assert_status(axum::http::StatusCode::BAD_REQUEST);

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
        assert!(v["previousModelVersion"].is_null());
    }

    #[tokio::test]
    async fn get_metrics_returns_zero_stub() {
        let app = build_app("http://127.0.0.1:1".into());
        let r = server(app)
            .get("/api/v1/robots/so101-test/vla/metrics")
            .await;
        r.assert_status_ok();
        let v: serde_json::Value = r.json();
        assert_eq!(v["robotId"], "so101-test");
        assert_eq!(v["metrics"]["modelVersion"], "none");
        assert_eq!(v["metrics"]["totalRequests"], 0);
        assert_eq!(v["metrics"]["avgLatencyMs"], 0.0);
    }

    #[tokio::test]
    async fn all_vla_endpoints_404_for_wrong_robot_id() {
        let app = build_app("http://127.0.0.1:1".into());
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
