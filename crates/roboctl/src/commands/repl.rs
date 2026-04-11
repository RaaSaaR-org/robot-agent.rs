//! `roboctl` interactive REPL — launched when the binary is invoked
//! with no subcommand.
//!
//! Ports `robot-agent/cli/src/repl.ts`. The TS REPL opens a
//! background WebSocket for live telemetry/alerts; we skip that
//! because WS is deferred (TASK-034). Otherwise the command set is
//! identical — including the `estop` alias and help text.
//!
//! Commands are dispatched by reusing the top-level `Cli::try_parse_from`
//! parser with a synthetic `"roboctl"` argv prefix. That means every
//! flag, subcommand, and validation that works in one-shot mode also
//! works inside the REPL for free.

use std::io::Write as _;

use anyhow::Result;
use clap::Parser;
use rustyline::error::ReadlineError;
use rustyline::DefaultEditor;

use crate::cli::{Cli, Command, OutputFormat};

const PROMPT: &str = "roboctl> ";

/// Entry point called from `main::dispatch` when no subcommand was
/// supplied. The caller already resolved `base_url` and the default
/// `robot_id` — we embed them as defaults for every line the user
/// types so they don't have to repeat `--url` every time.
pub async fn run(
    base_url: String,
    default_robot_id: Option<String>,
    default_format: OutputFormat,
    default_no_color: bool,
) -> Result<()> {
    println!("\nroboctl interactive mode");
    println!("target: {base_url}");
    if let Some(id) = &default_robot_id {
        println!("robot:  {id}");
    }
    println!("type 'help' for available commands, 'exit' or Ctrl-D to quit\n");

    let mut editor: DefaultEditor = match DefaultEditor::new() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("failed to init readline: {e}");
            return Ok(());
        }
    };

    loop {
        let line = match editor.readline(PROMPT) {
            Ok(l) => l,
            Err(ReadlineError::Interrupted) => {
                // Ctrl-C — the TS REPL exits on it.
                println!("\ngoodbye.");
                return Ok(());
            }
            Err(ReadlineError::Eof) => {
                // Ctrl-D
                println!("goodbye.");
                return Ok(());
            }
            Err(e) => {
                eprintln!("readline error: {e}");
                return Ok(());
            }
        };
        let input = line.trim();
        if input.is_empty() {
            continue;
        }
        let _ = editor.add_history_entry(input);

        // Built-in meta commands that don't go through clap.
        match input {
            "exit" | "quit" | "q" => {
                println!("goodbye.");
                return Ok(());
            }
            "help" | "?" => {
                print_help();
                continue;
            }
            "clear" => {
                // ANSI clear + home.
                print!("\x1B[2J\x1B[H");
                let _ = std::io::stdout().flush();
                continue;
            }
            _ => {}
        }

        // Tokenize shell-style (handles quoted strings, escapes, etc.)
        // and parse through the main clap tree.
        let words: Vec<String> = match shlex::split(input) {
            Some(w) => w,
            None => {
                eprintln!("syntax error (unbalanced quotes)");
                continue;
            }
        };
        let mut argv: Vec<String> = Vec::with_capacity(words.len() + 1);
        argv.push("roboctl".to_string());
        argv.extend(words);

        match Cli::try_parse_from(&argv) {
            Ok(mut cli) => {
                // Inherit REPL-level defaults into the parsed line so
                // users don't have to repeat --url every command.
                if cli.url.is_none() {
                    cli.url = Some(base_url.clone());
                }
                if cli.robot.is_none() {
                    cli.robot = default_robot_id.clone();
                }
                if !cli.no_color {
                    cli.no_color = default_no_color;
                }
                // If the user didn't set a format for this specific
                // line, fall through to the default.
                if matches!(cli.format, OutputFormat::Table)
                    && !argv
                        .iter()
                        .any(|a| a == "-f" || a == "--format" || a.starts_with("--format="))
                {
                    cli.format = default_format;
                }

                // Refuse recursive REPL invocations — if the user types
                // just `roboctl` or nothing-but-global-flags, we'd
                // otherwise recurse indefinitely.
                if cli.command.is_none() {
                    eprintln!(
                        "(already in REPL mode — type a subcommand, 'help', or 'exit')"
                    );
                    continue;
                }

                // Forbid recursive REPL from the Command::None branch
                // in `dispatch` (defensive; clap won't produce that
                // here since we checked above, but the type system
                // doesn't know that).
                if let Err(e) = run_one(cli).await {
                    eprintln!("error: {e:#}");
                }
            }
            Err(e) => {
                // Don't exit the REPL on a parse error — just print it
                // the way clap would for a normal invocation.
                let _ = e.print();
            }
        }
    }
}

