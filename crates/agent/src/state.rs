//! Shared in-memory robot state.
//!
//! All axum handlers share a single `Arc<RwLock<Robot>>` so reads (telemetry,
//! GET /robots/:id) and writes (hardware polling loop, command execution) can
//! happen concurrently. The state mirrors what `so101_sidecar.py` reports;
//! there is no simulation tick — see TASK-042 for the dead-code rationale.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use robot_agent_api::types::{
    CommandPriority, EStopState, EStopStatus, OperatingMode, PushedTask, Robot, RobotCommand,
    RobotLocation, RobotStatus, SafetyStatus,
};
use tokio::sync::{Mutex, Notify, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::config::Config;

/// Cheaply-cloneable handle to the shared robot state. Clones share the
/// underlying `Arc`, so all handlers see the same data.
#[derive(Clone)]
pub struct SharedState {
    inner: Arc<RwLock<Robot>>,
}

#[allow(dead_code)] // helpers consumed by TASK-007/009/010/017
impl SharedState {
    /// Wrap an initial `Robot` value in the shared lock.
    pub fn new(initial: Robot) -> Self {
        Self {
            inner: Arc::new(RwLock::new(initial)),
        }
    }

    /// Build the initial `Robot` from process configuration. Status starts
    /// `Online` (the daemon is up; the polling loop will downgrade if the
    /// sidecar is unreachable). Battery is `None` because SO-101 is AC-powered.
    pub fn from_config(config: &Config) -> Self {
        let now = iso8601_now();
        let robot = Robot {
            id: config.robot_id.clone(),
            name: config.robot_name.clone(),
            model: config.robot_model.clone(),
            serial_number: None,
            status: RobotStatus::Online,
            battery_level: None,
            location: RobotLocation {
                x: config.initial_x,
                y: config.initial_y,
                z: None,
                floor: if config.initial_floor.is_empty() {
                    None
                } else {
                    Some(config.initial_floor.clone())
                },
                zone: if config.initial_zone.is_empty() {
                    None
                } else {
                    Some(config.initial_zone.clone())
                },
                heading: None,
            },
            last_seen: now.clone(),
            current_task_id: None,
            current_task_name: None,
            capabilities: Vec::new(),
            firmware: None,
            ip_address: None,
            metadata: None,
            created_at: now.clone(),
            updated_at: now,
        };
        Self::new(robot)
    }

    /// Acquire a read guard. Hold for the shortest possible time.
    pub async fn read(&self) -> RwLockReadGuard<'_, Robot> {
        self.inner.read().await
    }

    /// Acquire a write guard.
    pub async fn write(&self) -> RwLockWriteGuard<'_, Robot> {
        self.inner.write().await
    }

    /// Read-then-clone helper for the common "I just need a snapshot" pattern
    /// (e.g. JSON serialization in a handler). Refreshes `last_seen` to
    /// "now" first — the act of being read implies the daemon is alive.
    /// Matches the TS `RobotStateManager.getRobotInterface()` behavior so
    /// the server's freshness check works even when no sidecar is connected.
    /// Drops the lock immediately after the clone.
    pub async fn snapshot(&self) -> Robot {
        let now = iso8601_now();
        let mut w = self.inner.write().await;
        w.last_seen = now;
        w.clone()
    }
}

/// In-memory ring buffer of recently-executed commands. Matches the TS
/// `CommandExecutor.commandHistory` behavior: newest-first, capped at 100.
/// Shared by the command handler (TASK-010) and the command-list handler
/// (TASK-011).
#[derive(Clone)]
pub struct CommandLog {
    inner: Arc<Mutex<VecDeque<RobotCommand>>>,
    capacity: usize,
}

#[allow(dead_code)] // snapshot() consumed by TASK-011 (commands list handler)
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

/// In-memory FIFO task queue with priority sort. Mirrors the TS
/// `TaskQueue` from `robot-agent/src/robot/TaskQueue.ts` — max 5 entries,
/// `critical > high > normal > low`. The background worker (started in
/// `main.rs`) drains it sequentially.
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

