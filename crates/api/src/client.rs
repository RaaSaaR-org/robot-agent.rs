//! Typed async HTTP client for the robot-agent REST surface.
//!
//! Used by `roboctl` for every HTTP call and by the daemon's integration
//! tests in place of hand-rolled bodies. Method names mirror the TS client at
//! `robot-management-system/robot-agent/cli/src/api/client.ts` so the port is
//! one-to-one. The full method set covers every endpoint listed in
//! `TASK-008`..`TASK-015`.

use anyhow::{Context, Result};
use reqwest::{Client, Method, StatusCode};
use serde::{de::DeserializeOwned, Serialize};
use std::time::Duration;
use url::Url;

use crate::types::{
    AgentCard, CommandListResponse, EStopRequest, EStopState, HealthResponse, PushedTask,
    RegistrationInfo, Robot, RobotCommand, RobotCommandRequest, RobotTelemetry,
    SafetyHeartbeatResponse, SafetyStatus, SkillExecuteRequest, SkillExecuteResponse,
    TaskAcceptedResponse, TaskCancelledResponse, TaskQueueResponse, VlaInferenceMetrics,
    VlaModelSwitchRequest, VlaStartRequest, VlaStatus,
};

/// Async client for the robot-agent daemon REST API.
#[derive(Debug, Clone)]
pub struct RobotAgentClient {
    base_url: Url,
    http: Client,
}

impl RobotAgentClient {
    /// Construct a new client. Trailing slashes in `base_url` are tolerated.
    /// Default request timeout is 5 seconds — long enough for the sidecar
    /// proxy hop, short enough that roboctl never hangs the user's terminal.
    pub fn new(base_url: impl AsRef<str>) -> Result<Self> {
        let mut s = base_url.as_ref().to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        let base_url = Url::parse(&s).with_context(|| format!("invalid base URL: {s}"))?;
        let http = Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .context("failed to build reqwest client")?;
        Ok(Self { base_url, http })
    }

    /// Construct from an explicit URL + reqwest client (for tests that need
    /// custom timeouts or middleware).
    pub fn with_client(base_url: Url, http: Client) -> Self {
        Self { base_url, http }
    }

    /// The base URL this client targets.
    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    fn url(&self, path: &str) -> Result<Url> {
        // `Url::join` treats a leading slash as relative-to-root, which is
        // exactly what we want.
        self.base_url
            .join(path.trim_start_matches('/'))
            .with_context(|| format!("invalid path: {path}"))
    }

