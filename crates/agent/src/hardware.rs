//! HTTP client for `so101_sidecar.py` running on `:8765`.
//!
//! The sidecar is the only thing that actually talks to the SO-101 hardware
//! over `/dev/ttyACM0`. Almost every REST handler in TASK-008..014 ends up
//! delegating to one of these methods, so this is the load-bearing part of
//! the daemon.
//!
//! Wire types are intentionally **private** to this module — they describe
//! the sidecar's bespoke JSON format and should not leak into the daemon's
//! public REST surface (`robot_agent_api::types`). Handler tasks translate
//! between the two.
//!
//! Source of truth for the wire format is
//! `robot-management-system/robot-agent/hardware/so101_sidecar.py`, not the
//! TS `HardwareClient.ts` — the Python file is what actually runs on the Pi.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::{Client, Method, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use url::Url;

/// Async client for the local Python sidecar.
#[derive(Debug, Clone)]
#[allow(dead_code)] // consumed by handler tasks (TASK-010, TASK-014, TASK-017)
pub struct HardwareClient {
    base_url: Url,
    http: Client,
}

#[allow(dead_code)] // methods consumed by handler tasks (TASK-010, TASK-014, TASK-017)
impl HardwareClient {
    /// Build a client targeting the sidecar at `base_url`. 2-second connect
    /// timeout (the sidecar is on localhost, so anything longer is broken),
    /// 5-second total request timeout to absorb the occasional camera-bound
    /// `/state` call.
    pub fn new(base_url: &str) -> Result<Self> {
        let mut s = base_url.to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        let base_url = Url::parse(&s).with_context(|| format!("invalid sidecar URL: {s}"))?;
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .context("failed to build sidecar reqwest client")?;
        Ok(Self { base_url, http })
    }

    fn url(&self, path: &str) -> Result<Url> {
        self.base_url
            .join(path.trim_start_matches('/'))
            .with_context(|| format!("invalid sidecar path: {path}"))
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
        let resp = req.send().await.context("sidecar request failed")?;
        let status = resp.status();
        if !status.is_success() && status != StatusCode::NO_CONTENT {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("sidecar HTTP {status}: {body}");
        }
        resp.json::<T>()
            .await
            .context("failed to decode sidecar response")
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send::<(), T>(Method::GET, path, None).await
    }

    async fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T> {
        self.send::<B, T>(Method::POST, path, Some(body)).await
    }

    /// `GET /health` — sidecar liveness + arm-connected flag.
    pub async fn health(&self) -> Result<HardwareHealth> {
        self.get("/health").await
    }

    /// `GET /state` — current joint observation.
    pub async fn state(&self) -> Result<HardwareState> {
        self.get("/state").await
    }

    /// `POST /action` — flat `{joint_name: degrees}` body. Returns `{ok: bool}`.
    pub async fn send_action(&self, joints: &HashMap<String, f64>) -> Result<ActionResult> {
        self.post("/action", joints).await
    }

    /// `POST /vla/start` — kick off the VLA control loop.
    pub async fn vla_start(&self, req: &VlaStartBody) -> Result<OkResponse> {
        self.post("/vla/start", req).await
    }

    /// `POST /vla/stop` — terminate the VLA control loop. Body is empty.
    pub async fn vla_stop(&self) -> Result<OkResponse> {
        self.post::<serde_json::Value, _>("/vla/stop", &serde_json::Value::Null)
            .await
    }

    /// `GET /vla/status` — runner status (kept untyped because the running
    /// runner returns a richer payload than the idle case).
    pub async fn vla_status(&self) -> Result<serde_json::Value> {
        self.get("/vla/status").await
    }

    /// `POST /record/start` — spawn `lerobot-record` for a teleop episode.
    pub async fn record_start(&self, req: &RecordStartBody) -> Result<serde_json::Value> {
        self.post("/record/start", req).await
    }

    /// `POST /record/stop` — SIGINT the recorder.
    pub async fn record_stop(&self) -> Result<serde_json::Value> {
        self.post::<serde_json::Value, _>("/record/stop", &serde_json::Value::Null)
            .await
    }
}