#[allow(dead_code)] // helpers consumed by handlers (TASK-011) and the worker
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

    pub fn max_size(&self) -> usize {
        self.max_size
    }

    /// Worker uses this to wait for new tasks.
    pub fn notify_handle(&self) -> Arc<Notify> {
        self.notify.clone()
    }

    /// Try to enqueue. Returns `false` if the queue is full or the robot is
    /// in a state that can't accept tasks.
    pub async fn try_accept(
        &self,
        task: PushedTask,
        robot_status: RobotStatus,
    ) -> bool {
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

/// Mutable safety state shared between handlers and the watchdog (TASK-018).
/// The full `SafetyStatus` DTO is built on demand from this struct in the
/// GET /safety handler so the wire shape stays in sync with the TS response.
#[derive(Clone)]
pub struct SafetyState {
    inner: Arc<RwLock<SafetyStateInner>>,
}

#[derive(Clone)]
struct SafetyStateInner {
    estop: EStopState,
    operating_mode: OperatingMode,
    /// ISO 8601 string for the wire format.
    last_server_heartbeat: Option<String>,
    /// Monotonic timestamp for the watchdog. Matches
    /// `last_server_heartbeat` but stored as `Instant` so age math is
    /// trivial and unaffected by wall-clock jumps.
    last_server_heartbeat_at: Option<Instant>,
    server_connected: bool,
    warnings: Vec<String>,
}

impl SafetyState {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(SafetyStateInner {
                estop: armed_estop(),
                operating_mode: OperatingMode::Automatic,
                last_server_heartbeat: None,
                last_server_heartbeat_at: None,
                server_connected: false,
                warnings: Vec::new(),
            })),
        }
    }

    /// Snapshot the e-stop sub-state.
    pub async fn estop(&self) -> EStopState {
        self.inner.read().await.estop.clone()
    }

    /// Build the full `SafetyStatus` DTO matching the TS wire format. Static
    /// limit / health values are placeholders until the safety monitor
    /// (TASK-018) populates them; shadow testing only needs the shape.
    pub async fn snapshot(&self) -> SafetyStatus {
        let s = self.inner.read().await;
        SafetyStatus {
            estop: s.estop.clone(),
            operating_mode: s.operating_mode.clone(),
            server_connected: s.server_connected,
            last_server_heartbeat: s.last_server_heartbeat.clone(),
            current_force: None,
            current_speed: 0.0,
            active_force_limit: 50.0, // matches so101.yaml safety.force_limit
            active_speed_limit: 0.5,  // matches so101.yaml safety.max_speed
            system_healthy: !matches!(s.estop.status, EStopStatus::Triggered),
            warnings: s.warnings.clone(),
            last_check_timestamp: iso8601_now(),
        }
    }

    /// Record a server heartbeat. Server connectivity flips to `true` on the
    /// first heartbeat and stays there until the watchdog clears it after a
    /// timeout.
    pub async fn record_heartbeat(&self) -> String {
        let now = iso8601_now();
        let mut s = self.inner.write().await;
        s.last_server_heartbeat = Some(now.clone());
        s.last_server_heartbeat_at = Some(Instant::now());
        s.server_connected = true;
        now
    }

    /// Age since the last heartbeat. `None` if no heartbeat has ever been
    /// received — the watchdog treats this as "in grace period" and does
    /// not trigger, so a fresh daemon without a connected server doesn't
    /// spurious-e-stop itself at T+30s.
    pub async fn heartbeat_age(&self) -> Option<Duration> {
        self.inner
            .read()
            .await
            .last_server_heartbeat_at
            .map(|t| t.elapsed())
    }

    /// Whether the e-stop is currently latched.
    pub async fn is_triggered(&self) -> bool {
        matches!(
            self.inner.read().await.estop.status,
            EStopStatus::Triggered
        )
    }

    /// Clear the `server_connected` flag. Called by the watchdog on timeout
    /// so the next heartbeat is treated as a fresh reconnection.
    pub async fn mark_server_disconnected(&self) {
        let mut s = self.inner.write().await;
        s.server_connected = false;
    }

    /// Trigger an e-stop. Idempotent: re-triggering an already-triggered
    /// e-stop just refreshes the timestamp/reason fields.
    pub async fn trigger_estop(
        &self,
        triggered_by: robot_agent_api::types::EStopTrigger,
        reason: String,
    ) -> EStopState {
        let mut s = self.inner.write().await;
        s.estop = EStopState {
            status: EStopStatus::Triggered,
            triggered_at: Some(iso8601_now()),
            triggered_by: Some(triggered_by),
            reason: Some(reason),
            stop_category: 1,
            requires_manual_reset: true,
        };
        s.estop.clone()
    }

    /// Reset the e-stop. Returns `Some` on success, `None` if reset is
    /// refused (placeholder hook — currently always succeeds; the real
    /// safety monitor will gate this on physical conditions).
    pub async fn reset_estop(&self) -> Option<EStopState> {
        let mut s = self.inner.write().await;
        if !matches!(s.estop.status, EStopStatus::Triggered) {
            // Already armed — idempotent success.
            return Some(s.estop.clone());
        }
        s.estop = armed_estop();
        Some(s.estop.clone())
    }
}

