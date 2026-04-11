//! `SkillRegistry` — owns the one-at-a-time skill run lifecycle.
//!
//! Only one skill can run at a time (matches the TS
//! `skillExecutorRegistry` behavior). `start` returns [`StartError::Busy`]
//! if another skill is already running; `abort` sets the abort flag and
//! briefly waits for the runner task to exit cleanly.
//!
//! The registry does **not** spawn `run_skill` itself — that's
//! `start()`'s job. It does hold the `JoinHandle` and the abort flag so
//! the HTTP handler can await completion or trigger abort from a
//! different request.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::timeout;

use crate::skills::runner::{run_skill, SkillContext, SkillResult, SkillStatus, SkillTask};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartError {
    /// A skill is already running (by any id).
    Busy { running_skill_id: String },
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::Busy { running_skill_id } => write!(
                f,
                "another skill is already running: {running_skill_id}"
            ),
        }
    }
}

impl std::error::Error for StartError {}

/// Snapshot of the registry for `GET /vla` and `GET /vla/status` handlers.
#[derive(Debug, Clone)]
pub enum SkillRunState {
    Idle,
    Running {
        skill_id: String,
        started_at: Instant,
    },
}

/// Max wall time `abort()` waits for a running skill to exit after
/// setting the flag. The runner checks abort on every iteration, so
/// 500ms is ~2.5 control ticks — plenty for a clean exit.
const ABORT_WAIT: Duration = Duration::from_millis(500);

/// One-slot skill registry.
#[derive(Clone)]
pub struct SkillRegistry {
    inner: Arc<Mutex<RegistryInner>>,
}

struct RegistryInner {
    current: Option<CurrentSkill>,
}

struct CurrentSkill {
    skill_id: String,
    abort: Arc<AtomicBool>,
    join: JoinHandle<SkillResult>,
    started_at: Instant,
}

