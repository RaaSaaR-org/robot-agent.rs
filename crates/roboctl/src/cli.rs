//! Clap-based CLI definition. Structure mirrors the TS
//! `@neodem/roboctl` tree in `robot-agent/cli/src/cli.ts` so
//! `--help` output is drop-in comparable with the TS version.
//!
//! This module is **parsing only** — each subcommand's actual behavior
//! lands in its own task (TASK-021..026). `main.rs` matches on the
//! parsed [`Command`] and currently prints "not yet implemented" for
//! every branch.

use clap::{Parser, Subcommand};

/// Global flags and top-level subcommand.
#[derive(Parser, Debug)]
#[command(
    name = "roboctl",
    version,
    about = "CLI tool for controlling robot agents",
    long_about = None
)]
pub struct Cli {
    /// Robot agent URL.
    ///
    /// Resolution order: `--url` flag → `ROBOT_AGENT_URL` env → persistent
    /// config file (TASK-020) → `http://localhost:41243`.
    #[arg(short = 'u', long, global = true)]
    pub url: Option<String>,

    /// Robot ID. Auto-detected from the agent's `/health` response
    /// when not specified.
    #[arg(short = 'r', long, global = true)]
    pub robot: Option<String>,

    /// Output format.
    #[arg(
        short = 'f',
        long,
        value_enum,
        default_value_t = OutputFormat::Table,
        global = true,
    )]
    pub format: OutputFormat,

    /// Disable ANSI colored output.
    #[arg(long, global = true, default_value_t = false)]
    pub no_color: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    Table,
    Json,
    Minimal,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Health check — GET /api/v1/health
    Health,

    /// Show robot status (battery, location, held object)
    Status,

    /// Robot telemetry (CPU / memory / joint states)
    Telemetry {
        /// Keep polling and re-rendering live
        #[arg(long, short = 'w')]
        watch: bool,
        /// Polling interval in seconds (watch mode only)
        #[arg(long, short = 'i', default_value_t = 2)]
        interval: u64,
    },

    /// Command execution history
    History {
        /// Page number (1-indexed)
        #[arg(short = 'p', long, default_value_t = 1)]
        page: u32,
        /// Number of commands per page
        #[arg(short = 'n', long, default_value_t = 10)]
        limit: u32,
    },

    /// Move robot to coordinates
    Move {
        /// X coordinate
        x: f64,
        /// Y coordinate
        y: f64,
        /// Zone name (optional)
        #[arg(long)]
        zone: Option<String>,
        /// Floor name (optional)
        #[arg(long)]
        floor: Option<String>,
    },

    /// Stop robot movement
    Stop,

    /// Emergency stop (immediate halt + latches until reset)
    #[command(alias = "estop")]
    EmergencyStop {
        /// Reason string recorded in the e-stop event
        #[arg(long)]
        reason: Option<String>,
    },

    /// Pick up an object
    Pickup {
        /// Object identifier
        object_id: String,
    },

    /// Drop the currently-held object
    Drop,

    /// Go to the charging station
    Charge,

    /// Return to the home position
    Home,

    /// Manage persistent robot profiles used by `lerobot` commands
    #[command(subcommand)]
    Robot(RobotCommand),

    /// Calibrate a robot via lerobot
    Calibrate {
        /// Profile name
        name: String,
        /// Calibrate the teleop leader arm instead of the follower
        #[arg(long)]
        leader: bool,
    },

    /// Teleoperate a robot via lerobot
    Teleoperate {
        /// Profile name
        name: String,
        /// Control frequency in Hz
        #[arg(long, default_value_t = 60)]
        fps: u32,
        /// Display camera feed during teleop
        #[arg(long)]
        display: bool,
    },

    /// Record a dataset via lerobot
    Record {
        /// Profile name
        name: String,
        /// HuggingFace dataset repo (user/name)
        #[arg(long = "repo-id", value_name = "REPO")]
        repo_id: String,
        /// Task description
        #[arg(long)]
        task: String,
        /// Number of episodes to record
        #[arg(long, default_value_t = 10)]
        episodes: u32,
        /// Control frequency in Hz
        #[arg(long, default_value_t = 60)]
        fps: u32,
    },

    /// Find the serial port for a connected robot (interactive)
    FindPort,

    /// Discover connected cameras
    FindCameras {
        /// Optional filter string (e.g. model name)
        filter: Option<String>,
    },

    /// Manage persistent roboctl user config
    #[command(subcommand)]
    Config(ConfigCommand),
}