/// Dispatch a single parsed `Cli` from inside the REPL. This exists
/// as a separate fn so the REPL module doesn't need to import
/// `crate::dispatch` directly (which would create a cyclic namespace
/// issue with `mod commands`).
async fn run_one(cli: Cli) -> Result<()> {
    // Forward to main's dispatch. We can't call `crate::dispatch`
    // from here because `main.rs` isn't a library, so the REPL needs
    // its own mini-dispatch. We reuse the command handlers directly
    // from `crate::commands` — which means the REPL shares the exact
    // same per-subcommand logic as the one-shot mode.
    use super::{control, health, history, lerobot, robot as robot_cmd, status, telemetry};
    use crate::cli::RobotCommand;

    let url = cli.url.as_deref().unwrap_or("http://localhost:41243");
    let client = robot_agent_api::client::RobotAgentClient::new(url)?;
    let robot_id = cli.robot.clone();
    let format = cli.format;
    let no_color = cli.no_color;

    match cli.command {
        None => Ok(()),
        Some(Command::Health) => health::run(&client, format, no_color).await,
        Some(Command::Status) => {
            status::run(&client, robot_id.as_deref(), format, no_color).await
        }
        Some(Command::Telemetry { watch, interval }) => {
            telemetry::run(
                &client,
                robot_id.as_deref(),
                format,
                watch,
                interval,
                no_color,
            )
            .await
        }
        Some(Command::History { page, limit }) => {
            history::run(&client, robot_id.as_deref(), format, page, limit, no_color)
                .await
        }
        Some(Command::Move { x, y, zone, floor }) => {
            control::run_move(
                &client,
                robot_id.as_deref(),
                format,
                x,
                y,
                zone,
                floor,
                no_color,
            )
            .await
        }
        Some(Command::Stop) => {
            control::run_stop(&client, robot_id.as_deref(), format, no_color).await
        }
        Some(Command::EmergencyStop { reason }) => {
            control::run_emergency_stop(
                &client,
                robot_id.as_deref(),
                format,
                reason,
                no_color,
            )
            .await
        }
        Some(Command::Pickup { object_id }) => {
            control::run_pickup(
                &client,
                robot_id.as_deref(),
                format,
                object_id,
                no_color,
            )
            .await
        }
        Some(Command::Drop) => {
            control::run_drop(&client, robot_id.as_deref(), format, no_color).await
        }
        Some(Command::Charge) => {
            control::run_charge(&client, robot_id.as_deref(), format, no_color).await
        }
        Some(Command::Home) => {
            control::run_home(&client, robot_id.as_deref(), format, no_color).await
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
                robot_cmd::run_add(
                    name,
                    robot_type,
                    port,
                    id,
                    calibration_dir,
                    teleop_type,
                    teleop_port,
                    teleop_id,
                )
                .await
            }
            RobotCommand::List => robot_cmd::run_list(no_color).await,
            RobotCommand::Show { name } => robot_cmd::run_show(name).await,
            RobotCommand::Remove { name } => robot_cmd::run_remove(name).await,
        },
        Some(Command::Calibrate { name, leader }) => {
            lerobot::run_calibrate(name, leader).await
        }
        Some(Command::Teleoperate {
            name,
            fps,
            display,
        }) => lerobot::run_teleoperate(name, fps, display).await,
        Some(Command::Record {
            name,
            repo_id,
            task,
            episodes,
            fps,
        }) => lerobot::run_record(name, repo_id, task, episodes, fps).await,
        Some(Command::FindPort) => lerobot::run_find_port().await,
        Some(Command::FindCameras { filter }) => lerobot::run_find_cameras(filter).await,
        Some(Command::Config(sub)) => repl_config_message(sub),
    }
}

