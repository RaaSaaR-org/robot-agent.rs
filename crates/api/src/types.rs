//! REST DTOs shared by the daemon (`crates/agent`) and the CLI (`crates/roboctl`).
//!
//! These types are the single source of truth for the wire format between the
//! NeoDEM server, the robot-agent daemon, and roboctl. Field names match the
//! existing TypeScript implementation in `robot-management-system/robot-agent/`
//! exactly (camelCase on the wire, snake_case in Rust via serde rename).
//!
//! Scope: only the endpoints actually used in production. Security/attestation
//! (CRA), federated learning, A2A executor, and WebSocket telemetry are
//! intentionally excluded — see `TASK-034`..`TASK-042` for the rationale.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Robot core
// ---------------------------------------------------------------------------

/// Operational status of a robot. Maps to TS `RobotStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RobotStatus {
    Online,
    Offline,
    Busy,
    Error,
    Charging,
    Maintenance,
}

/// Power source for a robot. SO-101 reports `AcPowered` (battery is `None`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    Battery,
    AcPowered,
}

/// Physical robot family/embodiment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RobotType {
    H1,
    G1,
    So101,
    Generic,
}

/// 2D-with-floor location of a robot in the facility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotLocation {
    pub x: f64,
    pub y: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<f64>,
}

/// Per-joint runtime state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JointState {
    pub name: String,
    /// Position in radians.
    pub position: f64,
    /// Velocity in rad/s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub velocity: Option<f64>,
    /// Effort/torque.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<f64>,
}

/// Joint configuration loaded from an embodiment YAML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JointConfig {
    pub name: String,
    pub axis: String,
    pub limit_lower: f64,
    pub limit_upper: f64,
    pub default_position: f64,
}

/// Top-level robot record. Mirrors TS `Robot`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Robot {
    pub id: String,
    pub name: String,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub serial_number: Option<String>,
    pub status: RobotStatus,
    /// `null` for AC-powered robots like SO-101.
    pub battery_level: Option<f64>,
    pub location: RobotLocation,
    /// ISO 8601 timestamp.
    pub last_seen: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_task_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_task_name: Option<String>,
    pub capabilities: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ip_address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<HashMap<String, Value>>,
    pub created_at: String,
    pub updated_at: String,
}

// ---------------------------------------------------------------------------
// Telemetry
// ---------------------------------------------------------------------------

