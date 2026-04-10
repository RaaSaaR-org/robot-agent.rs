//! roboctl — Rust port of @neodem/roboctl.
//!
//! Phase A scaffold: clap skeleton with two no-op subcommands so the workspace
//! wires up end-to-end. Real commands arrive in TASK-019..TASK-028.
//! Run `mc task next` inside this repo to see what to build next.

use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(name = "roboctl", about = "CLI client for robot-agent", version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Show robot status (stub)
    Status,
    /// Health check (stub)
    Health,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Status) => println!("roboctl status: not yet implemented (see TASK-021)"),
        Some(Command::Health) => println!("roboctl health: not yet implemented (see TASK-021)"),
        None => println!("roboctl REPL: not yet implemented (see TASK-027). Try --help."),
    }
    Ok(())
}
