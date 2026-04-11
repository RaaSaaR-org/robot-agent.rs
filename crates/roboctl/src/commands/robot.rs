//! `roboctl robot {add | list | show | remove}` — manage persistent
//! robot profiles for the `lerobot` wrapper commands.
//!
//! Ports `robot-agent/cli/src/commands/robot.ts`. Every action
//! round-trips the on-disk `robots.toml` via [`crate::registry`].

use anyhow::{Context, Result};

use crate::registry::{self, RobotProfile, TeleopConfig};

/// `roboctl robot add <name> --type T --port P [...]`
#[allow(clippy::too_many_arguments)]
pub async fn run_add(
    name: String,
    robot_type: String,
    port: String,
    id: Option<String>,
    calibration_dir: Option<String>,
    teleop_type: Option<String>,
    teleop_port: Option<String>,
    teleop_id: Option<String>,
) -> Result<()> {
    let mut reg = registry::load()?;

    // Preserve cameras + teleop that weren't explicitly overridden on
    // this call — matches the TS merge behavior.
    let existing = registry::get(&reg, &name).cloned();

    // Teleop: explicit new values win, otherwise keep existing.
    let teleop = match (teleop_type, teleop_port) {
        (Some(t), Some(p)) => Some(TeleopConfig {
            teleop_type: t,
            port: p,
            id: teleop_id,
        }),
        (Some(_), None) | (None, Some(_)) => {
            anyhow::bail!(
                "--teleop-type and --teleop-port must be provided together"
            );
        }
        (None, None) => existing.as_ref().and_then(|e| e.teleop.clone()),
    };

    let cameras = existing.as_ref().map(|e| e.cameras.clone()).unwrap_or_default();

    let profile = RobotProfile {
        name: name.clone(),
        robot_type,
        port,
        id: id.unwrap_or_else(|| name.clone()),
        calibration_dir,
        cameras,
        teleop,
    };

    let existed = registry::upsert(&mut reg, profile.clone());
    registry::save(&reg)?;

    let verb = if existed { "Updated" } else { "Added" };
    println!("{verb} robot profile: {name}");
    registry::print_profile(&profile);
    Ok(())
}

pub async fn run_list() -> Result<()> {
    let reg = registry::load()?;
    if reg.robots.is_empty() {
        println!("No robot profiles configured.");
        println!(
            "Add one with: roboctl robot add <name> --type <type> --port <port>"
        );
        return Ok(());
    }
    println!(
        "{:<16}  {:<20}  {:<18}  {:<16}  TELEOP",
        "NAME", "TYPE", "PORT", "ID"
    );
    println!("{}", "-".repeat(88));
    for (name, p) in &reg.robots {
        let teleop = p
            .teleop
            .as_ref()
            .map(|t| format!("{} @ {}", t.teleop_type, t.port))
            .unwrap_or_else(|| "—".to_string());
        println!(
            "{name:<16}  {:<20}  {:<18}  {:<16}  {teleop}",
            p.robot_type, p.port, p.id
        );
    }
    Ok(())
}

pub async fn run_show(name: String) -> Result<()> {
    let reg = registry::load()?;
    match registry::get(&reg, &name) {
        Some(p) => {
            println!("Robot profile: {name}");
            registry::print_profile(p);
            Ok(())
        }
        None => Err(not_found(&name, &reg)),
    }
}

pub async fn run_remove(name: String) -> Result<()> {
    let mut reg = registry::load()?;
    if registry::remove(&mut reg, &name) {
        registry::save(&reg).context("failed to persist registry after remove")?;
        println!("Removed robot profile: {name}");
        Ok(())
    } else {
        Err(not_found(&name, &reg))
    }
}

fn not_found(name: &str, reg: &registry::RobotRegistry) -> anyhow::Error {
    let available: Vec<&String> = reg.robots.keys().collect();
    let msg = if available.is_empty() {
        format!(
            "robot profile {name:?} not found. No profiles configured yet — try:\n  roboctl robot add <name> --type <type> --port <port>"
        )
    } else {
        let names: Vec<String> = available.iter().map(|s| s.to_string()).collect();
        format!(
            "robot profile {name:?} not found (available: {})",
            names.join(", ")
        )
    };
    anyhow::anyhow!(msg)
}
