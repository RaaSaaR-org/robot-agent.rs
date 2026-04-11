// Consumed by the skill runner (`crate::skills::runner`) and by the
// `/vla/model/switch`/`/vla/model` handlers once they're rewired in
// TASK-052. Until then the dead_code lint is noise.
#![allow(dead_code)]

//! HTTP client for `vla-server` FastAPI on port 8000.
//!
//! vla-server owns VLA inference: base model + optional LoRA adapters,
//! exposes `/predict` (observation → action chunk), `/config` (model
//! dimensions), `/reset` (clear hidden state), `/load-adapter` (hot-swap),
//! and `/health`. This client is what the in-process skill runner
//! (TASK-051) calls on every 5 Hz iteration.
//!
//! Wire types are `pub(crate)` — they aren't part of the daemon's public
//! REST DTO surface, but the skill runner + handlers in the same crate
//! need to construct and read them. Source of truth for the shapes is
//! `../../../robot-management-system/vla-server/server.py` lines 77-134.
//!
//! Per-request timeout on `/predict` is 3s (matches the TS
//! `PREDICT_TIMEOUT_MS` constant). Other methods use the client's default
//! 5s timeout. On a Mac M1 GPU SmolVLA typically returns in ~50-200ms, so
//! 3s is a hard backstop that prevents a hung inference from stalling
//! the closed loop.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result};
use reqwest::{Client, Method, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use url::Url;

/// Hard timeout on `/predict`. Matches TS `SkillExecutor.PREDICT_TIMEOUT_MS`.
pub(crate) const PREDICT_TIMEOUT: Duration = Duration::from_secs(3);

/// Async client for the local vla-server instance.
#[derive(Debug, Clone)]
pub struct VlaServerClient {
    base_url: Url,
    http: Client,
}

impl VlaServerClient {
    /// Build a client targeting vla-server at `base_url`. 2s connect
    /// timeout (vla-server typically runs on the same LAN — even over
    /// Tailscale, connect should be under 500ms), 5s default request
    /// timeout. `/predict` overrides to 3s at call time.
    pub fn new(base_url: &str) -> Result<Self> {
        let mut s = base_url.to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        let base_url =
            Url::parse(&s).with_context(|| format!("invalid vla-server URL: {s}"))?;
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(5))
            .build()
            .context("failed to build vla-server reqwest client")?;
        Ok(Self { base_url, http })
    }

    fn url(&self, path: &str) -> Result<Url> {
        self.base_url
            .join(path.trim_start_matches('/'))
            .with_context(|| format!("invalid vla-server path: {path}"))
    }

    async fn send<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        per_request_timeout: Option<Duration>,
    ) -> Result<T> {
        let url = self.url(path)?;
        let mut req = self.http.request(method, url);
        if let Some(t) = per_request_timeout {
            req = req.timeout(t);
        }
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.context("vla-server request failed")?;
        let status = resp.status();
        if !status.is_success() && status != StatusCode::NO_CONTENT {
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("vla-server HTTP {status}: {body}");
        }
        resp.json::<T>()
            .await
            .context("failed to decode vla-server response")
    }

    /// `POST /predict` — send observation (camera frames + joint state +
    /// task prompt) and get back an action chunk. Hard 3s timeout to
    /// keep the 5 Hz control loop responsive.
    pub async fn predict(&self, req: &PredictRequest) -> Result<PredictResponse> {
        self.send(Method::POST, "/predict", Some(req), Some(PREDICT_TIMEOUT))
            .await
    }

    /// `GET /config` — model dimensions (action_dim, chunk_size,
    /// state_dim, expected camera names). The skill runner reads this
    /// once at startup to validate the embodiment matches.
    pub async fn config(&self) -> Result<ConfigResponse> {
        self.send::<(), _>(Method::GET, "/config", None, None).await
    }

    /// `POST /reset` — clear model hidden states before starting a new
    /// task. Called once at the start of each skill run.
    pub async fn reset(&self) -> Result<OkResponse> {
        self.send::<serde_json::Value, _>(
            Method::POST,
            "/reset",
            Some(&serde_json::Value::Object(Default::default())),
            None,
        )
        .await
    }

    /// `POST /load-adapter` — hot-swap a LoRA adapter. Called by
    /// `/vla/model/switch` when the server pushes a new model version.
    pub async fn load_adapter(
        &self,
        req: &LoadAdapterRequest,
    ) -> Result<LoadAdapterResponse> {
        self.send(Method::POST, "/load-adapter", Some(req), None).await
    }

    /// `GET /health` — liveness probe + active adapter id. The
    /// `/vla/model` handler calls this to report the currently-loaded
    /// model version to the NeoDEM server.
    pub async fn health(&self) -> Result<HealthResponse> {
        self.send::<(), _>(Method::GET, "/health", None, None).await
    }
}