impl Default for SafetyState {
    fn default() -> Self {
        Self::new()
    }
}

fn armed_estop() -> EStopState {
    EStopState {
        status: EStopStatus::Armed,
        triggered_at: None,
        triggered_by: None,
        reason: None,
        stop_category: 1,
        requires_manual_reset: false,
    }
}

/// Format `now` as an RFC 3339 / ISO 8601 UTC string. We avoid pulling in
/// `chrono` for this — the wire format only needs second-precision strings.
pub(crate) fn iso8601_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // Convert seconds-since-epoch into Y-M-DTH:M:SZ. Good enough for a
    // last_seen timestamp; if a handler ever needs sub-second resolution we
    // can add chrono then.
    format_unix_secs(secs)
}

fn format_unix_secs(mut secs: u64) -> String {
    // Days from 1970-01-01.
    let days = (secs / 86_400) as i64;
    secs %= 86_400;
    let h = secs / 3_600;
    let m = (secs % 3_600) / 60;
    let s = secs % 60;
    let (y, mo, d) = days_to_ymd(days);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// Civil-from-days algorithm (Howard Hinnant, public domain).
fn days_to_ymd(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = doy - (153 * mp + 2) / 5 + 1; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 }; // [1, 12]
    let y = y + (m <= 2) as i64;
    (y as i32, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> Config {
        Config {
            port: 41243,
            robot_id: "test-001".into(),
            robot_name: "Test".into(),
            robot_model: "SO-101".into(),
            robot_type: "so101".into(),
            robot_class: "lightweight".into(),
            robot_description: "test".into(),
            max_payload_kg: 0.5,
            server_url: "http://server:3001".into(),
            public_url: "http://pi:41243".into(),
            hardware_sidecar_url: "http://localhost:8765".into(),
            vla_server_url: None,
            initial_x: 1.5,
            initial_y: 2.5,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    #[tokio::test]
    async fn from_config_seeds_identity_and_pose() {
        let state = SharedState::from_config(&test_config());
        let r = state.snapshot().await;
        assert_eq!(r.id, "test-001");
        assert_eq!(r.model, "SO-101");
        assert_eq!(r.status, RobotStatus::Online);
        assert_eq!(r.battery_level, None); // SO-101 is AC-powered
        assert_eq!(r.location.x, 1.5);
        assert_eq!(r.location.zone.as_deref(), Some("Workshop"));
        assert_eq!(r.location.floor.as_deref(), Some("1"));
    }

    #[tokio::test]
    async fn empty_zone_floor_become_none() {
        let mut cfg = test_config();
        cfg.initial_zone = String::new();
        cfg.initial_floor = String::new();
        let state = SharedState::from_config(&cfg);
        let r = state.snapshot().await;
        assert_eq!(r.location.zone, None);
        assert_eq!(r.location.floor, None);
    }

    #[tokio::test]
    async fn concurrent_readers_with_writer_no_deadlock() {
        let state = SharedState::from_config(&test_config());

        // Spawn 10 readers and 1 writer. The writer flips status to Busy;
        // every reader either sees Online or Busy, never panics, and they
        // all complete.
        let mut handles = Vec::new();
        for _ in 0..10 {
            let s = state.clone();
            handles.push(tokio::spawn(async move {
                for _ in 0..50 {
                    let snap = s.snapshot().await;
                    assert!(matches!(
                        snap.status,
                        RobotStatus::Online | RobotStatus::Busy
                    ));
                    tokio::task::yield_now().await;
                }
            }));
        }
        let writer = {
            let s = state.clone();
            tokio::spawn(async move {
                for _ in 0..20 {
                    {
                        let mut w = s.write().await;
                        w.status = RobotStatus::Busy;
                    }
                    tokio::task::yield_now().await;
                    {
                        let mut w = s.write().await;
                        w.status = RobotStatus::Online;
                    }
                    tokio::task::yield_now().await;
                }
            })
        };

        for h in handles {
            h.await.unwrap();
        }
        writer.await.unwrap();
    }

    #[tokio::test]
    async fn write_is_visible_to_subsequent_read() {
        let state = SharedState::from_config(&test_config());
        {
            let mut w = state.write().await;
            w.name = "Renamed".into();
        }
        let r = state.read().await;
        assert_eq!(r.name, "Renamed");
    }

    #[test]
    fn iso8601_format_shape() {
        let s = format_unix_secs(0);
        assert_eq!(s, "1970-01-01T00:00:00Z");
        // 2026-04-11 00:00:00 UTC = 1_775_865_600
        let s = format_unix_secs(1_775_865_600);
        assert_eq!(s, "2026-04-11T00:00:00Z");
    }
}
