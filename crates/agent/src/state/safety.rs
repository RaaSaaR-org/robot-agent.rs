//! Mutable safety state shared between HTTP handlers and the watchdog loop.
//!
//! The full `SafetyStatus` DTO is built on demand from this struct in the
//! GET /safety handler, sourcing speed / force limits from the parsed
//! embodiment YAML so editing `so101.yaml` automatically flows through to
//! the wire response.
//!
//! The ISO 10218-1 heartbeat watchdog that triggers e-stop on missing
//! server pings lives in `crate::loops::safety_watchdog` — this module
//! owns only the state it reads and writes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use robot_agent_api::types::{
    EStopState, EStopStatus, EStopTrigger, OperatingMode, SafetyStatus,
};
use tokio::sync::RwLock;

use crate::embodiment::Embodiment;
use crate::util::time::iso8601_now;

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

    /// Build the full `SafetyStatus` DTO matching the TS wire format. Limits
    /// are sourced from the parsed embodiment YAML so updating the YAML
    /// automatically flows through to the wire response.
    pub async fn snapshot(&self, embodiment: &Embodiment) -> SafetyStatus {
        let s = self.inner.read().await;
        SafetyStatus {
            estop: s.estop.clone(),
            operating_mode: s.operating_mode.clone(),
            server_connected: s.server_connected,
            last_server_heartbeat: s.last_server_heartbeat.clone(),
            current_force: None,
            current_speed: 0.0,
            active_force_limit: embodiment.safety.force_limit,
            active_speed_limit: embodiment.safety.max_speed,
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
        triggered_by: EStopTrigger,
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