    async fn send<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T> {
        let url = self.url(path)?;
        let mut req = self.http.request(method, url);
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.context("HTTP request failed")?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("HTTP {status}: {body}");
        }
        resp.json::<T>().await.context("failed to decode response")
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send::<(), T>(Method::GET, path, None).await
    }

    async fn post_no_body<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send::<(), T>(Method::POST, path, None).await
    }

    async fn delete<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send::<(), T>(Method::DELETE, path, None).await
    }

    async fn send_unit(&self, method: Method, path: &str) -> Result<()> {
        let url = self.url(path)?;
        let resp = self
            .http
            .request(method, url)
            .send()
            .await
            .context("HTTP request failed")?;
        let status = resp.status();
        if !status.is_success() && status != StatusCode::NO_CONTENT {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("HTTP {status}: {body}");
        }
        Ok(())
    }

    // ---- health + register -------------------------------------------------

    /// `GET /health` — root liveness probe (returns plain text).
    pub async fn health(&self) -> Result<()> {
        self.send_unit(Method::GET, "/health").await
    }

    /// `GET /api/v1/health`
    pub async fn api_health(&self) -> Result<HealthResponse> {
        self.get("/api/v1/health").await
    }

    /// `GET /api/v1/register`
    pub async fn register(&self) -> Result<RegistrationInfo> {
        self.get("/api/v1/register").await
    }

    // ---- robot detail + telemetry -----------------------------------------

    /// `GET /api/v1/robots/:id`
    pub async fn get_robot(&self, robot_id: &str) -> Result<Robot> {
        self.get(&format!("/api/v1/robots/{robot_id}")).await
    }

    /// `GET /api/v1/robots/:id/telemetry`
    pub async fn get_telemetry(&self, robot_id: &str) -> Result<RobotTelemetry> {
        self.get(&format!("/api/v1/robots/{robot_id}/telemetry"))
            .await
    }

    // ---- commands ----------------------------------------------------------

    /// `POST /api/v1/robots/:id/command`
    pub async fn post_command(
        &self,
        robot_id: &str,
        cmd: &RobotCommandRequest,
    ) -> Result<RobotCommand> {
        self.send(
            Method::POST,
            &format!("/api/v1/robots/{robot_id}/command"),
            Some(cmd),
        )
        .await
    }

    /// `GET /api/v1/robots/:id/commands?page=&pageSize=`
    pub async fn get_commands(
        &self,
        robot_id: &str,
        page: u32,
        page_size: u32,
    ) -> Result<CommandListResponse> {
        self.get(&format!(
            "/api/v1/robots/{robot_id}/commands?page={page}&pageSize={page_size}"
        ))
        .await
    }

    // ---- task queue --------------------------------------------------------

    /// `POST /api/v1/robots/:id/tasks`
    pub async fn post_task(
        &self,
        robot_id: &str,
        task: &PushedTask,
    ) -> Result<TaskAcceptedResponse> {
        self.send(
            Method::POST,
            &format!("/api/v1/robots/{robot_id}/tasks"),
            Some(task),
        )
        .await
    }

    /// `GET /api/v1/robots/:id/tasks`
    pub async fn get_tasks(&self, robot_id: &str) -> Result<TaskQueueResponse> {
        self.get(&format!("/api/v1/robots/{robot_id}/tasks")).await
    }

    /// `DELETE /api/v1/robots/:id/tasks/:taskId`
    pub async fn delete_task(
        &self,
        robot_id: &str,
        task_id: &str,
    ) -> Result<TaskCancelledResponse> {
        self.delete(&format!("/api/v1/robots/{robot_id}/tasks/{task_id}"))
            .await
    }

    // ---- skills ------------------------------------------------------------

    /// `POST /api/v1/robots/:id/skills/execute`
    pub async fn post_skill_execute(
        &self,
        robot_id: &str,
        req: &SkillExecuteRequest,
    ) -> Result<SkillExecuteResponse> {
        self.send(
            Method::POST,
            &format!("/api/v1/robots/{robot_id}/skills/execute"),
            Some(req),
        )
        .await
    }

    // ---- safety ------------------------------------------------------------

    /// `GET /api/v1/robots/:id/safety`
    pub async fn get_safety(&self, robot_id: &str) -> Result<SafetyStatus> {
        self.get(&format!("/api/v1/robots/{robot_id}/safety")).await
    }

    /// `POST /api/v1/robots/:id/safety/heartbeat`
    pub async fn post_safety_heartbeat(
        &self,
        robot_id: &str,
    ) -> Result<SafetyHeartbeatResponse> {
        self.post_no_body(&format!("/api/v1/robots/{robot_id}/safety/heartbeat"))
            .await
    }

    /// `POST /api/v1/robots/:id/safety/estop`
    pub async fn post_estop(&self, robot_id: &str, req: &EStopRequest) -> Result<EStopState> {
        self.send(
            Method::POST,
            &format!("/api/v1/robots/{robot_id}/safety/estop"),
            Some(req),
        )
        .await
    }

    /// `POST /api/v1/robots/:id/safety/estop/reset`
    pub async fn post_estop_reset(&self, robot_id: &str) -> Result<EStopState> {
        self.post_no_body(&format!("/api/v1/robots/{robot_id}/safety/estop/reset"))
            .await
    }

    // ---- VLA ---------------------------------------------------------------

    /// `GET /api/v1/robots/:id/vla`
    pub async fn get_vla(&self, robot_id: &str) -> Result<VlaStatus> {
        self.get(&format!("/api/v1/robots/{robot_id}/vla")).await
    }

    /// `POST /api/v1/robots/:id/vla/start`
    pub async fn post_vla_start(
        &self,
        robot_id: &str,
        req: &VlaStartRequest,
    ) -> Result<VlaStatus> {
        self.send(
            Method::POST,
            &format!("/api/v1/robots/{robot_id}/vla/start"),
            Some(req),
        )
        .await
    }

    /// `POST /api/v1/robots/:id/vla/stop`
    pub async fn post_vla_stop(&self, robot_id: &str) -> Result<()> {
        self.send_unit(Method::POST, &format!("/api/v1/robots/{robot_id}/vla/stop"))
            .await
    }

    /// `GET /api/v1/robots/:id/vla/model`
    pub async fn get_vla_model(&self, robot_id: &str) -> Result<serde_json::Value> {
        self.get(&format!("/api/v1/robots/{robot_id}/vla/model"))
            .await
    }

    /// `POST /api/v1/robots/:id/vla/model/switch`
    pub async fn post_vla_model_switch(
        &self,
        robot_id: &str,
        req: &VlaModelSwitchRequest,
    ) -> Result<serde_json::Value> {
        self.send(
            Method::POST,
            &format!("/api/v1/robots/{robot_id}/vla/model/switch"),
            Some(req),
        )
        .await
    }

    /// `GET /api/v1/robots/:id/vla/metrics`
    pub async fn get_vla_metrics(&self, robot_id: &str) -> Result<VlaInferenceMetrics> {
        self.get(&format!("/api/v1/robots/{robot_id}/vla/metrics"))
            .await
    }

    // ---- agent card --------------------------------------------------------

    /// `GET /.well-known/agent-card.json`
    pub async fn get_agent_card(&self) -> Result<AgentCard> {
        self.get("/.well-known/agent-card.json").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;
    use serde_json::json;
    use std::collections::HashMap;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn client() -> (RobotAgentClient, MockServer) {
        let server = MockServer::start().await;
        let client = RobotAgentClient::new(server.uri()).unwrap();
        (client, server)
    }

    #[tokio::test]
    async fn health_returns_unit() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
            .mount(&server)
            .await;
        client.health().await.unwrap();
    }

    #[tokio::test]
    async fn api_health_decodes() {
        let (client, server) = client().await;
        let body = json!({
            "status": "healthy",
            "robotId": "sim-robot-001",
            "robotStatus": "online",
            "batteryLevel": null,
            "powerSource": "ac_powered",
            "timestamp": "2026-04-11T00:00:00Z"
        });
        Mock::given(method("GET"))
            .and(path("/api/v1/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&body))
            .mount(&server)
            .await;
        let h = client.api_health().await.unwrap();
        assert_eq!(h.robot_id, "sim-robot-001");
        assert_eq!(h.robot_status, RobotStatus::Online);
        assert_eq!(h.power_source, Some(PowerSource::AcPowered));
        assert_eq!(h.battery_level, None);
    }

    #[tokio::test]
    async fn get_robot_uses_id_in_path() {
        let (client, server) = client().await;
        let body = json!({
            "id": "sim-robot-001",
            "name": "Test",
            "model": "SO-101",
            "status": "online",
            "batteryLevel": null,
            "location": { "x": 0.0, "y": 0.0 },
            "lastSeen": "2026-04-11T00:00:00Z",
            "capabilities": [],
            "createdAt": "2026-04-11T00:00:00Z",
            "updatedAt": "2026-04-11T00:00:00Z"
        });
        Mock::given(method("GET"))
            .and(path("/api/v1/robots/sim-robot-001"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&body))
            .mount(&server)
            .await;
        let r = client.get_robot("sim-robot-001").await.unwrap();
        assert_eq!(r.id, "sim-robot-001");
    }

    #[tokio::test]
    async fn post_command_sends_camel_case_body() {
        let (client, server) = client().await;
        let req = RobotCommandRequest {
            command_type: CommandType::Move,
            payload: Some(HashMap::from([("zone".into(), json!("A"))])),
            priority: Some(CommandPriority::Normal),
        };
        let resp = json!({
            "id": "cmd-1",
            "robotId": "r1",
            "type": "move",
            "payload": {"zone": "A"},
            "status": "pending",
            "priority": "normal",
            "createdAt": "2026-04-11T00:00:00Z"
        });
        Mock::given(method("POST"))
            .and(path("/api/v1/robots/r1/command"))
            .and(body_json(json!({
                "type": "move",
                "payload": {"zone": "A"},
                "priority": "normal"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(&resp))
            .mount(&server)
            .await;
        let cmd = client.post_command("r1", &req).await.unwrap();
        assert_eq!(cmd.id, "cmd-1");
        assert_eq!(cmd.command_type, CommandType::Move);
    }

    #[tokio::test]
    async fn get_commands_passes_pagination() {
        let (client, server) = client().await;
        let resp = json!({
            "commands": [],
            "pagination": { "page": 2, "pageSize": 5, "total": 0, "totalPages": 0 }
        });
        Mock::given(method("GET"))
            .and(path("/api/v1/robots/r1/commands"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&resp))
            .mount(&server)
            .await;
        let list = client.get_commands("r1", 2, 5).await.unwrap();
        assert_eq!(list.pagination.page, 2);
        assert_eq!(list.pagination.page_size, 5);
    }

    #[tokio::test]
    async fn post_task_sends_action_type_camel() {
        let (client, server) = client().await;
        let task = PushedTask {
            id: "t1".into(),
            process_instance_id: None,
            step_instance_id: None,
            action_type: TaskActionType::MoveToLocation,
            action_config: HashMap::from([("zone".into(), json!("A"))]),
            instruction: "go to A".into(),
            priority: CommandPriority::Normal,
            source: TaskSource::Manual,
        };
        let resp = json!({
            "taskId": "t1",
            "status": "accepted",
            "message": "queued",
            "queuePosition": 1
        });
        Mock::given(method("POST"))
            .and(path("/api/v1/robots/r1/tasks"))
            .and(body_json(json!({
                "id": "t1",
                "actionType": "move_to_location",
                "actionConfig": {"zone": "A"},
                "instruction": "go to A",
                "priority": "normal",
                "source": "manual"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(&resp))
            .mount(&server)
            .await;
        let r = client.post_task("r1", &task).await.unwrap();
        assert_eq!(r.task_id, "t1");
        assert_eq!(r.queue_position, 1);
    }

    #[tokio::test]
    async fn delete_task_uses_delete_method() {
        let (client, server) = client().await;
        Mock::given(method("DELETE"))
            .and(path("/api/v1/robots/r1/tasks/t1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "taskId": "t1",
                "status": "cancelled",
                "message": "ok"
            })))
            .mount(&server)
            .await;
        let r = client.delete_task("r1", "t1").await.unwrap();
        assert_eq!(r.status, "cancelled");
    }

    #[tokio::test]
    async fn safety_heartbeat_post() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/robots/r1/safety/heartbeat"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "robotId": "r1",
                "message": "ok",
                "timestamp": "2026-04-11T00:00:00Z"
            })))
            .mount(&server)
            .await;
        let r = client.post_safety_heartbeat("r1").await.unwrap();
        assert_eq!(r.robot_id, "r1");
    }

    #[tokio::test]
    async fn estop_post_with_reason() {
        let (client, server) = client().await;
        let req = EStopRequest {
            reason: Some("test".into()),
            triggered_by: Some("operator".into()),
        };
        Mock::given(method("POST"))
            .and(path("/api/v1/robots/r1/safety/estop"))
            .and(body_json(json!({
                "reason": "test",
                "triggeredBy": "operator"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "triggered",
                "stopCategory": 1,
                "requiresManualReset": true
            })))
            .mount(&server)
            .await;
        let s = client.post_estop("r1", &req).await.unwrap();
        assert_eq!(s.status, EStopStatus::Triggered);
    }

    #[tokio::test]
    async fn vla_start_sends_instruction() {
        let (client, server) = client().await;
        let req = VlaStartRequest {
            instruction: "pick the cube".into(),
            config: None,
        };
        Mock::given(method("POST"))
            .and(path("/api/v1/robots/r1/vla/start"))
            .and(body_json(json!({ "instruction": "pick the cube" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "mode": "active",
                "bufferLevel": "normal",
                "bufferCount": 0,
                "inferenceLatencyMs": 0.0,
                "networkRttMs": 0.0,
                "lastActionTimestamp": 0.0,
                "underrunCount": 0,
                "instruction": "pick the cube",
                "usingEdgeFallback": false
            })))
            .mount(&server)
            .await;
        let s = client.post_vla_start("r1", &req).await.unwrap();
        assert_eq!(s.mode, VlaMode::Active);
    }

    #[tokio::test]
    async fn agent_card_well_known_path() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/.well-known/agent-card.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "protocolVersion": "0.2.1",
                "name": "Test",
                "description": "x",
                "url": "http://localhost/",
                "provider": { "organization": "NeoDEM", "url": "https://neodem.io" },
                "version": "1.0.0",
                "capabilities": {
                    "streaming": true,
                    "pushNotifications": false,
                    "stateTransitionHistory": true
                },
                "defaultInputModes": ["text"],
                "defaultOutputModes": ["text"],
                "skills": [],
                "supportsAuthenticatedExtendedCard": false
            })))
            .mount(&server)
            .await;
        let card = client.get_agent_card().await.unwrap();
        assert_eq!(card.protocol_version, "0.2.1");
    }

    #[tokio::test]
    async fn non_2xx_returns_error() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/health"))
            .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
            .mount(&server)
            .await;
        let err = client.api_health().await.unwrap_err();
        assert!(err.to_string().contains("500"));
    }

    #[test]
    fn base_url_normalizes_trailing_slash() {
        let a = RobotAgentClient::new("http://localhost:41243").unwrap();
        let b = RobotAgentClient::new("http://localhost:41243/").unwrap();
        assert_eq!(a.base_url().as_str(), b.base_url().as_str());
    }
}
