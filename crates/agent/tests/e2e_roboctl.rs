//! End-to-end tests that drive the real `roboctl` binary against the
//! real `robot-agent` binary, with a wiremock sidecar.
//!
//! TASK-031 already covers daemon-side correctness through
//! `RobotAgentClient`. This file exists to catch the *other* drift
//! direction: when a DTO field is renamed and only the daemon (or
//! only the CLI) updates, the wire format breaks at the user-visible
//! boundary. The tests assert on roboctl's stdout in `--format json`
//! mode so they're stable across the table-rendering changes.
//!
//! The test lives in `crates/agent/tests/` (rather than under
//! `crates/roboctl/`) for one practical reason: Cargo only sets
//! `CARGO_BIN_EXE_<name>` for binaries in the *current* package, so
//! the agent test gets `robot-agent` for free via the harness, and we
//! locate `roboctl` next to it in the shared `target/<profile>/` dir.
//! When the binary is missing (first run after a clean), the test
//! shells out to `cargo build -p roboctl` to produce it.

mod common;

use std::path::PathBuf;
use std::process::Command;

use common::Harness;
use serde_json::Value;

/// Walk up from the test binary to find the workspace `target/<profile>/`
/// directory and return the path to the `roboctl` binary inside it.
fn roboctl_path() -> PathBuf {
    // CARGO_BIN_EXE_robot-agent points at e.g.
    // /…/target/debug/deps/../robot-agent (cargo dereferences the
    // ../deps so it ends up at target/debug/robot-agent).
    let agent: PathBuf = env!("CARGO_BIN_EXE_robot-agent").into();
    agent
        .parent()
        .expect("CARGO_BIN_EXE_robot-agent has no parent")
        .join("roboctl")
}

/// Ensure `roboctl` exists in the same target dir as `robot-agent`.
/// `cargo test -p robot_agent` doesn't automatically build sibling
/// crates, so on a clean checkout we trigger the build ourselves.
fn ensure_roboctl_built() -> PathBuf {
    let p = roboctl_path();
    if p.exists() {
        return p;
    }
    let status = Command::new(env!("CARGO"))
        .args(["build", "-p", "roboctl"])
        .status()
        .expect("failed to invoke cargo build -p roboctl");
    assert!(status.success(), "cargo build -p roboctl failed");
    assert!(
        p.exists(),
        "expected roboctl at {} after cargo build",
        p.display()
    );
    p
}

/// Run `roboctl <args>` against the harness and return its captured
/// stdout. Panics with the daemon's URL + roboctl stderr on non-zero
/// exit so the test message immediately shows what broke.
fn roboctl(h: &Harness, extra: &[&str]) -> String {
    let bin = ensure_roboctl_built();
    // RobotAgentClient was built from this URL — reuse it so roboctl
    // and the daemon agree on the bind port.
    // Url::to_string adds a trailing slash; trim it so roboctl's URL
    // join doesn't end up with a double slash.
    let url = h.client.base_url().to_string();
    let url = url.trim_end_matches('/').to_string();
    let mut cmd = Command::new(&bin);
    cmd.arg("--url").arg(&url);
    cmd.args(extra);
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn {}: {e}", bin.display()));
    if !out.status.success() {
        panic!(
            "roboctl {extra:?} failed (status={:?})\nstdout:\n{}\nstderr:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
    }
    String::from_utf8(out.stdout).expect("roboctl stdout was not utf-8")
}

#[tokio::test]
async fn roboctl_health_json_matches_daemon() {
    let h = Harness::start().await;
    let stdout = roboctl(&h, &["--format", "json", "health"]);
    let v: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from roboctl health: {e}\n{stdout}"));
    assert_eq!(v["status"], "healthy");
    assert_eq!(v["robotId"], h.robot_id);
    // robotStatus and timestamp must round-trip in camelCase — that's
    // the whole point of this test.
    assert!(v.get("robotStatus").is_some());
    assert!(v.get("timestamp").is_some());
}

#[tokio::test]
async fn roboctl_status_json_returns_robot_dto() {
    let h = Harness::start().await;
    let stdout = roboctl(&h, &["--format", "json", "status"]);
    let v: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from roboctl status: {e}\n{stdout}"));
    assert_eq!(v["id"], h.robot_id);
    // Initial pose comes from the harness env vars.
    assert!((v["location"]["x"].as_f64().unwrap() - 1.5).abs() < 1e-9);
    assert!((v["location"]["y"].as_f64().unwrap() - 2.5).abs() < 1e-9);
    assert_eq!(v["location"]["zone"], "Workshop");
}

#[tokio::test]
async fn roboctl_telemetry_json_includes_joints() {
    let h = Harness::start().await;
    // Wait for the state poller to fill the joint cache (TASK-007 +
    // TASK-046 — runs at 500ms).
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    let stdout = roboctl(&h, &["--format", "json", "telemetry"]);
    let v: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from roboctl telemetry: {e}\n{stdout}"));
    let joints = v["jointStates"]
        .as_array()
        .expect("expected jointStates array");
    assert_eq!(joints.len(), 6);
}

#[tokio::test]
async fn roboctl_history_json_returns_pagination_envelope() {
    let h = Harness::start().await;
    // Issue one command via roboctl so the history isn't empty —
    // exercises both write and read paths through roboctl.
    let _stop = roboctl(&h, &["--format", "json", "stop"]);

    let stdout = roboctl(&h, &["--format", "json", "history", "-n", "5"]);
    let v: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from roboctl history: {e}\n{stdout}"));
    let pag = &v["pagination"];
    assert!(pag.get("page").is_some(), "missing pagination.page");
    assert!(pag.get("pageSize").is_some(), "missing pagination.pageSize");
    assert!(pag.get("totalPages").is_some(), "missing pagination.totalPages");
}

#[tokio::test]
async fn roboctl_move_command_round_trips() {
    let h = Harness::start().await;
    let stdout = roboctl(
        &h,
        &[
            "--format", "json", "move", "3.5", "7.0", "--zone", "Workshop",
        ],
    );
    let v: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from roboctl move: {e}\n{stdout}"));
    assert_eq!(v["robotId"], h.robot_id);
    // RobotCommand serializes the discriminator as `type` (matches the
    // TS server) — this is exactly the kind of rename the test exists
    // to catch.
    assert_eq!(v["type"], "move");
    // The destination payload should round-trip with both fields the
    // CLI sent — this is the wire-format check.
    let dest = &v["payload"]["destination"];
    assert!((dest["x"].as_f64().unwrap() - 3.5).abs() < 1e-9);
    assert!((dest["y"].as_f64().unwrap() - 7.0).abs() < 1e-9);
    assert_eq!(dest["zone"], "Workshop");
}

#[tokio::test]
async fn roboctl_emergency_stop_command_round_trips() {
    let h = Harness::start().await;

    // roboctl emergency-stop POSTs to /api/v1/robots/:id/command with
    // CommandType::EmergencyStop and Critical priority. The daemon
    // logs the command but does NOT toggle the hardware safety state
    // — that flows through POST /safety/estop, by design (mirrors the
    // TS server). This test only verifies the command wire format.
    let stdout = roboctl(
        &h,
        &[
            "--format",
            "json",
            "emergency-stop",
            "--reason",
            "e2e test",
        ],
    );
    let v: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("invalid JSON from roboctl estop: {e}\n{stdout}"));
    assert_eq!(v["type"], "emergency_stop");
    assert_eq!(v["priority"], "critical");
    assert_eq!(v["payload"]["reason"], "e2e test");
}
