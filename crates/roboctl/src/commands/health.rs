//! `roboctl health` — hits `GET /api/v1/health` on the target daemon.
//!
//! Ports `robot-agent/cli/src/commands/health.ts`. The TS version
//! spins a spinner ("Connecting to robot...") around the call; we
//! skip that for now because the call is sub-100ms against localhost
//! and a flash of spinner just adds noise to scripts.

use anyhow::{Context, Result};
use robot_agent_api::client::RobotAgentClient;
use robot_agent_api::types::HealthResponse;

use crate::cli::OutputFormat;

pub async fn run(client: &RobotAgentClient, format: OutputFormat) -> Result<()> {
    let health = client
        .api_health()
        .await
        .context("failed to fetch /api/v1/health")?;
    print(&health, format)?;
    Ok(())
}

fn print(health: &HealthResponse, format: OutputFormat) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(health)?);
        }
        OutputFormat::Minimal => {
            println!("{} {}", health.status, health.robot_id);
        }
        OutputFormat::Table => {
            // Minimal key/value pairs until TASK-028's table printer.
            println!("Status:        {}", health.status);
            println!("Robot ID:      {}", health.robot_id);
            println!("Robot Status:  {:?}", health.robot_status);
            match health.battery_level {
                Some(b) => println!("Battery:       {b:.0}%"),
                None => println!("Battery:       — (AC powered)"),
            }
            if let Some(ps) = &health.power_source {
                println!("Power Source:  {ps:?}");
            }
            println!("Timestamp:     {}", health.timestamp);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use robot_agent_api::types::{PowerSource, RobotStatus};

    fn sample() -> HealthResponse {
        HealthResponse {
            status: "healthy".into(),
            robot_id: "so101-test".into(),
            robot_status: RobotStatus::Online,
            battery_level: None,
            power_source: Some(PowerSource::AcPowered),
            timestamp: "2026-04-11T00:00:00Z".into(),
        }
    }

    #[test]
    fn print_json_round_trips() {
        // We don't have a way to capture stdout cheaply; assert that
        // serde_json::to_string_pretty succeeds on the sample.
        let s = serde_json::to_string_pretty(&sample()).unwrap();
        assert!(s.contains("\"status\": \"healthy\""));
        assert!(s.contains("\"robotId\": \"so101-test\""));
    }

    #[test]
    fn minimal_shape_is_two_words() {
        // Minimal output should be "<status> <robot_id>" — a script
        // should be able to `awk '{print $2}'` the robot id out.
        let h = sample();
        let line = format!("{} {}", h.status, h.robot_id);
        assert_eq!(line, "healthy so101-test");
    }
}
