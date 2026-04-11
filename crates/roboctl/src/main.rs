//! roboctl — Rust port of `@neodem/roboctl`.
//!
//! TASK-019 scaffold: the full subcommand tree mirrors the TS CLI in
//! `robot-agent/cli/src/cli.ts`, so `--help` is already feature-complete.
//! Each command currently prints "not yet implemented" referencing the
//! task that fills in its behavior.

mod cli;
mod commands;
mod config;
mod output;
mod registry;

use anyhow::Context;
use clap::Parser;
use robot_agent_api::client::RobotAgentClient;

use crate::cli::{Cli, Command, ConfigCommand, RobotCommand};
use crate::config::{UserConfig, KNOWN_KEYS};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Cli::parse();
    match dispatch(args).await {
        Ok(()) => Ok(()),
        Err(e) => {
            eprintln!("error: {e:#}");
            std::process::exit(1);
        }
    }
}

async fn dispatch(args: Cli) -> anyhow::Result<()> {
    // Load persistent user config first — downstream commands may
    // need the default_robot_id / color_enabled / format values.
    // `confy::load` returns defaults when the file doesn't exist.
    let user_cfg = config::load().unwrap_or_default();

    // Resolve the target URL: --url → $ROBOT_AGENT_URL → user_cfg →
    // built-in default.
    let resolved_url = resolve_url(args.url.as_deref(), &user_cfg);
    let format = args.format;
    let no_color = args.no_color;

    // Resolve the robot id the same way — CLI flag → user config.
    // Commands that need auto-discovery (status) hit /api/v1/health
    // on their own when this is None.
    let robot_id: Option<String> = args
        .robot
        .clone()
        .or_else(|| user_cfg.default_robot_id.clone());

    match args.command {
        None => {
            // No subcommand → drop into the interactive REPL. Matches
            // the TS `roboctl` default behavior.
            commands::repl::run(resolved_url, robot_id, format, no_color).await?;
            return Ok(());
        }
        Some(Command::Health) => {
            let client = build_client(&resolved_url)?;
            commands::health::run(&client, format, no_color).await?;
        }
        Some(Command::Status) => {
            let client = build_client(&resolved_url)?;
            commands::status::run(&client, robot_id.as_deref(), format, no_color).await?;
        }
        Some(Command::Telemetry { watch, interval }) => {
            let client = build_client(&resolved_url)?;
            commands::telemetry::run(
                &client,
                robot_id.as_deref(),
                format,
                watch,
                interval,
                no_color,
            )
            .await?;
        }
        Some(Command::History { page, limit }) => {
            let client = build_client(&resolved_url)?;
            commands::history::run(
                &client,
                robot_id.as_deref(),
                format,
                page,
                limit,
                no_color,
            )
            .await?;
        }
        Some(Command::Move { x, y, zone, floor }) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_move(
                &client,
                robot_id.as_deref(),
                format,
                x,
                y,
                zone,
                floor,
                no_color,
            )
            .await?;
        }
        Some(Command::Stop) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_stop(&client, robot_id.as_deref(), format, no_color)
                .await?;
        }
        Some(Command::EmergencyStop { reason }) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_emergency_stop(
                &client,
                robot_id.as_deref(),
                format,
                reason,
                no_color,
            )
            .await?;
        }
        Some(Command::Pickup { object_id }) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_pickup(
                &client,
                robot_id.as_deref(),
                format,
                object_id,
                no_color,
            )
            .await?;
        }
        Some(Command::Drop) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_drop(&client, robot_id.as_deref(), format, no_color)
                .await?;
        }
        Some(Command::Charge) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_charge(&client, robot_id.as_deref(), format, no_color)
                .await?;
        }
        Some(Command::Home) => {
            let client = build_client(&resolved_url)?;
            commands::control::run_home(&client, robot_id.as_deref(), format, no_color)
                .await?;
        }
        Some(Command::Robot(sub)) => match sub {
            RobotCommand::Add {
                name,
                robot_type,
                port,
                id,
                calibration_dir,
                teleop_type,
                teleop_port,
                teleop_id,
            } => {
                commands::robot::run_add(
                    name,
                    robot_type,
                    port,
                    id,
                    calibration_dir,
                    teleop_type,
                    teleop_port,
                    teleop_id,
                )
                .await?;
            }
            RobotCommand::List => commands::robot::run_list(no_color).await?,
            RobotCommand::Show { name } => commands::robot::run_show(name).await?,
            RobotCommand::Remove { name } => {
                commands::robot::run_remove(name).await?
            }
        },
        Some(Command::Calibrate { name, leader }) => {
            return Ok(commands::lerobot::run_calibrate(name, leader).await?);
        }
        Some(Command::Teleoperate {
            name,
            fps,
            display,
        }) => {
            return Ok(commands::lerobot::run_teleoperate(name, fps, display).await?);
        }
        Some(Command::Record {
            name,
            repo_id,
            task,
            episodes,
            fps,
        }) => {
            return Ok(commands::lerobot::run_record(
                name, repo_id, task, episodes, fps,
            )
            .await?);
        }
        Some(Command::FindPort) => {
            return Ok(commands::lerobot::run_find_port().await?);
        }
        Some(Command::FindCameras { filter }) => {
            return Ok(commands::lerobot::run_find_cameras(filter).await?);
        }
        Some(Command::Config(sub)) => handle_config(sub)?,
    }
    Ok(())
}