#[derive(Subcommand, Debug)]
pub enum ConfigCommand {
    /// Show all config keys + their current values
    List,
    /// Print one config value
    Get {
        /// Key name (e.g. `default_url`)
        key: String,
    },
    /// Set a config value and save to disk
    Set {
        /// Key name (e.g. `default_url`)
        key: String,
        /// Value string
        value: String,
    },
    /// Print the on-disk path roboctl uses for its config file
    Path,
}

#[derive(Subcommand, Debug)]
pub enum RobotCommand {
    /// Add or update a robot profile
    Add {
        /// Profile name
        name: String,
        /// Robot type (e.g. so101_follower)
        #[arg(long = "type", value_name = "TYPE")]
        robot_type: String,
        /// Serial port path (e.g. /dev/ttyACM0)
        #[arg(long)]
        port: String,
        /// Robot ID passed to LeRobot (defaults to name)
        #[arg(long)]
        id: Option<String>,
        /// Calibration directory
        #[arg(long = "calibration-dir")]
        calibration_dir: Option<String>,
        /// Teleop leader type (e.g. so101_leader)
        #[arg(long = "teleop-type")]
        teleop_type: Option<String>,
        /// Teleop leader serial port
        #[arg(long = "teleop-port")]
        teleop_port: Option<String>,
        /// Teleop leader ID
        #[arg(long = "teleop-id")]
        teleop_id: Option<String>,
    },
    /// List all robot profiles
    List,
    /// Show details of a robot profile
    Show {
        /// Profile name
        name: String,
    },
    /// Remove a robot profile
    Remove {
        /// Profile name
        name: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn help_does_not_panic() {
        // `try_parse_from` with --help returns an Err whose kind is
        // DisplayHelp; nothing should panic.
        let err = Cli::try_parse_from(["roboctl", "--help"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
    }

    #[test]
    fn version_flag_returns_display_version() {
        let err = Cli::try_parse_from(["roboctl", "--version"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
    }

    #[test]
    fn no_subcommand_parses() {
        let cli = Cli::try_parse_from(["roboctl"]).unwrap();
        assert!(cli.command.is_none());
    }

    #[test]
    fn status_parses() {
        let cli = Cli::try_parse_from(["roboctl", "status"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Status)));
    }

    #[test]
    fn health_parses() {
        let cli = Cli::try_parse_from(["roboctl", "health"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Health)));
    }

    #[test]
    fn telemetry_watch_flag() {
        let cli = Cli::try_parse_from(["roboctl", "telemetry"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Telemetry {
                watch: false,
                interval: 2
            })
        ));
        let cli = Cli::try_parse_from(["roboctl", "telemetry", "--watch"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Telemetry {
                watch: true,
                interval: 2
            })
        ));
        let cli = Cli::try_parse_from([
            "roboctl",
            "telemetry",
            "--watch",
            "--interval",
            "5",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Telemetry {
                watch: true,
                interval: 5
            })
        ));
    }

