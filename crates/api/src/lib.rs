//! Shared API types and HTTP client for the robot-agent.rs ecosystem.
//!
//! Both the `robot_agent` daemon and the `roboctl` CLI depend on this crate
//! so the wire format never drifts between server and client.
//!
//! Stub crate — populated by TASK-001 (types) and TASK-002 (client).

pub mod client;
pub mod types;
