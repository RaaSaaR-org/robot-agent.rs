//! Discovery handlers — `GET /health`, `GET /api/v1/health`, `GET /api/v1/register`.
//!
//! These are the three endpoints the NeoDEM server hits at robot
//! registration. Wire shapes match `robot-agent/src/api/rest-routes.ts`
//! verbatim (lines 120-150 in the TS source).

use axum::{extract::State, Json};
use robot_agent_api::types::{
    HealthResponse, PowerSource, RegistrationA2a, RegistrationEndpoints, RegistrationInfo,
};

use super::AppState;
use crate::util::time::iso8601_now;

/// `GET /health` — top-level plain-text liveness probe. Not part of the
/// NeoDEM contract; used by Docker/k8s healthchecks and during development.
/// The server uses `GET /api/v1/health` (below) instead.
pub async fn root() -> &'static str {
    "ok"
}

/// `GET /api/v1/health` — full JSON health response. Server polls this on
/// first contact (`RobotManager.ts:219, 477`).
pub async fn api_v1(State(app): State<AppState>) -> Json<HealthResponse> {
    let snap = app.state.snapshot().await;
    let power_source = match snap.battery_level {
        Some(_) => Some(PowerSource::Battery),
        None => Some(PowerSource::AcPowered),
    };
    Json(HealthResponse {
        status: "healthy".to_string(),
        robot_id: snap.id,
        robot_status: snap.status,
        battery_level: snap.battery_level,
        power_source,
        timestamp: iso8601_now(),
    })
}

/// `GET /api/v1/register` — registration metadata. Server reads this once
/// and uses it to build its internal robot record. The advertised WS
/// endpoint is intentionally left in the payload even though we don't serve
/// it (TASK-034 deferred); the server only stores it, never connects.
pub async fn register(State(app): State<AppState>) -> Json<RegistrationInfo> {
    let robot = app.state.snapshot().await;
    let id = &robot.id;
    let endpoints = RegistrationEndpoints {
        robot: format!("/api/v1/robots/{id}"),
        command: format!("/api/v1/robots/{id}/command"),
        telemetry: format!("/api/v1/robots/{id}/telemetry"),
        telemetry_ws: format!("ws://localhost:{}/ws/telemetry/{}", app.config.port, id),
    };
    let a2a = RegistrationA2a {
        agent_card: "/.well-known/agent-card.json".to_string(),
    };
    Json(RegistrationInfo {
        robot,
        endpoints,
        a2a,
    })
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
        HealthResponse, PowerSource, RegistrationInfo, RobotStatus,
    };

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
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        let app_state = AppState::new(cfg, state, embodiment, sidecar, telemetry);
        TestServer::new(build_router(app_state)).unwrap()
    }

    #[tokio::test]
    async fn root_health_returns_ok_text() {
        let server = test_server();
        let r = server.get("/health").await;
        r.assert_status_ok();
        r.assert_text("ok");
    }

    #[tokio::test]
    async fn api_v1_health_returns_json_with_identity() {
        let server = test_server();
        let r = server.get("/api/v1/health").await;
        r.assert_status_ok();
        let body: HealthResponse = r.json();
        assert_eq!(body.status, "healthy");
        assert_eq!(body.robot_id, "so101-test");
        assert_eq!(body.robot_status, RobotStatus::Online);
        // SO-101 is AC-powered → battery_level None, power_source AcPowered.
        assert_eq!(body.battery_level, None);
        assert_eq!(body.power_source, Some(PowerSource::AcPowered));
        assert!(!body.timestamp.is_empty());
    }

    #[tokio::test]
    async fn register_returns_endpoints_and_robot() {
        let server = test_server();
        let r = server.get("/api/v1/register").await;
        r.assert_status_ok();
        let info: RegistrationInfo = r.json();
        assert_eq!(info.robot.id, "so101-test");
        assert_eq!(info.endpoints.robot, "/api/v1/robots/so101-test");
        assert_eq!(info.endpoints.command, "/api/v1/robots/so101-test/command");
        assert_eq!(
            info.endpoints.telemetry,
            "/api/v1/robots/so101-test/telemetry"
        );
        assert_eq!(
            info.endpoints.telemetry_ws,
            "ws://localhost:41243/ws/telemetry/so101-test"
        );
        assert_eq!(info.a2a.agent_card, "/.well-known/agent-card.json");
    }

    #[tokio::test]
    async fn register_camel_case_keys_on_wire() {
        // The server's RegistrationInfo parser expects camelCase. Verify the
        // raw JSON, not just the deserialized DTO — a missed serde rename
        // here is what would actually break the integration.
        let server = test_server();
        let r = server.get("/api/v1/register").await;
        let v: serde_json::Value = r.json();
        assert!(v["endpoints"]["telemetryWs"].is_string());
        assert!(v["a2a"]["agentCard"].is_string());
        assert!(v["robot"]["lastSeen"].is_string());
    }
}
