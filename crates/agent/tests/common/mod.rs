//! Integration-test helpers: spawn the real `robot-agent` binary as a
//! subprocess against a `wiremock` sidecar fixture, and tear both down
//! cleanly when the `Harness` is dropped.
//!
//! The point of doing this end-to-end (rather than driving the axum
//! `Router` in-process via `axum_test::TestServer`) is to catch
//! anything that only breaks at the binary boundary: env-var parsing,
//! `dotenvy` precedence, port binding, the startup ordering of the
//! background loops, and JSON drift between the daemon's serializers
//! and `RobotAgentClient`'s deserializers.

use std::process::Stdio;
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use robot_agent_api::client::RobotAgentClient;

/// One running daemon + sidecar mock + a pre-built API client. The
/// daemon is killed on drop, so a panicking test can't leak processes.
pub struct Harness {
    pub client: RobotAgentClient,
    pub robot_id: String,
    /// Held to keep the wiremock server alive for the lifetime of the
    /// harness — dropping it would 404 every subsequent sidecar call.
    #[allow(dead_code)]
    pub sidecar: MockServer,
    daemon: Child,
}

impl Harness {
    /// Boot the harness with the standard SO-101 fixture mounted on the
    /// sidecar mock. Picks an unused port for the daemon by binding,
    /// reading, and dropping a `TcpListener` — there's a small race
    /// window before the daemon claims the same port back, but it's
    /// good enough for a single-developer test loop.
    pub async fn start() -> Self {
        let sidecar = start_sidecar_mock().await;
        let port = pick_port();
        let robot_id = format!("so101-itest-{port}");

        let exe = env!("CARGO_BIN_EXE_robot-agent");
        let mut cmd = Command::new(exe);
        cmd.env_clear()
            // Inherit the bare minimum from the parent — `cargo test`
            // sets a sane PATH already.
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("PORT", port.to_string())
            .env("ROBOT_ID", &robot_id)
            .env("ROBOT_NAME", "ITest-SO101")
            .env("ROBOT_MODEL", "SO-101")
            .env("ROBOT_TYPE", "so101")
            .env("ROBOT_CLASS", "lightweight")
            .env("SERVER_URL", "http://itest-server:3001")
            .env("PUBLIC_URL", format!("http://localhost:{port}"))
            .env("HARDWARE_SIDECAR_URL", sidecar.uri())
            .env("INITIAL_X", "1.5")
            .env("INITIAL_Y", "2.5")
            .env("INITIAL_ZONE", "Workshop")
            .env("INITIAL_FLOOR", "1")
            .env("RUST_LOG", "warn")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().expect("failed to spawn robot-agent binary");

        // Drain stdout/stderr in the background so the child doesn't
        // block on a full pipe. Forward stderr lines to the test runner
        // so panics surface as "[daemon] ..." prefixed lines.
        if let Some(stdout) = child.stdout.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    eprintln!("[daemon stdout] {line}");
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    eprintln!("[daemon stderr] {line}");
                }
            });
        }

        let base = format!("http://127.0.0.1:{port}");
        let client = RobotAgentClient::new(&base).expect("failed to build api client");

        // Poll /health until it answers, with a generous timeout — cold
        // start of a release-mode binary inside `cargo test` debug mode
        // is still well under a second, but cargo's first-run build can
        // be much slower.
        wait_for_ready(&client).await;

        Self {
            client,
            robot_id,
            sidecar,
            daemon: child,
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // `kill_on_drop` already arms SIGKILL on tokio's drop, but the
        // explicit start_kill nudges it through faster on a panicking
        // path where the runtime is being torn down.
        let _ = self.daemon.start_kill();
    }
}

/// Bind an ephemeral TCP port and immediately drop the listener so the
/// kernel hands the same port back to the daemon when it spawns. This
/// is the standard "pick a free port" pattern for integration tests.
fn pick_port() -> u16 {
    let listener =
        std::net::TcpListener::bind("127.0.0.1:0").expect("failed to bind ephemeral port");
    listener.local_addr().unwrap().port()
}

/// Wait up to 10s for `/health` to answer "ok". Panics with the
/// underlying error otherwise — that almost always means the daemon
/// failed to start, in which case the [daemon stderr] lines printed by
/// the spawn task will explain why.
async fn wait_for_ready(client: &RobotAgentClient) {
    let deadline = timeout(Duration::from_secs(10), async {
        loop {
            if client.health().await.is_ok() {
                return;
            }
            sleep(Duration::from_millis(50)).await;
        }
    });
    deadline
        .await
        .expect("daemon did not become ready within 10s — see [daemon stderr] above");
}

/// Spin up a wiremock server preloaded with the routes the daemon
/// polls at startup (`/state`, `/state/fast`, `/cameras`) plus the
/// happy-path `/action` POST. Tests that need extra routes can mount
/// more onto the `MockServer` after `start()`.
async fn start_sidecar_mock() -> MockServer {
    let server = MockServer::start().await;

    let state_body = json!({
        "joints": [
            {"name": "shoulder_pan", "position": 0.5, "velocity": 0.0, "effort": 0.0, "simulated": false},
            {"name": "shoulder_lift", "position": -0.3, "velocity": 0.0, "effort": 0.0, "simulated": false},
            {"name": "elbow_flex", "position": 0.1, "velocity": 0.0, "effort": 0.0, "simulated": false},
            {"name": "wrist_flex", "position": 0.0, "velocity": 0.0, "effort": 0.0, "simulated": false},
            {"name": "wrist_roll", "position": 0.0, "velocity": 0.0, "effort": 0.0, "simulated": false},
            {"name": "gripper", "position": 28.6, "velocity": 0.0, "effort": 0.0, "simulated": false}
        ],
        "timestamp": 1_775_865_600.0,
        "simulated": false,
        "vla_active": false,
        "recording_active": false
    });

    Mock::given(method("GET"))
        .and(path("/state"))
        .respond_with(ResponseTemplate::new(200).set_body_json(state_body.clone()))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/state/fast"))
        .respond_with(ResponseTemplate::new(200).set_body_json(state_body))
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/cameras"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "cameras": [],
            "width": 640,
            "height": 480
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