/// Snapshot of robot health + sensor readings. Mirrors TS `RobotTelemetry`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotTelemetry {
    pub robot_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub robot_type: Option<RobotType>,
    pub battery_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_voltage: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battery_temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_source: Option<PowerSource>,
    pub cpu_usage: f64,
    pub memory_usage: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_usage: Option<f64>,
    pub temperature: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub humidity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    pub sensors: HashMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joint_states: Option<Vec<JointState>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<String>>,
    pub timestamp: String,
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandType {
    Move,
    Stop,
    Pickup,
    Drop,
    Charge,
    ReturnHome,
    EmergencyStop,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandPriority {
    Low,
    Normal,
    High,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandStatus {
    Pending,
    Executing,
    Completed,
    Failed,
    Cancelled,
}

/// Body for `POST /api/v1/robots/:id/command`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotCommandRequest {
    #[serde(rename = "type")]
    pub command_type: CommandType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payload: Option<HashMap<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<CommandPriority>,
}

/// Persisted command record (returned in command history).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RobotCommand {
    pub id: String,
    pub robot_id: String,
    #[serde(rename = "type")]
    pub command_type: CommandType,
    pub payload: HashMap<String, Value>,
    pub status: CommandStatus,
    pub priority: CommandPriority,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<HashMap<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

/// Synchronous result of executing a command (returned by sidecar).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandResult {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_time: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<HashMap<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub page: u32,
    pub page_size: u32,
    pub total: u32,
    pub total_pages: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandListResponse {
    pub commands: Vec<RobotCommand>,
    pub pagination: Pagination,
}

// ---------------------------------------------------------------------------
// Tasks (server -> robot push queue)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskActionType {
    MoveToLocation,
    PickupObject,
    DropObject,
    Wait,
    Inspect,
    Charge,
    ReturnHome,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskSource {
    Process,
    Command,
    Manual,
}

/// Task pushed by the server to a robot's queue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushedTask {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process_instance_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_instance_id: Option<String>,
    pub action_type: TaskActionType,
    pub action_config: HashMap<String, Value>,
    pub instruction: String,
    pub priority: CommandPriority,
    pub source: TaskSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskQueueResponse {
    pub robot_id: String,
    pub tasks: Vec<PushedTask>,
    pub queue_length: u32,
    pub current_task: Option<PushedTask>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskAcceptedResponse {
    pub task_id: String,
    pub status: String,
    pub message: String,
    pub queue_position: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskCancelledResponse {
    pub task_id: String,
    pub status: String,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Skills
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillExecuteRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<HashMap<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub linked_model_version_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillExecuteOutput {
    pub stub: bool,
    pub skill_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_name: Option<String>,
    pub linked_model_version_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillExecuteResponse {
    pub status: String,
    pub output: SkillExecuteOutput,
}

// ---------------------------------------------------------------------------
// Safety
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperatingMode {
    Automatic,
    ManualReducedSpeed,
    ManualFullSpeed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EStopStatus {
    Armed,
    Triggered,
    Resetting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EStopTrigger {
    Local,
    Remote,
    Server,
    Zone,
    System,
}

/// Stop category per IEC 60204-1: 0 = uncontrolled power-off, 1 = controlled
/// stop then power-off, 2 = controlled stop with power retained.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopCategory(pub u8);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EStopState {
    pub status: EStopStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triggered_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<EStopTrigger>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub stop_category: u8,
    pub requires_manual_reset: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForceReading {
    pub fx: f64,
    pub fy: f64,
    pub fz: f64,
    pub tx: f64,
    pub ty: f64,
    pub tz: f64,
    pub magnitude: f64,
    /// Milliseconds since Unix epoch.
    pub timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyStatus {
    pub estop: EStopState,
    pub operating_mode: OperatingMode,
    pub server_connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_server_heartbeat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_force: Option<ForceReading>,
    pub current_speed: f64,
    pub active_force_limit: f64,
    pub active_speed_limit: f64,
    pub system_healthy: bool,
    pub warnings: Vec<String>,
    pub last_check_timestamp: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafetyEventType {
    EmergencyStop,
    ProtectiveStop,
    CommunicationTimeout,
    ForceLimitExceeded,
    SpeedLimitExceeded,
    ZoneViolation,
    SystemFailure,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyEvent {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: SafetyEventType,
    pub timestamp: String,
    pub stop_category: u8,
    pub triggered_by: EStopTrigger,
    pub reason: String,
    pub context: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EStopRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyHeartbeatResponse {
    pub robot_id: String,
    pub message: String,
    pub timestamp: String,
}

// ---------------------------------------------------------------------------
// VLA (Vision-Language-Action)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VlaMode {
    Inactive,
    Active,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VlaBufferLevel {
    Empty,
    Low,
    Normal,
    Full,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VlaStatus {
    pub mode: VlaMode,
    pub buffer_level: VlaBufferLevel,
    pub buffer_count: u32,
    pub inference_latency_ms: f64,
    pub network_rtt_ms: f64,
    pub last_action_timestamp: f64,
    pub underrun_count: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
    pub using_edge_fallback: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VlaStartRequest {
    pub instruction: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<HashMap<String, Value>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VlaModelSwitchRequest {
    pub model_version_id: String,
    pub artifact_uri: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rollback: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VlaInferenceMetrics {
    pub model_version: String,
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub avg_latency_ms: f64,
    pub p50_latency_ms: f64,
    pub p95_latency_ms: f64,
    pub p99_latency_ms: f64,
    pub task_successes: u64,
    pub task_failures: u64,
    pub last_updated: String,
}

// ---------------------------------------------------------------------------
// Health + registration
// ---------------------------------------------------------------------------

/// Body of `GET /health` and `GET /api/v1/health`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub status: String,
    pub robot_id: String,
    pub robot_status: RobotStatus,
    pub battery_level: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_source: Option<PowerSource>,
    pub timestamp: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationEndpoints {
    pub robot: String,
    pub command: String,
    pub telemetry: String,
    pub telemetry_ws: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationA2a {
    pub agent_card: String,
}

/// Body of `GET /api/v1/register`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationInfo {
    pub robot: Robot,
    pub endpoints: RegistrationEndpoints,
    pub a2a: RegistrationA2a,
}

// ---------------------------------------------------------------------------
// Agent card (.well-known/agent-card.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProvider {
    pub organization: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCapabilities {
    pub streaming: bool,
    pub push_notifications: bool,
    pub state_transition_history: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub examples: Vec<String>,
    pub input_modes: Vec<String>,
    pub output_modes: Vec<String>,
}

/// Static agent card served at `/.well-known/agent-card.json`. The server's
/// `AgentCardResolver` reads this once at robot registration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCard {
    pub protocol_version: String,
    pub name: String,
    pub description: String,
    pub url: String,
    pub provider: AgentProvider,
    pub version: String,
    pub capabilities: AgentCapabilities,
    pub default_input_modes: Vec<String>,
    pub default_output_modes: Vec<String>,
    pub skills: Vec<AgentSkill>,
    pub supports_authenticated_extended_card: bool,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Round-trip a value through JSON and assert it's unchanged. This is the
    /// table-stakes test that catches accidental field renames.
    fn roundtrip<T>(value: &T)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        let s = serde_json::to_string(value).expect("serialize");
        let back: T = serde_json::from_str(&s).expect("deserialize");
        assert_eq!(value, &back);
    }

    #[test]
    fn robot_status_is_snake_case() {
        assert_eq!(
            serde_json::to_string(&RobotStatus::Online).unwrap(),
            "\"online\""
        );
        assert_eq!(
            serde_json::to_string(&RobotStatus::Maintenance).unwrap(),
            "\"maintenance\""
        );
    }

    #[test]
    fn power_source_ac_powered() {
        assert_eq!(
            serde_json::to_string(&PowerSource::AcPowered).unwrap(),
            "\"ac_powered\""
        );
    }

    #[test]
    fn robot_camel_case_on_wire() {
        let robot = Robot {
            id: "sim-robot-001".into(),
            name: "Test".into(),
            model: "SO-101".into(),
            serial_number: None,
            status: RobotStatus::Online,
            battery_level: None,
            location: RobotLocation {
                x: 1.0,
                y: 2.0,
                z: None,
                floor: None,
                zone: Some("A".into()),
                heading: None,
            },
            last_seen: "2026-04-11T00:00:00Z".into(),
            current_task_id: None,
            current_task_name: None,
            capabilities: vec!["move".into()],
            firmware: None,
            ip_address: None,
            metadata: None,
            created_at: "2026-04-11T00:00:00Z".into(),
            updated_at: "2026-04-11T00:00:00Z".into(),
        };
        let v = serde_json::to_value(&robot).unwrap();
        // camelCase keys
        assert!(v.get("batteryLevel").is_some());
        assert!(v.get("lastSeen").is_some());
        assert!(v.get("createdAt").is_some());
        // null is preserved for nullable battery
        assert_eq!(v["batteryLevel"], Value::Null);
        // Optional unset fields are skipped
        assert!(v.get("serialNumber").is_none());
        roundtrip(&robot);
    }

    #[test]
    fn command_request_uses_type_field() {
        let req = RobotCommandRequest {
            command_type: CommandType::Move,
            payload: Some(HashMap::from([("zone".into(), json!("A"))])),
            priority: Some(CommandPriority::Normal),
        };
        let v = serde_json::to_value(&req).unwrap();
        // The serialized field MUST be `type`, not `commandType` or `command_type`
        assert_eq!(v["type"], "move");
        assert_eq!(v["priority"], "normal");
        roundtrip(&req);
    }

    #[test]
    fn telemetry_camel_case() {
        let t = RobotTelemetry {
            robot_id: "r1".into(),
            robot_type: Some(RobotType::So101),
            battery_level: None,
            battery_voltage: None,
            battery_temperature: None,
            power_source: Some(PowerSource::AcPowered),
            cpu_usage: 12.5,
            memory_usage: 33.0,
            disk_usage: None,
            temperature: 41.2,
            humidity: None,
            speed: None,
            sensors: HashMap::new(),
            joint_states: None,
            errors: None,
            warnings: None,
            timestamp: "2026-04-11T00:00:00Z".into(),
        };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["robotId"], "r1");
        assert_eq!(v["robotType"], "so101");
        assert_eq!(v["powerSource"], "ac_powered");
        assert_eq!(v["cpuUsage"], 12.5);
        roundtrip(&t);
    }

    #[test]
    fn estop_state_roundtrip() {
        let e = EStopState {
            status: EStopStatus::Triggered,
            triggered_at: Some("2026-04-11T00:00:00Z".into()),
            triggered_by: Some(EStopTrigger::Server),
            reason: Some("communication_timeout".into()),
            stop_category: 1,
            requires_manual_reset: true,
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["status"], "triggered");
        assert_eq!(v["triggeredBy"], "server");
        assert_eq!(v["stopCategory"], 1);
        assert_eq!(v["requiresManualReset"], true);
        roundtrip(&e);
    }

    #[test]
    fn vla_status_roundtrip() {
        let s = VlaStatus {
            mode: VlaMode::Active,
            buffer_level: VlaBufferLevel::Normal,
            buffer_count: 4,
            inference_latency_ms: 220.5,
            network_rtt_ms: 12.0,
            last_action_timestamp: 1_700_000_000.0,
            underrun_count: 0,
            instruction: Some("pick the red cube".into()),
            using_edge_fallback: false,
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["mode"], "active");
        assert_eq!(v["bufferLevel"], "normal");
        assert_eq!(v["usingEdgeFallback"], false);
        roundtrip(&s);
    }

    #[test]
    fn pushed_task_roundtrip() {
        let t = PushedTask {
            id: "task-1".into(),
            process_instance_id: None,
            step_instance_id: None,
            action_type: TaskActionType::MoveToLocation,
            action_config: HashMap::from([("location".into(), json!("Warehouse A"))]),
            instruction: "Move to Warehouse A".into(),
            priority: CommandPriority::Normal,
            source: TaskSource::Manual,
        };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(v["actionType"], "move_to_location");
        assert_eq!(v["source"], "manual");
        roundtrip(&t);
    }

    #[test]
    fn agent_card_roundtrip() {
        let card = AgentCard {
            protocol_version: "0.2.1".into(),
            name: "Simulated Robot: Test".into(),
            description: "A robot.".into(),
            url: "http://localhost:41243/".into(),
            provider: AgentProvider {
                organization: "NeoDEM".into(),
                url: "https://neodem.io".into(),
            },
            version: "1.0.0".into(),
            capabilities: AgentCapabilities {
                streaming: true,
                push_notifications: false,
                state_transition_history: true,
            },
            default_input_modes: vec!["text".into()],
            default_output_modes: vec!["text".into(), "task-status".into()],
            skills: vec![AgentSkill {
                id: "navigation".into(),
                name: "Navigation".into(),
                description: "Move".into(),
                tags: vec!["move".into()],
                examples: vec!["Move to A".into()],
                input_modes: vec!["text".into()],
                output_modes: vec!["text".into()],
            }],
            supports_authenticated_extended_card: false,
        };
        let v = serde_json::to_value(&card).unwrap();
        assert_eq!(v["protocolVersion"], "0.2.1");
        assert_eq!(v["capabilities"]["pushNotifications"], false);
        assert_eq!(v["capabilities"]["stateTransitionHistory"], true);
        assert_eq!(v["defaultInputModes"][0], "text");
        assert_eq!(v["supportsAuthenticatedExtendedCard"], false);
        roundtrip(&card);
    }
}