/// Handle the `roboctl config ...` subcommand. Loads fresh, mutates,
/// saves. Errors propagate with `anyhow::Context` for a clean CLI
/// error message.
fn handle_config(sub: ConfigCommand) -> anyhow::Result<()> {
    match sub {
        ConfigCommand::List => {
            let cfg = config::load()?;
            for key in KNOWN_KEYS {
                if let Some(v) = config::get_field(&cfg, key) {
                    println!("{key} = {v}");
                }
            }
        }
        ConfigCommand::Get { key } => {
            let cfg = config::load()?;
            match config::get_field(&cfg, &key) {
                Some(v) => println!("{v}"),
                None => {
                    anyhow::bail!(
                        "unknown config key: {key} (known: {})",
                        KNOWN_KEYS.join(", ")
                    );
                }
            }
        }
        ConfigCommand::Set { key, value } => {
            let mut cfg = config::load()?;
            config::set_field(&mut cfg, &key, &value)?;
            config::save(&cfg)?;
            println!("set {key} = {value}");
        }
        ConfigCommand::Path => {
            let p = config::config_path()?;
            println!("{}", p.display());
        }
    }
    Ok(())
}

/// Build a `RobotAgentClient` at the resolved URL, with a helpful
/// error message when the URL is malformed.
fn build_client(url: &str) -> anyhow::Result<RobotAgentClient> {
    RobotAgentClient::new(url)
        .with_context(|| format!("failed to construct robot agent client for {url}"))
}

/// Resolve the robot agent URL from the first configured source:
/// `--url` flag → `$ROBOT_AGENT_URL` → user config `default_url` →
/// built-in fallback.
fn resolve_url(flag: Option<&str>, user_cfg: &UserConfig) -> String {
    if let Some(u) = flag {
        return u.to_string();
    }
    if let Ok(u) = std::env::var("ROBOT_AGENT_URL") {
        if !u.is_empty() {
            return u;
        }
    }
    if !user_cfg.default_url.is_empty() {
        return user_cfg.default_url.clone();
    }
    "http://localhost:41243".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Env-var mutation must be serialized — Rust's test runner is
    // multi-threaded and set_var is process-global.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn cfg_with_url(url: &str) -> UserConfig {
        UserConfig {
            default_url: url.into(),
            ..UserConfig::default()
        }
    }

    #[test]
    fn resolve_url_flag_wins_over_everything() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::set_var("ROBOT_AGENT_URL", "http://env-host:9999");
        let cfg = cfg_with_url("http://cfg-host:7777");
        let u = resolve_url(Some("http://flag-host:8888"), &cfg);
        assert_eq!(u, "http://flag-host:8888");
        std::env::remove_var("ROBOT_AGENT_URL");
    }

    #[test]
    fn resolve_url_env_wins_over_config() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::set_var("ROBOT_AGENT_URL", "http://env-host:9999");
        let cfg = cfg_with_url("http://cfg-host:7777");
        let u = resolve_url(None, &cfg);
        assert_eq!(u, "http://env-host:9999");
        std::env::remove_var("ROBOT_AGENT_URL");
    }

    #[test]
    fn resolve_url_config_used_when_no_flag_no_env() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::remove_var("ROBOT_AGENT_URL");
        let cfg = cfg_with_url("http://cfg-host:7777");
        let u = resolve_url(None, &cfg);
        assert_eq!(u, "http://cfg-host:7777");
    }

    #[test]
    fn resolve_url_default_when_nothing_set() {
        let _g = ENV_LOCK.lock().unwrap();
        std::env::remove_var("ROBOT_AGENT_URL");
        // UserConfig::default() already has http://localhost:41243; use
        // an empty URL to force the fallback branch.
        let cfg = UserConfig {
            default_url: String::new(),
            ..UserConfig::default()
        };
        let u = resolve_url(None, &cfg);
        assert_eq!(u, "http://localhost:41243");
    }
}