impl Default for SkillRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SkillRegistry {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(RegistryInner { current: None })),
        }
    }

    /// Spawn a skill run. Returns [`StartError::Busy`] if another skill
    /// is already running. The caller can then `await_current` to block
    /// for the final result.
    pub async fn start(
        &self,
        ctx: SkillContext,
        task: SkillTask,
    ) -> Result<(), StartError> {
        let mut inner = self.inner.lock().await;
        if let Some(cur) = inner.current.as_ref() {
            // If the task exited but hasn't been reaped, clear the slot
            // so a new start can proceed. The caller gets the stale
            // result by awaiting the handle — we intentionally discard
            // it here since it has nowhere to flow.
            if cur.join.is_finished() {
                inner.current = None;
            } else {
                return Err(StartError::Busy {
                    running_skill_id: cur.skill_id.clone(),
                });
            }
        }

        let abort = Arc::new(AtomicBool::new(false));
        let abort_for_task = abort.clone();
        let skill_id = task.skill_id.clone();
        let started_at = Instant::now();
        let join = tokio::spawn(async move { run_skill(ctx, task, abort_for_task).await });

        inner.current = Some(CurrentSkill {
            skill_id,
            abort,
            join,
            started_at,
        });
        Ok(())
    }

    /// Block until the currently-running skill completes and return its
    /// result. Returns `None` if nothing is running.
    ///
    /// Leaves the slot empty after the await returns, so a fresh
    /// `start` can proceed.
    pub async fn await_current(&self) -> Option<SkillResult> {
        let cur = {
            let mut inner = self.inner.lock().await;
            inner.current.take()
        }?;
        match cur.join.await {
            Ok(result) => Some(result),
            Err(e) => Some(SkillResult {
                status: SkillStatus::Failed,
                steps: 0,
                duration_ms: cur.started_at.elapsed().as_millis() as u64,
                last_action: None,
                error: Some(format!("skill task panicked: {e}")),
            }),
        }
    }

    /// Set the abort flag on the currently-running skill and wait up
    /// to `ABORT_WAIT` for it to exit. Returns the skill's final
    /// result (Aborted on a clean exit), or `None` if nothing was
    /// running.
    pub async fn abort(&self, skill_id: &str) -> Option<SkillResult> {
        let cur = {
            let mut inner = self.inner.lock().await;
            match inner.current.as_ref() {
                Some(c) if c.skill_id == skill_id => inner.current.take()?,
                _ => return None,
            }
        };
        cur.abort.store(true, Ordering::Relaxed);
        match timeout(ABORT_WAIT, cur.join).await {
            Ok(Ok(result)) => Some(result),
            Ok(Err(e)) => Some(SkillResult {
                status: SkillStatus::Failed,
                steps: 0,
                duration_ms: cur.started_at.elapsed().as_millis() as u64,
                last_action: None,
                error: Some(format!("skill task panicked during abort: {e}")),
            }),
            Err(_elapsed) => {
                // Runner didn't exit in time. The JoinHandle is dropped
                // here, which detaches the task — it'll keep running
                // until it notices the flag. Return a best-effort
                // Aborted status.
                Some(SkillResult {
                    status: SkillStatus::Aborted,
                    steps: 0,
                    duration_ms: cur.started_at.elapsed().as_millis() as u64,
                    last_action: None,
                    error: Some(
                        "abort timeout — runner detached, may still be executing".to_string(),
                    ),
                })
            }
        }
    }

    /// Snapshot for status handlers. Returns `Idle` if nothing is
    /// running, or `Running { skill_id, started_at }` otherwise. Also
    /// reaps finished tasks so long-lived daemons don't leak.
    pub async fn state(&self) -> SkillRunState {
        let mut inner = self.inner.lock().await;
        if let Some(cur) = inner.current.as_ref() {
            if cur.join.is_finished() {
                inner.current = None;
                return SkillRunState::Idle;
            }
            return SkillRunState::Running {
                skill_id: cur.skill_id.clone(),
                started_at: cur.started_at,
            };
        }
        SkillRunState::Idle
    }

    /// `true` if a skill is running right now. Convenience for tests.
    #[cfg(test)]
    pub async fn is_running(&self) -> bool {
        matches!(self.state().await, SkillRunState::Running { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clients::sidecar::SidecarClient;
    use crate::clients::vla_server::VlaServerClient;
    use crate::embodiment::load_so101;
    use crate::state::SafetyState;
    use serde_json::json;
    use wiremock::matchers::{method, path, path_regex};
    use wiremock::{Mock, MockServer, ResponseTemplate};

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
                    [0.15, 0.15, 0.15, 0.15, 0.15, 0.15],
                    [0.20, 0.20, 0.20, 0.20, 0.20, 0.20],
                    [0.25, 0.25, 0.25, 0.25, 0.25, 0.25]
                ],
                "timestamp": 0.0,
                "inference_time_ms": 5.0
            })))
            .mount(&server)
            .await;
        server
    }

    fn ctx(sidecar: &MockServer, vla: &MockServer) -> SkillContext {
        SkillContext {
            sidecar: SidecarClient::new(&sidecar.uri()).unwrap(),
            vla: VlaServerClient::new(&vla.uri()).unwrap(),
            safety_state: SafetyState::new(),
            embodiment: Arc::new(load_so101().unwrap()),
        }
    }

    fn short_task(id: &str, max_steps: u32) -> SkillTask {
        SkillTask {
            skill_id: id.into(),
            task_prompt: "p".into(),
            max_steps,
            timeout: Duration::from_secs(5),
        }
    }

    #[tokio::test]
    async fn start_then_await_completes_and_clears_slot() {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let reg = SkillRegistry::new();
        reg.start(ctx(&sidecar, &vla), short_task("s1", 3)).await.unwrap();
        assert!(reg.is_running().await);
        let r = reg.await_current().await.unwrap();
        assert_eq!(r.status, SkillStatus::Completed);
        assert_eq!(r.steps, 3);
        assert!(!reg.is_running().await);
    }

    #[tokio::test]
    async fn second_start_while_running_is_busy() {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let reg = SkillRegistry::new();
        reg.start(ctx(&sidecar, &vla), short_task("s1", 100))
            .await
            .unwrap();
        let err = reg
            .start(ctx(&sidecar, &vla), short_task("s2", 1))
            .await
            .unwrap_err();
        match err {
            StartError::Busy { running_skill_id } => assert_eq!(running_skill_id, "s1"),
        }
        // Clean up.
        reg.abort("s1").await;
    }

    #[tokio::test]
    async fn abort_sets_flag_and_returns_aborted_status() {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let reg = SkillRegistry::new();
        reg.start(ctx(&sidecar, &vla), short_task("s1", 100))
            .await
            .unwrap();
        // Let one tick happen, then abort.
        tokio::time::sleep(Duration::from_millis(250)).await;
        let r = reg.abort("s1").await.unwrap();
        assert_eq!(r.status, SkillStatus::Aborted);
        assert!(r.steps < 100);
        assert!(!reg.is_running().await);
    }

    #[tokio::test]
    async fn abort_with_wrong_id_returns_none() {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let reg = SkillRegistry::new();
        reg.start(ctx(&sidecar, &vla), short_task("s1", 100))
            .await
            .unwrap();
        let r = reg.abort("other").await;
        assert!(r.is_none());
        // s1 should still be running.
        assert!(reg.is_running().await);
        reg.abort("s1").await;
    }

    #[tokio::test]
    async fn state_reports_running_skill() {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let reg = SkillRegistry::new();
        assert!(matches!(reg.state().await, SkillRunState::Idle));
        reg.start(ctx(&sidecar, &vla), short_task("abc", 100))
            .await
            .unwrap();
        match reg.state().await {
            SkillRunState::Running { skill_id, .. } => assert_eq!(skill_id, "abc"),
            SkillRunState::Idle => panic!("expected Running"),
        }
        reg.abort("abc").await;
    }

    #[tokio::test]
    async fn restart_after_completion_works() {
        let sidecar = stub_sidecar().await;
        let vla = stub_vla().await;
        let reg = SkillRegistry::new();

        reg.start(ctx(&sidecar, &vla), short_task("s1", 2)).await.unwrap();
        let r1 = reg.await_current().await.unwrap();
        assert_eq!(r1.status, SkillStatus::Completed);

        // Second start should not be Busy.
        reg.start(ctx(&sidecar, &vla), short_task("s2", 2)).await.unwrap();
        let r2 = reg.await_current().await.unwrap();
        assert_eq!(r2.status, SkillStatus::Completed);
    }
}