// ---- private wire types ----------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct HardwareHealth {
    pub status: String,
    pub connected: bool,
    /// Serial port the sidecar is bound to (e.g. `/dev/so101_follower`).
    #[serde(default)]
    pub port: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct HardwareState {
    pub joints: Vec<HardwareJoint>,
    /// Unix timestamp (seconds, float).
    pub timestamp: f64,
    /// `true` when the sidecar is returning fallback values (no real arm).
    pub simulated: bool,
    #[serde(default)]
    pub vla_active: bool,
    #[serde(default)]
    pub recording_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct HardwareJoint {
    pub name: String,
    pub position: f64,
    #[serde(default)]
    pub velocity: f64,
    #[serde(default)]
    pub effort: f64,
    #[serde(default)]
    pub simulated: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct ActionResult {
    pub ok: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct OkResponse {
    pub ok: bool,
}

/// Body of `POST /vla/start`. Field names match the sidecar's expectations
/// (camelCase) — see `so101_sidecar.py:348`.
#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct VlaStartBody {
    pub instruction: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub robot_port: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wrist_camera_index: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hz: Option<f64>,
}

/// Body of `POST /record/start`. Field names match the sidecar (snake_case
/// here, see `so101_sidecar.py:402`).
#[derive(Debug, Clone, Serialize, Default)]
#[allow(dead_code)]
pub struct RecordStartBody {
    pub repo_id: String,
    pub task: String,
    pub num_episodes: u32,
    pub episode_time_s: f64,
    pub fps: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cameras: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dataset_root: Option<String>,
    pub reset_time_s: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn client() -> (HardwareClient, MockServer) {
        let server = MockServer::start().await;
        let client = HardwareClient::new(&server.uri()).unwrap();
        (client, server)
    }

    #[tokio::test]
    async fn health_decodes_connected_flag() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "ok",
                "connected": true,
                "port": "/dev/ttyACM0"
            })))
            .mount(&server)
            .await;
        let h = client.health().await.unwrap();
        assert!(h.connected);
        assert_eq!(h.port.as_deref(), Some("/dev/ttyACM0"));
    }

    #[tokio::test]
    async fn state_decodes_joints_and_flags() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/state"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "joints": [
                    {"name": "shoulder_pan", "position": 0.5, "velocity": 0.0, "effort": 0.0, "simulated": false},
                    {"name": "gripper", "position": 28.6, "velocity": 0.0, "effort": 0.0, "simulated": true}
                ],
                "timestamp": 1_775_865_600.0,
                "simulated": false
            })))
            .mount(&server)
            .await;
        let s = client.state().await.unwrap();
        assert_eq!(s.joints.len(), 2);
        assert_eq!(s.joints[0].name, "shoulder_pan");
        assert!((s.joints[0].position - 0.5).abs() < 1e-9);
        assert!(s.joints[1].simulated);
        assert!(!s.vla_active);
        assert!(!s.recording_active);
    }

    #[tokio::test]
    async fn state_with_vla_active_flag() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/state"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "joints": [],
                "timestamp": 0.0,
                "simulated": true,
                "vla_active": true
            })))
            .mount(&server)
            .await;
        let s = client.state().await.unwrap();
        assert!(s.vla_active);
        assert!(s.simulated);
    }

    #[tokio::test]
    async fn send_action_posts_flat_joint_map() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/action"))
            .and(body_json(json!({
                "shoulder_pan": 10.0,
                "gripper": 28.6
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        let mut joints = HashMap::new();
        joints.insert("shoulder_pan".to_string(), 10.0);
        joints.insert("gripper".to_string(), 28.6);
        let r = client.send_action(&joints).await.unwrap();
        assert!(r.ok);
    }

    #[tokio::test]
    async fn vla_start_sends_camel_case_body() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/vla/start"))
            .and(body_json(json!({
                "instruction": "pick the red cube",
                "serverUrl": "http://vla:8000",
                "hz": 5.0
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        let req = VlaStartBody {
            instruction: "pick the red cube".into(),
            server_url: Some("http://vla:8000".into()),
            hz: Some(5.0),
            ..Default::default()
        };
        let r = client.vla_start(&req).await.unwrap();
        assert!(r.ok);
    }

    #[tokio::test]
    async fn vla_stop_returns_ok() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/vla/stop"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        let r = client.vla_stop().await.unwrap();
        assert!(r.ok);
    }

    #[tokio::test]
    async fn vla_status_returns_value() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/vla/status"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "active": true,
                "instruction": "pick",
                "step": 42,
                "queue_size": 4,
                "error": null
            })))
            .mount(&server)
            .await;
        let v = client.vla_status().await.unwrap();
        assert_eq!(v["active"], true);
        assert_eq!(v["step"], 42);
    }

    #[tokio::test]
    async fn record_start_uses_snake_case_body() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/record/start"))
            .and(body_json(json!({
                "repo_id": "robot0/sess",
                "task": "manipulate object",
                "num_episodes": 1,
                "episode_time_s": 30.0,
                "fps": 30,
                "reset_time_s": 5.0
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        let req = RecordStartBody {
            repo_id: "robot0/sess".into(),
            task: "manipulate object".into(),
            num_episodes: 1,
            episode_time_s: 30.0,
            fps: 30,
            reset_time_s: 5.0,
            ..Default::default()
        };
        let v = client.record_start(&req).await.unwrap();
        assert_eq!(v["ok"], true);
    }

    #[tokio::test]
    async fn record_stop_returns_value() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/record/stop"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true, "dataset": "/tmp/x"})))
            .mount(&server)
            .await;
        let v = client.record_stop().await.unwrap();
        assert_eq!(v["dataset"], "/tmp/x");
    }

    #[tokio::test]
    async fn non_2xx_propagates_status() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(503).set_body_string("not ready"))
            .mount(&server)
            .await;
        let err = client.health().await.unwrap_err();
        assert!(err.to_string().contains("503"));
    }
}
