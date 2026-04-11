//! `roboctl {calibrate|teleoperate|record|find-port|find-cameras}`
//!
//! These are passthrough wrappers around the `lerobot-*` Python CLIs
//! installed by `pip install lerobot`. They are NOT daemon calls —
//! stdio is inherited so interactive prompts (e.g. calibration's
//! "press ENTER") work, and the exit code of the subprocess becomes
//! the exit code of roboctl.
//!
//! Ports `robot-agent/cli/src/commands/lerobot.ts` and
//! `cli/src/utils/subprocess.ts`. Robot argument assembly (the
//! `--robot.type=X --robot.port=Y ...` flag set plus the camera JSON
//! blob) lives in [`crate::registry::robot_args`] so all five
//! commands share one helper.

use anyhow::{Context, Result};
use tokio::process::Command;
use tracing::debug;

use crate::registry::{self, robot_args, teleop_args, RobotProfile};

/// `roboctl calibrate <name> [--leader]`
///
/// All five lerobot wrappers call `std::process::exit` on subprocess
/// exit rather than returning — this matches the TS `process.exit(code)`
/// pattern and means the `dispatch` return type stays `Result<()>`.
pub async fn run_calibrate(name: String, leader: bool) -> Result<()> {
    let profile = require_profile(&name)?;
    let args = if leader {
        let Some(tel) = &profile.teleop else {
            anyhow::bail!(
                "no teleop config for {name:?}. Add with: roboctl robot add {name} --teleop-type <type> --teleop-port <port>"
            );
        };
        let mut a = vec![
            format!("--teleop.type={}", tel.teleop_type),
            format!("--teleop.port={}", tel.port),
        ];
        if let Some(id) = &tel.id {
            a.push(format!("--teleop.id={id}"));
        }
        a
    } else {
        robot_args(&profile)
    };
    let label = if leader { "leader" } else { "robot" };
    println!("Calibrating {label}: {name}");
    spawn_lerobot("lerobot-calibrate", &args).await
}

/// `roboctl teleoperate <name> [--fps N] [--display]`
pub async fn run_teleoperate(name: String, fps: u32, display: bool) -> Result<()> {
    let profile = require_profile(&name)?;
    if profile.teleop.is_none() {
        anyhow::bail!(
            "no teleop config for {name:?}. Add with: roboctl robot add {name} --teleop-type <type> --teleop-port <port>"
        );
    }
    let mut args = robot_args(&profile);
    args.extend(teleop_args(&profile));
    args.push(format!("--fps={fps}"));
    if display {
        args.push("--display_data=true".to_string());
    }
    println!("Teleoperating: {name}");
    spawn_lerobot("lerobot-teleoperate", &args).await
}

/// `roboctl record <name> --repo-id R --task T [--episodes N] [--fps N]`
pub async fn run_record(
    name: String,
    repo_id: String,
    task: String,
    episodes: u32,
    fps: u32,
) -> Result<()> {
    let profile = require_profile(&name)?;
    let mut args = robot_args(&profile);
    args.extend(teleop_args(&profile));
    args.push(format!("--dataset.repo_id={repo_id}"));
    args.push(format!("--dataset.single_task={task}"));
    args.push(format!("--dataset.num_episodes={episodes}"));
    args.push(format!("--fps={fps}"));
    println!("Recording dataset: {repo_id}");
    println!("  Robot: {name} | Task: \"{task}\" | Episodes: {episodes}");
    spawn_lerobot("lerobot-record", &args).await
}

/// `roboctl find-port`
pub async fn run_find_port() -> Result<()> {
    println!("Finding serial port...");
    spawn_lerobot("lerobot-find-port", &[]).await
}

/// `roboctl find-cameras [filter]`
pub async fn run_find_cameras(filter: Option<String>) -> Result<()> {
    println!("Finding cameras...");
    let args: Vec<String> = filter.into_iter().collect();
    spawn_lerobot("lerobot-find-cameras", &args).await
}

/// Spawn a `lerobot-*` subprocess with inherited stdio and `exit`
/// with its return code. Handles ENOENT specially: emits an install
/// hint and exits 127 (matches the TS shell `command not found`
/// convention). Never returns normally — either exits or returns Err.
async fn spawn_lerobot(program: &str, args: &[String]) -> Result<()> {
    // Print the launch line so the user sees exactly what got run.
    println!("> {program} {}\n", args.join(" "));

    debug!(program, ?args, "spawning lerobot subprocess");
    let mut cmd = Command::new(program);
    cmd.args(args);
    // `inherit` is the default for Tokio's Command stdio — no need to
    // set it explicitly. The child sees the same TTY as the parent.

    let spawn_result = cmd.spawn();
    let mut child = match spawn_result {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "\nCommand {program:?} not found.\nInstall lerobot: pip install lerobot\n"
            );
            std::process::exit(127);
        }
        Err(e) => {
            return Err(e).with_context(|| format!("failed to spawn {program}"));
        }
    };

    let status = child
        .wait()
        .await
        .with_context(|| format!("failed to wait on {program}"))?;

    let code: i32 = status.code().unwrap_or(1);
    std::process::exit(code);
}

fn require_profile(name: &str) -> Result<RobotProfile> {
    let reg = registry::load()?;
    match registry::get(&reg, name) {
        Some(p) => Ok(p.clone()),
        None => {
            let available: Vec<&String> = reg.robots.keys().collect();
            if available.is_empty() {
                anyhow::bail!(
                    "robot profile {name:?} not found. No profiles configured yet — try:\n  roboctl robot add <name> --type <type> --port <port>"
                );
            } else {
                let names: Vec<String> = available.iter().map(|s| s.to_string()).collect();
                anyhow::bail!(
                    "robot profile {name:?} not found (available: {})",
                    names.join(", ")
                );
            }
        }
    }
}

// Note: `spawn_lerobot` calls `std::process::exit`, so it's difficult
// to unit-test without forking. The ENOENT path is exercised manually
// by running `roboctl calibrate foo` on a machine without lerobot
// installed — it should print the install hint and exit 127.