    #[test]
    fn history_defaults_and_flags() {
        let cli = Cli::try_parse_from(["roboctl", "history"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::History { page: 1, limit: 10 })
        ));
        let cli =
            Cli::try_parse_from(["roboctl", "history", "-p", "3", "-n", "25"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::History { page: 3, limit: 25 })
        ));
    }

    #[test]
    fn move_takes_two_positional_args() {
        let cli = Cli::try_parse_from(["roboctl", "move", "3.5", "7.0"]).unwrap();
        match cli.command {
            Some(Command::Move { x, y, zone, floor }) => {
                assert_eq!(x, 3.5);
                assert_eq!(y, 7.0);
                assert!(zone.is_none());
                assert!(floor.is_none());
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    #[test]
    fn move_with_zone_and_floor() {
        let cli = Cli::try_parse_from([
            "roboctl", "move", "1.0", "2.0", "--zone", "A", "--floor", "1",
        ])
        .unwrap();
        match cli.command {
            Some(Command::Move { zone, floor, .. }) => {
                assert_eq!(zone.as_deref(), Some("A"));
                assert_eq!(floor.as_deref(), Some("1"));
            }
            _ => panic!("expected Move"),
        }
    }

    #[test]
    fn emergency_stop_with_reason() {
        let cli = Cli::try_parse_from([
            "roboctl",
            "emergency-stop",
            "--reason",
            "testing",
        ])
        .unwrap();
        match cli.command {
            Some(Command::EmergencyStop { reason }) => {
                assert_eq!(reason.as_deref(), Some("testing"));
            }
            _ => panic!("expected EmergencyStop"),
        }
    }

    #[test]
    fn pickup_requires_object_id() {
        let err = Cli::try_parse_from(["roboctl", "pickup"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);

        let cli = Cli::try_parse_from(["roboctl", "pickup", "box-42"]).unwrap();
        match cli.command {
            Some(Command::Pickup { object_id }) => assert_eq!(object_id, "box-42"),
            _ => panic!("expected Pickup"),
        }
    }

    #[test]
    fn global_flags_are_parsed() {
        let cli = Cli::try_parse_from([
            "roboctl",
            "--url",
            "http://pi:41243",
            "--robot",
            "so101-arm-001",
            "--format",
            "json",
            "--no-color",
            "status",
        ])
        .unwrap();
        assert_eq!(cli.url.as_deref(), Some("http://pi:41243"));
        assert_eq!(cli.robot.as_deref(), Some("so101-arm-001"));
        assert_eq!(cli.format, OutputFormat::Json);
        assert!(cli.no_color);
        assert!(matches!(cli.command, Some(Command::Status)));
    }

    #[test]
    fn robot_subcommands_parse() {
        let cli = Cli::try_parse_from(["roboctl", "robot", "list"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Robot(RobotCommand::List))
        ));

        let cli = Cli::try_parse_from([
            "roboctl",
            "robot",
            "add",
            "my-so101",
            "--type",
            "so101_follower",
            "--port",
            "/dev/ttyACM0",
        ])
        .unwrap();
        match cli.command {
            Some(Command::Robot(RobotCommand::Add {
                name,
                robot_type,
                port,
                id,
                teleop_type,
                teleop_port,
                ..
            })) => {
                assert_eq!(name, "my-so101");
                assert_eq!(robot_type, "so101_follower");
                assert_eq!(port, "/dev/ttyACM0");
                assert!(id.is_none());
                assert!(teleop_type.is_none());
                assert!(teleop_port.is_none());
            }
            _ => panic!("expected Robot::Add"),
        }
    }

    #[test]
    fn robot_add_with_teleop() {
        let cli = Cli::try_parse_from([
            "roboctl",
            "robot",
            "add",
            "my-so101",
            "--type",
            "so101_follower",
            "--port",
            "/dev/ttyACM0",
            "--id",
            "so101-arm-001",
            "--calibration-dir",
            "/tmp/cal",
            "--teleop-type",
            "so101_leader",
            "--teleop-port",
            "/dev/ttyACM1",
            "--teleop-id",
            "leader-01",
        ])
        .unwrap();
        match cli.command {
            Some(Command::Robot(RobotCommand::Add {
                id,
                calibration_dir,
                teleop_type,
                teleop_port,
                teleop_id,
                ..
            })) => {
                assert_eq!(id.as_deref(), Some("so101-arm-001"));
                assert_eq!(calibration_dir.as_deref(), Some("/tmp/cal"));
                assert_eq!(teleop_type.as_deref(), Some("so101_leader"));
                assert_eq!(teleop_port.as_deref(), Some("/dev/ttyACM1"));
                assert_eq!(teleop_id.as_deref(), Some("leader-01"));
            }
            _ => panic!("expected Robot::Add"),
        }
    }

    #[test]
    fn lerobot_passthrough_commands_parse() {
        let cli = Cli::try_parse_from(["roboctl", "calibrate", "my-so101"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Calibrate { ref name, leader: false }) if name == "my-so101"
        ));
        let cli = Cli::try_parse_from(["roboctl", "calibrate", "my-so101", "--leader"])
            .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Calibrate { leader: true, .. })
        ));

        let cli = Cli::try_parse_from(["roboctl", "teleoperate", "my-so101"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Teleoperate {
                ref name,
                fps: 60,
                display: false
            }) if name == "my-so101"
        ));
        let cli = Cli::try_parse_from([
            "roboctl",
            "teleoperate",
            "my-so101",
            "--fps",
            "30",
            "--display",
        ])
        .unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Teleoperate {
                fps: 30,
                display: true,
                ..
            })
        ));

        // record requires --repo-id + --task
        let err = Cli::try_parse_from(["roboctl", "record", "my-so101"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
        let cli = Cli::try_parse_from([
            "roboctl",
            "record",
            "my-so101",
            "--repo-id",
            "user/dataset",
            "--task",
            "pick the red cube",
        ])
        .unwrap();
        match cli.command {
            Some(Command::Record {
                name,
                repo_id,
                task,
                episodes,
                fps,
            }) => {
                assert_eq!(name, "my-so101");
                assert_eq!(repo_id, "user/dataset");
                assert_eq!(task, "pick the red cube");
                assert_eq!(episodes, 10);
                assert_eq!(fps, 60);
            }
            _ => panic!("expected Record"),
        }

        let cli = Cli::try_parse_from(["roboctl", "find-port"]).unwrap();
        assert!(matches!(cli.command, Some(Command::FindPort)));
        let cli = Cli::try_parse_from(["roboctl", "find-cameras"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::FindCameras { filter: None })
        ));
        let cli =
            Cli::try_parse_from(["roboctl", "find-cameras", "logitech"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::FindCameras { filter: Some(ref f) }) if f == "logitech"
        ));
    }

    #[test]
    fn config_list_parses() {
        let cli = Cli::try_parse_from(["roboctl", "config", "list"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Config(ConfigCommand::List))
        ));
    }

    #[test]
    fn config_get_parses() {
        let cli = Cli::try_parse_from(["roboctl", "config", "get", "default_url"]).unwrap();
        match cli.command {
            Some(Command::Config(ConfigCommand::Get { key })) => {
                assert_eq!(key, "default_url");
            }
            _ => panic!("expected Config::Get"),
        }
    }

    #[test]
    fn config_set_parses() {
        let cli = Cli::try_parse_from([
            "roboctl",
            "config",
            "set",
            "default_url",
            "http://pi:41243",
        ])
        .unwrap();
        match cli.command {
            Some(Command::Config(ConfigCommand::Set { key, value })) => {
                assert_eq!(key, "default_url");
                assert_eq!(value, "http://pi:41243");
            }
            _ => panic!("expected Config::Set"),
        }
    }

    #[test]
    fn config_path_parses() {
        let cli = Cli::try_parse_from(["roboctl", "config", "path"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Command::Config(ConfigCommand::Path))
        ));
    }

    #[test]
    fn unknown_subcommand_errors() {
        let err = Cli::try_parse_from(["roboctl", "bogus"]).unwrap_err();
        // clap returns either UnknownArgument or InvalidSubcommand depending
        // on version; accept both.
        assert!(matches!(
            err.kind(),
            clap::error::ErrorKind::InvalidSubcommand
                | clap::error::ErrorKind::UnknownArgument
        ));
    }
}
