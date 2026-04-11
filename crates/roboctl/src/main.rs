//! roboctl — Rust port of `@neodem/roboctl`.
//!
//! TASK-019 scaffold: the full subcommand tree mirrors the TS CLI in
//! `robot-agent/cli/src/cli.ts`, so `--help` is already feature-complete.
//! Each command currently prints "not yet implemented" referencing the
//! task that fills in its behavior.

mod cli;

use clap::Parser;

use crate::cli::{Cli, Command, OutputFormat, RobotCommand};

fn main() -> anyhow::Result<()> {
    let args = Cli::parse();
    dispatch(args)
}

fn dispatch(args: Cli) -> anyhow::Result<()> {
    // Resolve the target URL for future handlers. Order: --url →
    // $ROBOT_AGENT_URL → persistent config (TASK-020) → default.
    let resolved_url = resolve_url(args.url.as_deref());
    let format = args.format;

    match args.command {
        None => {
            // TS roboctl drops into a REPL when invoked without a
            // subcommand. Rust REPL is TASK-027.
            println!("roboctl REPL: not yet implemented (see TASK-027). Try --help.");
        }
        Some(Command::Health) => stub("health", "TASK-021", &resolved_url, format),
        Some(Command::Status) => stub("status", "TASK-021", &resolved_url, format),
        Some(Command::Telemetry { watch }) => {
            let mode = if watch { " --watch" } else { "" };
            stub(
                &format!("telemetry{mode}"),
                "TASK-022",
                &resolved_url,
                format,
            );
        }
        Some(Command::History { page, page_size }) => stub(
            &format!("history page={page} pageSize={page_size}"),
            "TASK-024",
            &resolved_url,
            format,
        ),
        Some(Command::Move { x, y, zone, floor }) => stub(
            &format!(
                "move {x} {y}{}{}",
                zone.map(|z| format!(" zone={z}")).unwrap_or_default(),
                floor.map(|f| format!(" floor={f}")).unwrap_or_default(),
            ),
            "TASK-023",
            &resolved_url,
            format,
        ),
        Some(Command::Stop) => stub("stop", "TASK-023", &resolved_url, format),
        Some(Command::EmergencyStop { reason }) => stub(
            &format!(
                "emergency-stop{}",
                reason.map(|r| format!(" reason={r:?}")).unwrap_or_default(),
            ),
            "TASK-023",
            &resolved_url,
            format,
        ),
        Some(Command::Pickup { object_id }) => stub(
            &format!("pickup {object_id}"),
            "TASK-023",
            &resolved_url,
            format,
        ),
        Some(Command::Drop) => stub("drop", "TASK-023", &resolved_url, format),
        Some(Command::Charge) => stub("charge", "TASK-023", &resolved_url, format),
        Some(Command::Home) => stub("home", "TASK-023", &resolved_url, format),
        Some(Command::Robot(sub)) => match sub {
            RobotCommand::Add { name, .. } => stub(
                &format!("robot add {name}"),
                "TASK-025",
                &resolved_url,
                format,
            ),
            RobotCommand::List => {
                stub("robot list", "TASK-025", &resolved_url, format);
            }
            RobotCommand::Show { name } => stub(
                &format!("robot show {name}"),
                "TASK-025",
                &resolved_url,
                format,
            ),
            RobotCommand::Remove { name } => stub(
                &format!("robot remove {name}"),
                "TASK-025",
                &resolved_url,
                format,
            ),
        },
        Some(Command::Calibrate { name }) => stub(
            &format!("calibrate {name}"),
            "TASK-026",
            &resolved_url,
            format,
        ),
        Some(Command::Teleoperate { name }) => stub(
            &format!("teleoperate {name}"),
            "TASK-026",
            &resolved_url,
            format,
        ),
        Some(Command::Record { name }) => stub(
            &format!("record {name}"),
            "TASK-026",
            &resolved_url,
            format,
        ),
        Some(Command::FindPort) => stub("find-port", "TASK-026", &resolved_url, format),
        Some(Command::FindCameras { filter }) => stub(
            &format!(
                "find-cameras{}",
                filter.map(|f| format!(" {f}")).unwrap_or_default(),
            ),
            "TASK-026",
            &resolved_url,
            format,
        ),
    }
    Ok(())
}

/// Resolve the robot agent URL from the first configured source.
///
/// Config-file lookup (TASK-020) is missing from this chain until that
/// task lands.
fn resolve_url(flag: Option<&str>) -> String {
    if let Some(u) = flag {
        return u.to_string();
    }
    if let Ok(u) = std::env::var("ROBOT_AGENT_URL") {
        if !u.is_empty() {
            return u;
        }
    }
    "http://localhost:41243".to_string()
}

fn stub(subcommand: &str, task: &str, url: &str, format: OutputFormat) {
    println!("roboctl {subcommand}: not yet implemented (see {task})");
    println!("  target:  {url}");
    println!("  format:  {format:?}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_url_flag_wins() {
        let u = resolve_url(Some("http://pi:41243"));
        assert_eq!(u, "http://pi:41243");
    }

    #[test]
    fn resolve_url_default_when_no_flag_no_env() {
        std::env::remove_var("ROBOT_AGENT_URL");
        let u = resolve_url(None);
        assert_eq!(u, "http://localhost:41243");
    }

    #[test]
    fn resolve_url_env_is_used() {
        std::env::set_var("ROBOT_AGENT_URL", "http://env-host:9999");
        let u = resolve_url(None);
        assert_eq!(u, "http://env-host:9999");
        std::env::remove_var("ROBOT_AGENT_URL");
    }
}
