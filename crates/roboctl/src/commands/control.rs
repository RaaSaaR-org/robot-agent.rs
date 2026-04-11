//! `roboctl {move, stop, emergency-stop, pickup, drop, charge, home}`
//!
//! All seven control commands are thin wrappers around
//! `RobotAgentClient::post_command`. Ports
//! `robot-agent/cli/src/commands/control.ts`. Each handler builds a
//! `RobotCommandRequest`, resolves the robot id, fires the command,
//! and prints the returned `RobotCommand` record.
//!
//! The server response is the persisted `RobotCommand` DTO, which
//! always includes `status` (pending|executing|completed|failed|cancelled)
//! plus any `result` / `error_message` set during dispatch.

use std::collections::HashMap;

use anyhow::{Context, Result};
use robot_agent_api::client::RobotAgentClient;
use robot_agent_api::types::{
    CommandPriority, CommandType, RobotCommand, RobotCommandRequest,
};
use serde_json::{json, Value};

use crate::cli::OutputFormat;

/// `roboctl move <x> <y> [--zone Z] [--floor F]`.
pub async fn run_move(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    x: f64,
    y: f64,
    zone: Option<String>,
    floor: Option<String>,
) -> Result<()> {
    let mut destination: HashMap<String, Value> = HashMap::new();
    destination.insert("x".to_string(), json!(x));
    destination.insert("y".to_string(), json!(y));
    if let Some(z) = zone {
        destination.insert("zone".to_string(), json!(z));
    }
    if let Some(f) = floor {
        destination.insert("floor".to_string(), json!(f));
    }
    let mut payload: HashMap<String, Value> = HashMap::new();
    payload.insert("destination".to_string(), json!(destination));
    execute(
        client,
        robot_id,
        format,
        CommandType::Move,
        Some(payload),
        None,
    )
    .await
}

pub async fn run_stop(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
) -> Result<()> {
    execute(client, robot_id, format, CommandType::Stop, None, None).await
}

pub async fn run_emergency_stop(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    reason: Option<String>,
) -> Result<()> {
    eprintln!("! EMERGENCY STOP !");
    let payload = reason.map(|r| {
        let mut m = HashMap::new();
        m.insert("reason".to_string(), json!(r));
        m
    });
    execute(
        client,
        robot_id,
        format,
        CommandType::EmergencyStop,
        payload,
        Some(CommandPriority::Critical),
    )
    .await
}

pub async fn run_pickup(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    object_id: String,
) -> Result<()> {
    // Match the TS validation exactly — alphanumeric + space + hyphen +
    // underscore. Prevents a typo like `pickup $(rm -rf /)` from
    // smuggling shell metachars into the daemon's logs.
    if !object_id
        .chars()
        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
    {
        anyhow::bail!(
            "invalid object id: {object_id:?} (allowed: alphanumeric, space, hyphen, underscore)"
        );
    }
    let mut payload = HashMap::new();
    payload.insert("objectId".to_string(), json!(object_id));
    execute(
        client,
        robot_id,
        format,
        CommandType::Pickup,
        Some(payload),
        None,
    )
    .await
}

pub async fn run_drop(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
) -> Result<()> {
    execute(client, robot_id, format, CommandType::Drop, None, None).await
}

pub async fn run_charge(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
) -> Result<()> {
    execute(client, robot_id, format, CommandType::Charge, None, None).await
}

pub async fn run_home(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
) -> Result<()> {
    execute(
        client,
        robot_id,
        format,
        CommandType::ReturnHome,
        None,
        None,
    )
    .await
}

/// Shared execute path. All seven public entry points funnel through
/// here.
async fn execute(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    command_type: CommandType,
    payload: Option<HashMap<String, Value>>,
    priority: Option<CommandPriority>,
) -> Result<()> {
    let id = resolve_robot_id(client, robot_id).await?;
    let req = RobotCommandRequest {
        command_type,
        payload,
        priority,
    };
    let cmd = client
        .post_command(&id, &req)
        .await
        .with_context(|| format!("failed to POST /api/v1/robots/{id}/command"))?;
    print(&cmd, format)?;
    Ok(())
}

async fn resolve_robot_id(
    client: &RobotAgentClient,
    pinned: Option<&str>,
) -> Result<String> {
    if let Some(id) = pinned {
        return Ok(id.to_string());
    }
    let health = client
        .api_health()
        .await
        .context("failed to auto-discover robot id via /api/v1/health")?;
    Ok(health.robot_id)
}

fn print(cmd: &RobotCommand, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(cmd)?);
        }
        OutputFormat::Minimal => {
            // "<id> <type> <status>[ <error>]"
            let tail = cmd
                .error_message
                .as_deref()
                .map(|e| format!(" {e}"))
                .unwrap_or_default();
            println!(
                "{} {:?} {:?}{}",
                &cmd.id[..8.min(cmd.id.len())],
                cmd.command_type,
                cmd.status,
                tail
            );
        }
        OutputFormat::Table => {
            println!("Command ID:    {}", cmd.id);
            println!("Robot ID:      {}", cmd.robot_id);
            println!("Type:          {:?}", cmd.command_type);
            println!("Status:        {:?}", cmd.status);
            println!("Priority:      {:?}", cmd.priority);
            println!("Created:       {}", cmd.created_at);
            if let Some(s) = &cmd.started_at {
                println!("Started:       {s}");
            }
            if let Some(c) = &cmd.completed_at {
                println!("Completed:     {c}");
            }
            if let Some(e) = &cmd.error_message {
                println!("Error:         {e}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pickup_validation_accepts_allowed_chars() {
        // Validation is a pure closure; mirror it here to exercise the
        // predicate without network.
        let allowed = |id: &str| -> bool {
            id.chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
        };
        assert!(allowed("box-42"));
        assert!(allowed("package_123"));
        assert!(allowed("red cube"));
        assert!(allowed("item1"));
    }

    #[test]
    fn pickup_validation_rejects_shell_metacharacters() {
        let allowed = |id: &str| -> bool {
            id.chars()
                .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
        };
        assert!(!allowed("$(rm -rf /)"));
        assert!(!allowed("box;ls"));
        assert!(!allowed("obj/42"));
        assert!(!allowed("item.name"));
    }

    #[test]
    fn move_destination_payload_includes_optional_fields() {
        // Build the destination map manually and verify the shape
        // roboctl sends to the daemon.
        let mut destination: HashMap<String, Value> = HashMap::new();
        destination.insert("x".to_string(), json!(3.5));
        destination.insert("y".to_string(), json!(7.0));
        destination.insert("zone".to_string(), json!("Workshop"));
        destination.insert("floor".to_string(), json!("1"));

        let v = serde_json::to_value(&destination).unwrap();
        assert_eq!(v["x"], 3.5);
        assert_eq!(v["y"], 7.0);
        assert_eq!(v["zone"], "Workshop");
        assert_eq!(v["floor"], "1");
    }

    #[test]
    fn minimal_output_prefix_is_eight_chars() {
        // Commands use UUID v4 ids — the minimal output truncates to the
        // first 8 chars so one line stays short.
        let id = "bfdae2a2-9866-4277-9c0f-775203c539eb";
        let prefix: String = id.chars().take(8).collect();
        assert_eq!(prefix, "bfdae2a2");
    }
}
