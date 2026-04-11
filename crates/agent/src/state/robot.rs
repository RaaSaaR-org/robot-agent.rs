//! Canonical `Robot` snapshot shared across handlers and background loops.
//!
//! Wraps the public `robot_agent_api::types::Robot` DTO in an
//! `Arc<RwLock>`. The act of being read implies the daemon is alive, so
//! `snapshot()` refreshes `last_seen` on every call — matches the TS
//! `RobotStateManager.getRobotInterface()` behavior and means the RMS
//! server's freshness check stays green even when no sidecar is connected.

use std::sync::Arc;

use robot_agent_api::types::{Robot, RobotLocation, RobotStatus};
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::config::Config;
use crate::util::time::iso8601_now;

/// Cheaply-cloneable handle to the shared robot state. Clones share the
/// underlying `Arc`, so all handlers see the same data.
#[derive(Clone)]
pub struct SharedState {
    inner: Arc<RwLock<Robot>>,
}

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
}
