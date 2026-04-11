//! In-memory FIFO task queue with priority sort.
//!
//! Mirrors the TS `TaskQueue` from `robot-agent/src/robot/TaskQueue.ts`:
//! max 5 entries, `critical > high > normal > low`. This module owns the
//! **data**; the background worker that drains the queue lives in
//! `crate::loops::task_worker`.

use std::collections::VecDeque;
use std::sync::Arc;

use robot_agent_api::types::{CommandPriority, PushedTask, RobotStatus};
use tokio::sync::{Mutex, Notify};

#[derive(Clone)]
pub struct TaskQueue {
    inner: Arc<Mutex<TaskQueueInner>>,
    notify: Arc<Notify>,
    max_size: usize,
}

struct TaskQueueInner {
    items: VecDeque<PushedTask>,
    current: Option<PushedTask>,
}

#[derive(Debug, PartialEq)]
pub enum CancelResult {
    Cancelled,
    NotFound,
}

impl TaskQueue {
    pub fn new() -> Self {
        Self::with_capacity(5)
    }

    pub fn with_capacity(max_size: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(TaskQueueInner {
                items: VecDeque::new(),
                current: None,
            })),
            notify: Arc::new(Notify::new()),
            max_size,
        }
    }

    /// Worker uses this to wait for new tasks.
    pub fn notify_handle(&self) -> Arc<Notify> {
        self.notify.clone()
    }

    /// Try to enqueue. Returns `false` if the queue is full or the robot is
    /// in a state that can't accept tasks.
    pub async fn try_accept(&self, task: PushedTask, robot_status: RobotStatus) -> bool {
        if matches!(robot_status, RobotStatus::Error | RobotStatus::Maintenance) {
            return false;
        }
        let mut q = self.inner.lock().await;
        if q.items.len() >= self.max_size {
            return false;
        }
        q.items.push_back(task);
        sort_by_priority(&mut q.items);
        drop(q);
        self.notify.notify_one();
        true
    }

    /// `(queue items, currently running task)`.
    pub async fn snapshot(&self) -> (Vec<PushedTask>, Option<PushedTask>) {
        let q = self.inner.lock().await;
        (q.items.iter().cloned().collect(), q.current.clone())
    }

    pub async fn len(&self) -> usize {
        self.inner.lock().await.items.len()
    }

    /// Cancel by id. Removes from the pending queue OR clears the current
    /// task slot — the worker checks `current` between iterations and will
    /// stop running a task that's been cleared from under it.
    pub async fn cancel(&self, task_id: &str) -> CancelResult {
        let mut q = self.inner.lock().await;
        if q.current.as_ref().map(|t| t.id.as_str()) == Some(task_id) {
            q.current = None;
            return CancelResult::Cancelled;
        }
        if let Some(pos) = q.items.iter().position(|t| t.id == task_id) {
            q.items.remove(pos);
            return CancelResult::Cancelled;
        }
        CancelResult::NotFound
    }

    /// Worker: pop the next task and mark it as current. Returns `None`
    /// when the queue is empty.
    pub async fn pop_for_execution(&self) -> Option<PushedTask> {
        let mut q = self.inner.lock().await;
        let task = q.items.pop_front()?;
        q.current = Some(task.clone());
        Some(task)
    }

    /// Worker: clear the `current` slot once the task is done.
    pub async fn complete(&self) {
        self.inner.lock().await.current = None;
    }

    /// Worker: did `cancel()` clear the slot under us mid-execution?
    pub async fn current_is(&self, task_id: &str) -> bool {
        self.inner
            .lock()
            .await
            .current
            .as_ref()
            .map(|t| t.id.as_str())
            == Some(task_id)
    }
}

impl Default for TaskQueue {
    fn default() -> Self {
        Self::new()
    }
}

fn sort_by_priority(items: &mut VecDeque<PushedTask>) {
    let mut v: Vec<PushedTask> = items.drain(..).collect();
    // Stable sort: equal priorities preserve insertion order (FIFO).
    v.sort_by(|a, b| priority_weight(&b.priority).cmp(&priority_weight(&a.priority)));
    items.extend(v);
}

fn priority_weight(p: &CommandPriority) -> u8 {
    match p {
        CommandPriority::Critical => 4,
        CommandPriority::High => 3,
        CommandPriority::Normal => 2,
        CommandPriority::Low => 1,
    }
}
