//! HTTP client for `so101_sidecar.py` running on `:8765`.
//!
//! The sidecar is the only thing that actually talks to the SO-101 arm
//! over `/dev/ttyACM0`. Almost every REST handler in TASK-008..014 ends up
//! delegating to one of these methods, so this is the load-bearing part of
//! the daemon's outbound surface.
//!
//! Wire types are intentionally **private** to this module — they describe
//! the sidecar's bespoke JSON format and should not leak into the daemon's
//! public REST surface (`robot_agent_api::types`). Handlers translate
//! between the two.
//!
//! Source of truth for the wire format is
//! `robot-management-system/robot-agent/hardware/so101_sidecar.py`, not
//! the TS `HardwareClient.ts` — the Python file is what actually runs on
//! the Pi.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::{Client, Method, StatusCode};
use robot_agent_api::types::JointState as ApiJointState;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::sync::RwLock;
use url::Url;

/// Async client for the local Python sidecar.
#[derive(Debug, Clone)]
pub struct SidecarClient {
    base_url: Url,
    http: Client,
}

impl SidecarClient {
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

    /// `GET /state` — current joint observation. Calling this triggers
    /// the sidecar's `disable_torque()` side effect after reading, which
    /// makes the arm limp — safe for the 500ms polling cadence but NOT
    /// safe inside the 5 Hz closed-loop runner. The runner calls
    /// [`state_fast`] instead.
    ///
    /// Kept for a future one-shot "UI read" handler; no live caller
    /// right now. The state poller switched to `state_fast()` in
    /// TASK-050.
    #[allow(dead_code)]
    pub async fn state(&self) -> Result<SidecarState> {
        self.get("/state").await
    }

    /// `GET /state/fast` — same joint observation shape as [`state`] but
    /// the sidecar skips the `disable_torque()` post-read so the arm
    /// holds position between iterations. Closed-loop runner uses this.
    pub async fn state_fast(&self) -> Result<SidecarState> {
        self.get("/state/fast").await
    }

    /// `GET /cameras` — list of camera names the sidecar knows about.
    /// Called once at skill startup so the runner knows which cameras to
    /// snapshot.
    pub async fn list_cameras(&self) -> Result<Vec<String>> {
        let resp: CamerasList = self.get("/cameras").await?;
        Ok(resp.cameras)
    }

    /// `GET /cameras/:name/snapshot` — one-shot JPEG of the named camera
    /// as a base64 string, with width/height. The runner calls this once
    /// per camera per control tick.
    pub async fn camera_snapshot(&self, name: &str) -> Result<CameraFrame> {
        self.get(&format!("/cameras/{name}/snapshot")).await
    }

    /// `POST /action` — flat `{joint_name: degrees}` body. Returns `{ok: bool}`.
    pub async fn send_action(
        &self,
        joints: &HashMap<String, f64>,
    ) -> Result<SidecarActionResult> {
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

    /// Internal accessor used by the polling loop test fixture.
    #[cfg(test)]
    pub(crate) fn base_url(&self) -> &Url {
        &self.base_url
    }
}

// ---- private wire types ----------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct SidecarState {
    pub joints: Vec<SidecarJoint>,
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
pub struct SidecarJoint {
    pub name: String,
    pub position: f64,
    #[serde(default)]
    pub velocity: f64,
    #[serde(default)]
    pub effort: f64,
    #[serde(default)]
    pub simulated: bool,
}

impl SidecarJoint {
    /// Translate the sidecar's joint reading into the public DTO. Position
    /// is preserved verbatim — the sidecar emits degrees and the API
    /// `JointState` is documented as radians, but the TS daemon also
    /// passes the value through unchanged so we match its on-the-wire
    /// behavior. If a future task adds a real units round-trip we change
    /// both ends together.
    pub fn into_api(self) -> ApiJointState {
        ApiJointState {
            name: self.name,
            position: self.position,
            velocity: Some(self.velocity),
            effort: Some(self.effort),
        }
    }
}

/// Cached joint readings produced by the polling loop and consumed by the
/// telemetry handler. `None` means the sidecar has never replied
/// successfully (startup state, before the first poll).
#[derive(Clone, Default)]
pub struct JointReadings {
    inner: Arc<RwLock<Option<Vec<ApiJointState>>>>,
}

impl JointReadings {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn replace(&self, joints: Vec<ApiJointState>) {
        *self.inner.write().await = Some(joints);
    }

    pub async fn snapshot(&self) -> Option<Vec<ApiJointState>> {
        self.inner.read().await.clone()
    }
}

/// One-shot camera frame from `GET /cameras/:name/snapshot`. The
/// `image_b64` is a base64-encoded JPEG ready to pass straight into the
/// vla-server `/predict` request.
#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // width/height consumed by debugging / future visualizers
pub struct CameraFrame {
    pub image_b64: String,
    pub width: u32,
    pub height: u32,
    pub camera: String,
}

/// Private helper for deserializing `GET /cameras`; `list_cameras`
/// extracts the `cameras` vec and discards width/height (those are
/// per-frame anyway).
#[derive(Debug, Clone, Deserialize)]
struct CamerasList {
    cameras: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct SidecarActionResult {
    pub ok: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct OkResponse {
    pub ok: bool,
}

/// Body of `POST /vla/start`. Field names match the sidecar's expectations
/// (camelCase) — see `so101_sidecar.py:348`. Will be removed when TASK-052
/// rewires /vla/start onto the in-process skill runner.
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn client() -> (SidecarClient, MockServer) {
        let server = MockServer::start().await;
        let client = SidecarClient::new(&server.uri()).unwrap();
        (client, server)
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
    async fn state_fast_uses_fast_path() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/state/fast"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "joints": [
                    {"name": "shoulder_pan", "position": 1.23, "velocity": 0.0, "effort": 0.0, "simulated": false}
                ],
                "timestamp": 0.0,
                "simulated": false
            })))
            .mount(&server)
            .await;
        let s = client.state_fast().await.unwrap();
        assert_eq!(s.joints.len(), 1);
        assert!((s.joints[0].position - 1.23).abs() < 1e-9);
    }

    #[tokio::test]
    async fn list_cameras_returns_names_only() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/cameras"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "cameras": ["wrist", "top"],
                "width": 320,
                "height": 240
            })))
            .mount(&server)
            .await;
        let cams = client.list_cameras().await.unwrap();
        assert_eq!(cams, vec!["wrist", "top"]);
    }

    #[tokio::test]
    async fn camera_snapshot_path_and_decode() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/cameras/wrist/snapshot"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "image_b64": "Zm9v",
                "width": 320,
                "height": 240,
                "camera": "wrist"
            })))
            .mount(&server)
            .await;
        let frame = client.camera_snapshot("wrist").await.unwrap();
        assert_eq!(frame.image_b64, "Zm9v");
        assert_eq!(frame.width, 320);
        assert_eq!(frame.height, 240);
        assert_eq!(frame.camera, "wrist");
    }

    #[tokio::test]
    async fn non_2xx_propagates_status() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/state"))
            .respond_with(ResponseTemplate::new(503).set_body_string("not ready"))
            .mount(&server)
            .await;
        let err = client.state().await.unwrap_err();
        assert!(err.to_string().contains("503"));
    }
}
