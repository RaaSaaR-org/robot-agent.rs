//! Background worker that drains the server-pushed `TaskQueue`.
//!
//! One singleton spawned at startup. Blocks on a `Notify` while the queue
//! is empty; wakes on each enqueue and pops tasks until the queue is
//! drained, then sleeps again.
//!
//! Each task "execution" mirrors the in-memory simulation in the TS
//! `CommandExecutor`: set `current_task_id` / `current_task_name` on the
//! shared robot state, wait briefly to model the action duration (with
//! `wait` actions honouring their `durationMs`), and clear the slot. Real
//! arm motion happens through the skill runner (TASK-051), not here.
//!
//! Cancellation mid-execution works by the HTTP handler clearing the
//! `current` slot in the queue; the worker checks `current_is()` between
//! iterations and silently drops a task that was cleared out from under
//! it.

use std::time::Duration;

use tokio::task::JoinHandle;
use tracing::{debug, info};

use crate::api::AppState;
use crate::util::time::iso8601_now;

/// Spawn the worker. Never exits.
pub fn spawn_task_worker(app: AppState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let notify = app.tasks.notify_handle();
        info!("task queue worker started");
        loop {
            notify.notified().await;
            while let Some(task) = app.tasks.pop_for_execution().await {
                let task_id = task.id.clone();
                debug!(task_id = %task_id, instruction = %task.instruction, "executing task");

                {
                    let mut s = app.state.write().await;
                    s.current_task_id = Some(task_id.clone());
                    s.current_task_name = Some(task.instruction.clone());
                    s.updated_at = iso8601_now();
                }

                // Simulate the action. Wait actions get their durationMs
                // honoured; everything else returns "instantly" (50ms) like
                // the TS in-memory simulation.
                let duration = match task.action_type {
                    robot_agent_api::types::TaskActionType::Wait => task
                        .action_config
                        .get("durationMs")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1_000),
                    _ => 50,
                };
                tokio::time::sleep(Duration::from_millis(duration)).await;

                // If cancel() cleared the current slot under us, drop the
                // task silently — the cancellation already returned 200 to
                // the caller.
                if app.tasks.current_is(&task_id).await {
                    app.tasks.complete().await;
                }

                {
                    let mut s = app.state.write().await;
                    if s.current_task_id.as_deref() == Some(task_id.as_str()) {
                        s.current_task_id = None;
                        s.current_task_name = None;
                        s.updated_at = iso8601_now();
                    }
                }
            }
        }
    })
}