// ---- wire types ----------------------------------------------------------

/// Body of `POST /predict`.
///
/// The Python server also accepts a single `image_b64` field for
/// backwards-compat; we always send the modern `images` map.
#[derive(Debug, Clone, Serialize)]
pub struct PredictRequest {
    /// Map of `camera_name → base64-encoded JPEG`. The set of required
    /// camera names is reported by `GET /config`.
    pub images: HashMap<String, String>,
    /// Current joint positions (length must match `config.state_dim`).
    pub state: Vec<f64>,
    /// Natural-language task prompt.
    pub task: String,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // timestamp + inference_time_ms read by the runner for metrics
pub struct PredictResponse {
    /// Action chunk — `chunk_size × action_dim` floats. Skill runner
    /// pops one vector per 5 Hz tick.
    pub actions: Vec<Vec<f64>>,
    /// Unix timestamp (seconds, float) of the response.
    pub timestamp: f64,
    /// Model inference time in milliseconds (server-measured).
    pub inference_time_ms: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // fields read selectively by handlers + runner
pub struct ConfigResponse {
    pub action_dim: u32,
    pub chunk_size: u32,
    pub cameras: Vec<String>,
    pub state_dim: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoadAdapterRequest {
    /// S3 URI, absolute local path, or `.tar.gz` path.
    pub adapter_path: String,
    /// Caller-supplied identifier (e.g. `modelVersionId`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adapter_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)] // fields surfaced by /vla/model/switch handler
pub struct LoadAdapterResponse {
    pub adapter_id: String,
    pub loaded_at: f64,
    pub load_time_ms: f64,
    pub info: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct HealthResponse {
    pub status: String,
    pub model: String,
    pub model_loaded: bool,
    pub device: String,
    /// `None` when the base model is loaded but no adapter has been
    /// hot-swapped yet.
    pub active_adapter_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(dead_code)]
pub struct OkResponse {
    pub ok: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use wiremock::matchers::{body_json, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn client() -> (VlaServerClient, MockServer) {
        let server = MockServer::start().await;
        let client = VlaServerClient::new(&server.uri()).unwrap();
        (client, server)
    }

    fn sample_predict_request() -> PredictRequest {
        let mut images = HashMap::new();
        images.insert("front".to_string(), "base64jpeg".to_string());
        PredictRequest {
            images,
            state: vec![0.0, 0.1, 0.2, 0.3, 0.4, 0.5],
            task: "pick the red cube".to_string(),
        }
    }

    #[tokio::test]
    async fn predict_sends_images_state_task() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/predict"))
            .and(body_json(json!({
                "images": {"front": "base64jpeg"},
                "state": [0.0, 0.1, 0.2, 0.3, 0.4, 0.5],
                "task": "pick the red cube"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "actions": [[0.1, 0.2, 0.3, 0.4, 0.5, 0.6], [0.11, 0.21, 0.31, 0.41, 0.51, 0.61]],
                "timestamp": 1_775_865_600.0,
                "inference_time_ms": 73.4
            })))
            .mount(&server)
            .await;

        let resp = client.predict(&sample_predict_request()).await.unwrap();
        assert_eq!(resp.actions.len(), 2);
        assert_eq!(resp.actions[0].len(), 6);
        assert!((resp.actions[0][0] - 0.1).abs() < 1e-9);
        assert!((resp.inference_time_ms - 73.4).abs() < 1e-9);
    }

    #[tokio::test]
    async fn predict_500_error_surfaces() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/predict"))
            .respond_with(ResponseTemplate::new(500).set_body_string("model crash"))
            .mount(&server)
            .await;
        let err = client.predict(&sample_predict_request()).await.unwrap_err();
        assert!(err.to_string().contains("500"));
    }

    #[tokio::test]
    async fn config_decodes_dimensions() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/config"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "action_dim": 6,
                "chunk_size": 50,
                "cameras": ["front", "wrist"],
                "state_dim": 6
            })))
            .mount(&server)
            .await;
        let cfg = client.config().await.unwrap();
        assert_eq!(cfg.action_dim, 6);
        assert_eq!(cfg.chunk_size, 50);
        assert_eq!(cfg.cameras, vec!["front", "wrist"]);
        assert_eq!(cfg.state_dim, 6);
    }

    #[tokio::test]
    async fn reset_posts_empty_object() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/reset"))
            .and(body_json(json!({})))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"ok": true})))
            .mount(&server)
            .await;
        let r = client.reset().await.unwrap();
        assert!(r.ok);
    }

    #[tokio::test]
    async fn load_adapter_with_id_sends_both_fields() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/load-adapter"))
            .and(body_json(json!({
                "adapter_path": "s3://bucket/model.tar.gz",
                "adapter_id": "mv-42"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "adapter_id": "mv-42",
                "loaded_at": 1_775_865_600.0,
                "load_time_ms": 420.5,
                "info": {"base": "smolvla"}
            })))
            .mount(&server)
            .await;
        let req = LoadAdapterRequest {
            adapter_path: "s3://bucket/model.tar.gz".into(),
            adapter_id: Some("mv-42".into()),
        };
        let r = client.load_adapter(&req).await.unwrap();
        assert_eq!(r.adapter_id, "mv-42");
        assert!((r.load_time_ms - 420.5).abs() < 1e-9);
        assert_eq!(r.info["base"], "smolvla");
    }

    #[tokio::test]
    async fn load_adapter_without_id_omits_field() {
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/load-adapter"))
            .and(body_json(json!({
                "adapter_path": "/tmp/model.tar.gz"
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "adapter_id": "auto-assigned",
                "loaded_at": 0.0,
                "load_time_ms": 10.0,
                "info": {}
            })))
            .mount(&server)
            .await;
        let req = LoadAdapterRequest {
            adapter_path: "/tmp/model.tar.gz".into(),
            adapter_id: None,
        };
        let r = client.load_adapter(&req).await.unwrap();
        assert_eq!(r.adapter_id, "auto-assigned");
    }

    #[tokio::test]
    async fn health_decodes_fields_with_active_adapter() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "ok",
                "model": "smolvla",
                "model_loaded": true,
                "device": "mps",
                "active_adapter_id": "mv-42"
            })))
            .mount(&server)
            .await;
        let h = client.health().await.unwrap();
        assert_eq!(h.status, "ok");
        assert_eq!(h.model, "smolvla");
        assert!(h.model_loaded);
        assert_eq!(h.device, "mps");
        assert_eq!(h.active_adapter_id.as_deref(), Some("mv-42"));
    }

    #[tokio::test]
    async fn health_with_null_adapter() {
        let (client, server) = client().await;
        Mock::given(method("GET"))
            .and(path("/health"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status": "ok",
                "model": "smolvla",
                "model_loaded": true,
                "device": "cpu",
                "active_adapter_id": null
            })))
            .mount(&server)
            .await;
        let h = client.health().await.unwrap();
        assert_eq!(h.active_adapter_id, None);
    }

    #[tokio::test]
    async fn predict_timeout_override_applied() {
        // If the server takes longer than PREDICT_TIMEOUT, the per-request
        // override should fire even though the client default is 5s.
        let (client, server) = client().await;
        Mock::given(method("POST"))
            .and(path("/predict"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_secs(4))
                    .set_body_json(json!({
                        "actions": [[0.0]],
                        "timestamp": 0.0,
                        "inference_time_ms": 4000.0
                    })),
            )
            .mount(&server)
            .await;
        let start = std::time::Instant::now();
        let _err = client.predict(&sample_predict_request()).await.unwrap_err();
        let elapsed = start.elapsed();
        // Should time out around 3s (PREDICT_TIMEOUT), not 5s (client default)
        // or 4s (mock delay). The elapsed-time bound is what actually
        // proves the per-request timeout override fired; the error Display
        // is wrapped by anyhow Context and doesn't mention "timeout"
        // directly.
        assert!(
            elapsed < Duration::from_millis(3_500),
            "elapsed = {elapsed:?}, expected ~3s"
        );
        assert!(
            elapsed >= Duration::from_millis(2_800),
            "elapsed = {elapsed:?}, timeout fired too early"
        );
    }
}
