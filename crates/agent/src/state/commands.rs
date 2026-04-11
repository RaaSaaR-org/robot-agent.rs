//! In-memory ring buffer of recently-executed commands.
//!
//! Matches the TS `CommandExecutor.commandHistory` behavior: newest-first,
//! capped at 100. Writers are the command handler (TASK-010); readers will
//! be the `GET /commands` handler when it lands (currently TASK-044 deferred).

use std::collections::VecDeque;
use std::sync::Arc;

use robot_agent_api::types::RobotCommand;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct CommandLog {
    inner: Arc<Mutex<VecDeque<RobotCommand>>>,
    capacity: usize,
}

#[allow(dead_code)] // snapshot() consumed by TASK-044 (commands list handler)
impl CommandLog {
    pub fn new() -> Self {
        Self::with_capacity(100)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(VecDeque::with_capacity(capacity))),
            capacity,
        }
    }

    /// Push a command at the front and trim to capacity.
    pub async fn push(&self, cmd: RobotCommand) {
        let mut q = self.inner.lock().await;
        q.push_front(cmd);
        while q.len() > self.capacity {
            q.pop_back();
        }
    }

    /// Snapshot the entire log, newest first.
    pub async fn snapshot(&self) -> Vec<RobotCommand> {
        self.inner.lock().await.iter().cloned().collect()
    }
}

impl Default for CommandLog {
    fn default() -> Self {
        Self::new()
    }
}
