//! Shared output helpers: colored status strings, battery-level
//! formatting, and pre-configured `comfy_table::Table` builders.
//!
//! Honors a global `no_color` flag threaded through every `print()`
//! call in `commands/*`. This is set from `--no-color` and the
//! standard `NO_COLOR` environment variable.
//!
//! The table style is borderless (one horizontal rule at the top and
//! bottom, blank spaces as column separators), which matches the TS
//! `cli-table3` configuration in `robot-agent/cli/src/utils/output.ts`.

use comfy_table::{Cell, ContentArrangement, Table};
use owo_colors::OwoColorize;

/// Returns `true` if colors should be disabled — honors the
/// `NO_COLOR` env var and the CLI's `--no-color` flag.
pub fn use_colors(no_color_flag: bool) -> bool {
    if no_color_flag {
        return false;
    }
    match std::env::var_os("NO_COLOR") {
        Some(v) if !v.is_empty() => false,
        _ => true,
    }
}

/// Map a status string (robot status, command status, health) to a
/// semantic color. Returns the plain string when `colors` is false.
pub fn status_color(status: &str, colors: bool) -> String {
    if !colors {
        return status.to_string();
    }
    match status {
        "online" | "Online" | "completed" | "Completed" | "healthy" => {
            status.green().to_string()
        }
        "offline" | "Offline" | "failed" | "Failed" | "error" | "Error" => {
            status.red().to_string()
        }
        "busy" | "Busy" | "executing" | "Executing" | "pending" | "Pending" => {
            status.yellow().to_string()
        }
        "charging" | "Charging" | "maintenance" | "Maintenance" => {
            status.blue().to_string()
        }
        "aborted" | "Aborted" | "timeout" | "Timeout" => status.magenta().to_string(),
        _ => status.to_string(),
    }
}

/// Format a battery level with the right urgency color. `None` means
/// AC-powered — prints a dim em-dash.
pub fn battery_text(level: Option<f64>, colors: bool) -> String {
    match level {
        None => {
            if colors {
                "— (AC powered)".dimmed().to_string()
            } else {
                "— (AC powered)".to_string()
            }
        }
        Some(b) => {
            let text = format!("{b:.0}%");
            if !colors {
                return text;
            }
            if b > 50.0 {
                text.green().to_string()
            } else if b > 20.0 {
                text.yellow().to_string()
            } else {
                text.red().to_string()
            }
        }
    }
}

/// Dim muted label used for key/value rows in the key-pair tables.
pub fn muted(s: &str, colors: bool) -> String {
    if colors {
        s.dimmed().to_string()
    } else {
        s.to_string()
    }
}

/// Bold highlight for section headers + robot names.
pub fn bold(s: &str, colors: bool) -> String {
    if colors {
        s.bold().to_string()
    } else {
        s.to_string()
    }
}

/// Color for success messages and `+ Added / + Removed` logs.
#[allow(dead_code)]
pub fn success(s: &str, colors: bool) -> String {
    if colors {
        s.green().to_string()
    } else {
        s.to_string()
    }
}

/// Color for error strings emitted in-line (not via `eprintln!`).
pub fn error(s: &str, colors: bool) -> String {
    if colors {
        s.red().to_string()
    } else {
        s.to_string()
    }
}

/// Build a borderless two-column "label: value" table ready for
/// `.add_row(...)` calls. Matches the TS style (no borders, padding
/// between columns).
pub fn kv_table() -> Table {
    let mut t = Table::new();
    t.load_preset(comfy_table::presets::NOTHING);
    t.set_content_arrangement(ContentArrangement::Dynamic);
    t
}

/// Build a bordered multi-column table (header row + body) for
/// list-style commands: `history`, `robot list`.
pub fn header_table(headers: &[&str]) -> Table {
    let mut t = Table::new();
    t.load_preset(comfy_table::presets::UTF8_HORIZONTAL_ONLY);
    t.set_content_arrangement(ContentArrangement::Dynamic);
    t.set_header(
        headers
            .iter()
            .map(|h| Cell::new(h.to_uppercase()).add_attribute(comfy_table::Attribute::Bold)),
    );
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_colors_respects_flag() {
        // Save and clear NO_COLOR for this block — otherwise the
        // test environment can toggle the result.
        let prev = std::env::var_os("NO_COLOR");
        std::env::remove_var("NO_COLOR");
        assert!(use_colors(false));
        assert!(!use_colors(true));
        // Restore
        if let Some(v) = prev {
            std::env::set_var("NO_COLOR", v);
        }
    }

    #[test]
    fn status_color_maps_known_strings() {
        // With colors off the map is an identity function.
        assert_eq!(status_color("online", false), "online");
        assert_eq!(status_color("failed", false), "failed");
        assert_eq!(status_color("unknown", false), "unknown");

        // With colors on the output contains ANSI escapes for known
        // variants but not for unknown ones.
        assert!(status_color("online", true).contains('\x1b'));
        assert!(!status_color("whatever", true).contains('\x1b'));
    }

    #[test]
    fn battery_text_none_is_ac_powered() {
        assert!(battery_text(None, false).contains("AC powered"));
        assert!(battery_text(None, true).contains("AC powered"));
    }

    #[test]
    fn battery_text_levels_pick_colors() {
        // Green > 50, yellow 20-50, red <= 20 — only check that the
        // percentage prints correctly; color codes are implementation-
        // dependent.
        assert_eq!(battery_text(Some(80.0), false), "80%");
        assert_eq!(battery_text(Some(30.0), false), "30%");
        assert_eq!(battery_text(Some(5.0), false), "5%");
    }

    #[test]
    fn kv_table_is_borderless() {
        let mut t = kv_table();
        t.add_row(vec!["Key", "Value"]);
        let rendered = t.to_string();
        // Borderless preset has no box-drawing characters.
        assert!(!rendered.contains('│'));
        assert!(!rendered.contains('─'));
    }

    #[test]
    fn header_table_has_uppercase_header() {
        let mut t = header_table(&["name", "type"]);
        t.add_row(vec!["foo", "bar"]);
        let rendered = t.to_string();
        // Header is uppercased
        assert!(rendered.contains("NAME"));
        assert!(rendered.contains("TYPE"));
    }

    #[test]
    fn muted_and_success_off_color_are_identity() {
        assert_eq!(muted("x", false), "x");
        assert_eq!(success("x", false), "x");
        assert_eq!(error("x", false), "x");
        assert_eq!(bold("x", false), "x");
    }
}
