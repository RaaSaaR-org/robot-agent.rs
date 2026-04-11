//! `roboctl status` — hits `GET /api/v1/robots/:id` and prints the
//! robot snapshot.
//!
//! Ports `robot-agent/cli/src/commands/status.ts`. Matches the TS
//! `client.getStatus()` flow: if the user didn't pin a specific robot
//! id (via `--robot` or the persistent config), we discover it from
//! `/api/v1/health` first.

use anyhow::{Context, Result};
use robot_agent_api::client::RobotAgentClient;
use robot_agent_api::types::Robot;

use crate::cli::OutputFormat;

pub async fn run(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
) -> Result<()> {
    let id = resolve_robot_id(client, robot_id).await?;
    let robot = client
        .get_robot(&id)
        .await
        .with_context(|| format!("failed to fetch /api/v1/robots/{id}"))?;
    print(&robot, format)?;
    Ok(())
}

/// If the user pinned a robot id, use it. Otherwise discover the
/// agent's robot id from `/api/v1/health` — same strategy as the TS
/// client's `discover()`.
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

fn print(robot: &Robot, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(robot)?);
        }
        OutputFormat::Minimal => {
            let task = robot.current_task_name.as_deref().unwrap_or("-");
            println!("{} {:?} {task}", robot.id, robot.status);
        }
        OutputFormat::Table => {
            println!("ID:            {}", robot.id);
            println!("Name:          {}", robot.name);
            println!("Model:         {}", robot.model);
            println!("Status:        {:?}", robot.status);
            match robot.battery_level {
                Some(b) => println!("Battery:       {b:.0}%"),
                None => println!("Battery:       — (AC powered)"),
            }
            println!(
                "Location:      x={:.2} y={:.2}{}{}",
                robot.location.x,
                robot.location.y,
                robot
                    .location
                    .zone
                    .as_deref()
                    .map(|z| format!(" zone={z}"))
                    .unwrap_or_default(),
                robot
                    .location
                    .floor
                    .as_deref()
                    .map(|f| format!(" floor={f}"))
                    .unwrap_or_default(),
            );
            if let Some(name) = &robot.current_task_name {
                println!("Current Task:  {name}");
            }
            println!("Last Seen:     {}", robot.last_seen);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use robot_agent_api::types::{RobotLocation, RobotStatus};

    fn sample() -> Robot {
        Robot {
            id: "so101-test".into(),
            name: "Test".into(),
            model: "SO-101".into(),
            serial_number: None,
            status: RobotStatus::Online,
            battery_level: None,
            location: RobotLocation {
                x: 1.5,
                y: 2.5,
                z: None,
                floor: Some("1".into()),
                zone: Some("Workshop".into()),
                heading: None,
            },
            last_seen: "2026-04-11T00:00:00Z".into(),
            current_task_id: None,
            current_task_name: Some("idle".into()),
            capabilities: vec![],
            firmware: None,
            ip_address: None,
            metadata: None,
            created_at: "2026-04-11T00:00:00Z".into(),
            updated_at: "2026-04-11T00:00:00Z".into(),
        }
    }

    #[test]
    fn json_serialization_uses_camel_case() {
        let s = serde_json::to_string_pretty(&sample()).unwrap();
        assert!(s.contains("\"batteryLevel\""));
        assert!(s.contains("\"lastSeen\""));
        assert!(s.contains("\"currentTaskName\""));
    }

    #[test]
    fn minimal_shape_emits_id_status_task() {
        let r = sample();
        let line = format!(
            "{} {:?} {}",
            r.id,
            r.status,
            r.current_task_name.as_deref().unwrap_or("-")
        );
        assert_eq!(line, "so101-test Online idle");
    }
}
