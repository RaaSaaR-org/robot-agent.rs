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
use crate::output::{battery_text, bold, kv_table, muted, status_color, use_colors};

pub async fn run(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    no_color: bool,
) -> Result<()> {
    let id = resolve_robot_id(client, robot_id).await?;
    let robot = client
        .get_robot(&id)
        .await
        .with_context(|| format!("failed to fetch /api/v1/robots/{id}"))?;
    print(&robot, format, no_color)?;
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

fn print(robot: &Robot, format: OutputFormat, no_color: bool) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(robot)?);
        }
        OutputFormat::Minimal => {
            let task = robot.current_task_name.as_deref().unwrap_or("-");
            println!("{} {:?} {task}", robot.id, robot.status);
        }
        OutputFormat::Table => {
            let colors = use_colors(no_color);
            let location = format!(
                "x={:.2} y={:.2}{}{}",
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
            let mut t = kv_table();
            t.add_row(vec![muted("ID", colors), robot.id.clone()]);
            t.add_row(vec![muted("Name", colors), bold(&robot.name, colors)]);
            t.add_row(vec![muted("Model", colors), robot.model.clone()]);
            t.add_row(vec![
                muted("Status", colors),
                status_color(&format!("{:?}", robot.status), colors),
            ]);
            t.add_row(vec![
                muted("Battery", colors),
                battery_text(robot.battery_level, colors),
            ]);
            t.add_row(vec![muted("Location", colors), location]);
            if let Some(name) = &robot.current_task_name {
                t.add_row(vec![muted("Current Task", colors), name.clone()]);
            }
            t.add_row(vec![muted("Last Seen", colors), robot.last_seen.clone()]);
            println!("{t}");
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
