//! `roboctl history [-p PAGE] [-n LIMIT]` — list the daemon's
//! recent command execution history.
//!
//! Ports `robot-agent/cli/src/commands/history.ts`. Paginated via the
//! daemon's `/api/v1/robots/:id/commands?page=P&pageSize=N` endpoint.
//! Both the TS daemon and the Rust daemon implement this endpoint
//! now (the Rust side was added alongside this CLI command).

use anyhow::{Context, Result};
use robot_agent_api::client::RobotAgentClient;
use robot_agent_api::types::{CommandListResponse, RobotCommand};

use crate::cli::OutputFormat;
use crate::output::{header_table, status_color, use_colors};

pub async fn run(
    client: &RobotAgentClient,
    robot_id: Option<&str>,
    format: OutputFormat,
    page: u32,
    limit: u32,
    no_color: bool,
) -> Result<()> {
    if limit == 0 {
        anyhow::bail!("limit must be at least 1");
    }
    let id = resolve_robot_id(client, robot_id).await?;
    let resp = client
        .get_commands(&id, page, limit)
        .await
        .with_context(|| format!("failed to fetch /api/v1/robots/{id}/commands"))?;
    print(&resp, format, no_color)?;
    Ok(())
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

fn print(resp: &CommandListResponse, format: OutputFormat, no_color: bool) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(resp)?);
        }
        OutputFormat::Minimal => {
            // One line per command, grep-friendly.
            for cmd in &resp.commands {
                print_minimal_row(cmd);
            }
        }
        OutputFormat::Table => {
            if resp.commands.is_empty() {
                println!("(no commands in history)");
            } else {
                let colors = use_colors(no_color);
                let mut t = header_table(&["ID", "TYPE", "STATUS", "CREATED", "ERROR"]);
                for cmd in &resp.commands {
                    let id_prefix: String = cmd.id.chars().take(8).collect();
                    let created_short: String = cmd.created_at.chars().take(19).collect();
                    let err = cmd.error_message.as_deref().unwrap_or("");
                    t.add_row(vec![
                        id_prefix,
                        format!("{:?}", cmd.command_type),
                        status_color(&format!("{:?}", cmd.status), colors),
                        created_short,
                        err.to_string(),
                    ]);
                }
                println!("{t}");
            }
            if resp.pagination.total_pages > 1 {
                println!();
                println!(
                    "Page {} of {} ({} total commands)",
                    resp.pagination.page, resp.pagination.total_pages, resp.pagination.total
                );
            }
        }
    }
    Ok(())
}

fn print_minimal_row(cmd: &RobotCommand) {
    let id_prefix: String = cmd.id.chars().take(8).collect();
    let tail = cmd
        .error_message
        .as_deref()
        .map(|e| format!(" {e}"))
        .unwrap_or_default();
    println!(
        "{id_prefix} {:?} {:?}{tail}",
        cmd.command_type, cmd.status
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use robot_agent_api::types::{
        CommandPriority, CommandStatus, CommandType, Pagination,
    };

    fn sample_cmd(id: &str, status: CommandStatus) -> RobotCommand {
        RobotCommand {
            id: id.to_string(),
            robot_id: "so101-test".into(),
            command_type: CommandType::Move,
            payload: Default::default(),
            status,
            priority: CommandPriority::Normal,
            result: None,
            error_message: None,
            created_at: "2026-04-11T00:00:00Z".into(),
            started_at: None,
            completed_at: None,
        }
    }

    fn sample_list(count: usize) -> CommandListResponse {
        CommandListResponse {
            commands: (0..count)
                .map(|i| {
                    sample_cmd(
                        &format!("cmd-{i:08}-x"),
                        if i % 2 == 0 {
                            CommandStatus::Completed
                        } else {
                            CommandStatus::Failed
                        },
                    )
                })
                .collect(),
            pagination: Pagination {
                page: 1,
                page_size: 10,
                total: count as u32,
                total_pages: 1,
            },
        }
    }

    #[test]
    fn empty_list_round_trips_json() {
        let r = sample_list(0);
        let s = serde_json::to_string_pretty(&r).unwrap();
        assert!(s.contains("\"commands\": []"));
        assert!(s.contains("\"pagination\""));
    }

    #[test]
    fn minimal_row_format_has_id_prefix_and_status() {
        let cmd = sample_cmd("bfdae2a2-9866-4277-9c0f-775203c539eb", CommandStatus::Completed);
        let id_prefix: String = cmd.id.chars().take(8).collect();
        let line = format!("{id_prefix} {:?} {:?}", cmd.command_type, cmd.status);
        assert_eq!(line, "bfdae2a2 Move Completed");
    }

    #[test]
    fn pagination_camel_case_on_wire() {
        let r = sample_list(1);
        let v = serde_json::to_value(&r).unwrap();
        assert!(v["pagination"]["pageSize"].is_number());
        assert!(v["pagination"]["totalPages"].is_number());
    }
}