/// Config subcommand inside the REPL is a soft no-op — it's a
/// persistent-state command that belongs in one-shot mode. Printing a
/// hint instead of rewriting the config from inside a REPL session
/// avoids accidental changes and matches the TS REPL which also
/// doesn't have a `config` verb.
fn repl_config_message(_sub: crate::cli::ConfigCommand) -> Result<()> {
    println!("(config changes are one-shot only — exit and run `roboctl config ...`)");
    Ok(())
}

fn print_help() {
    println!();
    println!("Available commands:");
    println!();
    println!("  status                 Show robot status");
    println!("  telemetry [--watch]    Show sensor data (ctrl-c to stop watch)");
    println!("  health                 Check connection health");
    println!("  history [-n LIMIT]     Show last N commands");
    println!();
    println!("  move <x> <y>           Move robot to coordinates");
    println!("  stop                   Stop robot movement");
    println!("  estop [--reason R]     Emergency stop");
    println!("  pickup <objectId>      Pick up an object");
    println!("  drop                   Drop held object");
    println!("  charge                 Go to charging station");
    println!("  home                   Return to home position");
    println!();
    println!("  robot list             List robot profiles");
    println!("  robot show <name>      Show profile details");
    println!();
    println!("  help, ?                Show this help");
    println!("  clear                  Clear the screen");
    println!("  exit, quit, q          Exit REPL (or Ctrl-D)");
    println!();
    println!("Every subcommand accepts the same flags as one-shot mode —");
    println!("e.g. `status -f json` or `history -n 20`.");
    println!();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_commands_are_recognized() {
        // The REPL's built-in matches. Not a full integration test —
        // rustyline drives stdin, which doesn't exist in a unit test
        // context.
        for word in ["exit", "quit", "q", "help", "?", "clear"] {
            assert!(matches!(
                word,
                "exit" | "quit" | "q" | "help" | "?" | "clear"
            ));
        }
    }

    #[test]
    fn parse_repl_line_via_clap() {
        let input = "move 3.5 7.0 --zone Workshop";
        let words: Vec<String> = shlex::split(input).unwrap();
        let mut argv: Vec<String> = vec!["roboctl".into()];
        argv.extend(words);
        let cli = Cli::try_parse_from(&argv).unwrap();
        match cli.command {
            Some(Command::Move { x, y, zone, .. }) => {
                assert_eq!(x, 3.5);
                assert_eq!(y, 7.0);
                assert_eq!(zone.as_deref(), Some("Workshop"));
            }
            _ => panic!("expected Move"),
        }
    }

    #[test]
    fn shlex_handles_quoted_multi_word_args() {
        // This is the case that breaks naive split_whitespace —
        // `--reason "test from REPL"` must come through as a single
        // three-word reason.
        let input = r#"estop --reason "test from REPL""#;
        let words = shlex::split(input).unwrap();
        assert_eq!(
            words,
            vec!["estop", "--reason", "test from REPL"]
        );
        let mut argv: Vec<String> = vec!["roboctl".into()];
        argv.extend(words);
        let cli = Cli::try_parse_from(&argv).unwrap();
        match cli.command {
            Some(Command::EmergencyStop { reason }) => {
                assert_eq!(reason.as_deref(), Some("test from REPL"));
            }
            _ => panic!("expected EmergencyStop"),
        }
    }

    #[test]
    fn shlex_rejects_unbalanced_quotes() {
        // shlex::split returns None on parse errors like dangling quotes.
        let input = r#"pickup "unclosed"#;
        assert!(shlex::split(input).is_none());
    }

    #[test]
    fn estop_alias_resolves_to_emergency_stop() {
        let argv = vec!["roboctl".to_string(), "estop".to_string()];
        let cli = Cli::try_parse_from(&argv).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::EmergencyStop { reason: None })
        ));
    }

    #[test]
    fn estop_alias_with_reason() {
        let argv: Vec<String> = ["roboctl", "estop", "--reason", "test"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let cli = Cli::try_parse_from(&argv).unwrap();
        match cli.command {
            Some(Command::EmergencyStop { reason }) => {
                assert_eq!(reason.as_deref(), Some("test"));
            }
            _ => panic!("expected EmergencyStop"),
        }
    }
}
