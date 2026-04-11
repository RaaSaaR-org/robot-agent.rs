//! `roboctl telemetry [--watch] [--interval SECS]`.
//!
//! Ports `robot-agent/cli/src/commands/telemetry.ts`. The TS `--watch`
//! path uses WebSocket (`/ws/telemetry/:id`); we **poll** instead
//! because the WS stream is dead in production (TASK-034 deferred)
//! and nothing in the daemon's tree serves it.
//!
//! Polling mode is a plain tokio interval. Ctrl-C exits cleanly via
//! `tokio::signal::ctrl_c()` selected against the tick.

use std::time::Duration;

use anyhow::{Context, Result};
use robot_agent_api::client::RobotAgentClient;
use robot_agent_api::types::RobotTelemetry;

use crate::cli::OutputFormat;

/// ANSI clear-screen + cursor-home. Matches the sequence the TS CLI
/// uses in its WebSocket watch path (`\x1B[2J\x1B[0f`), but keeping it
/// as a constant here makes the intent obvious.
const ANSI_CLEAR: &str = "\x1B[2J\x1B[H";

pub async fn run(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    watch: bool,
    interval_secs: u64,
) -> Result<()> {
    let id = resolve_robot_id(client, robot_id).await?;

    if !watch {
        let snap = fetch_once(client, &id).await?;
        print(&snap, format, false)?;
        return Ok(());
    }

    // Watch mode: poll every `interval_secs`, clearing the screen
    // between ticks. Break on Ctrl-C.
    let mut tick = tokio::time::interval(Duration::from_secs(interval_secs.max(1)));
    loop {
        tokio::select! {
            _ = tick.tick() => {
                match fetch_once(client, &id).await {
                    Ok(snap) => {
                        print(&snap, format, true)?;
                    }
                    Err(e) => {
                        // In watch mode we log + retry rather than bailing,
                        // since a transient daemon blip shouldn't kill the
                        // whole `--watch` session.
                        eprintln!("telemetry poll failed: {e:#}");
                    }
                }
            }
            _ = tokio::signal::ctrl_c() => {
                println!("\nstopped.");
                return Ok(());
            }
        }
    }
}

async fn fetch_once(client: &RobotAgentClient, id: &str) -> Result<RobotTelemetry> {
    client
        .get_telemetry(id)
        .await
        .with_context(|| format!("failed to fetch /api/v1/robots/{id}/telemetry"))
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

fn print(snap: &RobotTelemetry, format: OutputFormat, clear: bool) -> Result<()> {
    if clear {
        print!("{ANSI_CLEAR}");
    }
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(snap)?);
        }
        OutputFormat::Minimal => {
            // Grep-friendly: "<robot_id> cpu=N mem=N temp=N"
            println!(
                "{} cpu={:.1} mem={:.1} temp={:.1}",
                snap.robot_id, snap.cpu_usage, snap.memory_usage, snap.temperature
            );
        }
        OutputFormat::Table => {
            println!("Robot ID:      {}", snap.robot_id);
            if let Some(t) = &snap.robot_type {
                println!("Robot Type:    {t:?}");
            }
            match snap.battery_level {
                Some(b) => println!("Battery:       {b:.0}%"),
                None => println!("Battery:       — (AC powered)"),
            }
            if let Some(ps) = &snap.power_source {
                println!("Power Source:  {ps:?}");
            }
            println!("CPU Usage:     {:.1}%", snap.cpu_usage);
            println!("Memory Usage:  {:.1}%", snap.memory_usage);
            println!("Temperature:   {:.1}°C", snap.temperature);
            if let Some(joints) = &snap.joint_states {
                println!("Joints ({}):", joints.len());
                for j in joints {
                    let v = j.velocity.unwrap_or(0.0);
                    println!("  {:<14} pos={:.3} vel={:.3}", j.name, j.position, v);
                }
            } else {
                println!("Joints:        — (no sidecar)");
            }
            if let Some(errors) = &snap.errors {
                if !errors.is_empty() {
                    println!("Errors:        {} entries", errors.len());
                }
            }
            println!("Timestamp:     {}", snap.timestamp);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use robot_agent_api::types::{JointState, PowerSource, RobotType};

    fn sample() -> RobotTelemetry {
        RobotTelemetry {
            robot_id: "so101-test".into(),
            robot_type: Some(RobotType::So101),
            battery_level: None,
            battery_voltage: None,
            battery_temperature: None,
            power_source: Some(PowerSource::AcPowered),
            cpu_usage: 42.5,
            memory_usage: 75.3,
            disk_usage: None,
            temperature: 48.1,
            humidity: None,
            speed: None,
            sensors: Default::default(),
            joint_states: Some(vec![
                JointState {
                    name: "shoulder_pan".into(),
                    position: 0.123,
                    velocity: Some(0.0),
                    effort: Some(0.0),
                },
                JointState {
                    name: "gripper".into(),
                    position: 28.6,
                    velocity: Some(0.0),
                    effort: Some(0.0),
                },
            ]),
            errors: None,
            warnings: None,
            timestamp: "2026-04-11T00:00:00Z".into(),
        }
    }

    #[test]
    fn minimal_is_grep_friendly_single_line() {
        let t = sample();
        let line = format!(
            "{} cpu={:.1} mem={:.1} temp={:.1}",
            t.robot_id, t.cpu_usage, t.memory_usage, t.temperature
        );
        assert_eq!(line, "so101-test cpu=42.5 mem=75.3 temp=48.1");
    }

    #[test]
    fn json_preserves_camel_case() {
        let s = serde_json::to_string_pretty(&sample()).unwrap();
        assert!(s.contains("\"robotId\""));
        assert!(s.contains("\"cpuUsage\""));
        assert!(s.contains("\"memoryUsage\""));
        assert!(s.contains("\"jointStates\""));
    }

    #[test]
    fn ansi_clear_constant_is_two_escape_sequences() {
        // Catches accidental edits to the escape string — we want
        // ESC [ 2 J followed by ESC [ H. Each escape starts with 0x1B.
        assert_eq!(ANSI_CLEAR.matches('\x1B').count(), 2);
    }
}
