//! Persistent user config for roboctl.
//!
//! Matches the TS `CliConfig` schema in
//! `robot-agent/cli/src/utils/config.ts`:
//!
//! ```text
//! default_url      default agent URL (fallback for --url)
//! default_robot_id default robot id (fallback for --robot)
//! output_format    table | json | minimal
//! color_enabled    bool
//! ```
//!
//! Stored via `confy` at the platform-native config dir:
//!
//! - macOS:  `~/Library/Application Support/roboctl/default-config.toml`
//! - Linux:  `~/.config/roboctl/default-config.toml` (or `$XDG_CONFIG_HOME/roboctl/default-config.toml`)
//! - Windows: `%APPDATA%\roboctl\default-config.toml`
//!
//! The `roboctl config {get,set,list}` subcommand manages this file
//! interactively. The URL resolution chain in `main::resolve_url` reads
//! it between `$ROBOT_AGENT_URL` and the built-in default.

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::cli::OutputFormat;

/// Confy's `app_name` — drives the directory + file name.
const APP_NAME: &str = "roboctl";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigFormat {
    Table,
    Json,
    Minimal,
}

impl Default for ConfigFormat {
    fn default() -> Self {
        Self::Table
    }
}

impl From<ConfigFormat> for OutputFormat {
    fn from(f: ConfigFormat) -> Self {
        match f {
            ConfigFormat::Table => OutputFormat::Table,
            ConfigFormat::Json => OutputFormat::Json,
            ConfigFormat::Minimal => OutputFormat::Minimal,
        }
    }
}

impl From<OutputFormat> for ConfigFormat {
    fn from(f: OutputFormat) -> Self {
        match f {
            OutputFormat::Table => ConfigFormat::Table,
            OutputFormat::Json => ConfigFormat::Json,
            OutputFormat::Minimal => ConfigFormat::Minimal,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserConfig {
    pub default_url: String,
    pub default_robot_id: Option<String>,
    pub output_format: ConfigFormat,
    pub color_enabled: bool,
}

impl Default for UserConfig {
    fn default() -> Self {
        Self {
            default_url: "http://localhost:41243".to_string(),
            default_robot_id: None,
            output_format: ConfigFormat::Table,
            color_enabled: true,
        }
    }
}

/// Load the config from the default platform path. Returns
/// `UserConfig::default()` when the file doesn't exist — `confy::load`
/// creates it on first save, not first read.
pub fn load() -> Result<UserConfig> {
    confy::load(APP_NAME, None).with_context(|| "failed to load roboctl user config")
}

/// Save the config to the default platform path.
pub fn save(cfg: &UserConfig) -> Result<()> {
    confy::store(APP_NAME, None, cfg).with_context(|| "failed to save roboctl user config")
}

/// Return the on-disk path `confy` would use. Useful for `roboctl
/// config list` output.
pub fn config_path() -> Result<PathBuf> {
    confy::get_configuration_file_path(APP_NAME, None)
        .with_context(|| "failed to resolve roboctl config path")
}

/// All keys that `roboctl config {get,set}` can address, as strings
/// matching the TS CLI. Kept as a const slice so the help text and the
/// match arms stay in sync.
pub const KNOWN_KEYS: &[&str] = &[
    "default_url",
    "default_robot_id",
    "output_format",
    "color_enabled",
];

/// Read a named field from the config as a printable string. Returns
/// `None` for unknown keys so callers can print a "known keys:" list.
pub fn get_field(cfg: &UserConfig, key: &str) -> Option<String> {
    match key {
        "default_url" => Some(cfg.default_url.clone()),
        "default_robot_id" => Some(
            cfg.default_robot_id
                .clone()
                .unwrap_or_else(|| "(unset)".to_string()),
        ),
        "output_format" => Some(match cfg.output_format {
            ConfigFormat::Table => "table".to_string(),
            ConfigFormat::Json => "json".to_string(),
            ConfigFormat::Minimal => "minimal".to_string(),
        }),
        "color_enabled" => Some(cfg.color_enabled.to_string()),
        _ => None,
    }
}

/// Write a named field on the config from a string value. Returns an
/// error for unknown keys or invalid values.
pub fn set_field(cfg: &mut UserConfig, key: &str, value: &str) -> Result<()> {
    match key {
        "default_url" => {
            cfg.default_url = value.to_string();
        }
        "default_robot_id" => {
            if value.is_empty() || value == "unset" {
                cfg.default_robot_id = None;
            } else {
                cfg.default_robot_id = Some(value.to_string());
            }
        }
        "output_format" => {
            cfg.output_format = match value {
                "table" => ConfigFormat::Table,
                "json" => ConfigFormat::Json,
                "minimal" => ConfigFormat::Minimal,
                other => {
                    anyhow::bail!("invalid output_format: {other} (want table|json|minimal)")
                }
            };
        }
        "color_enabled" => {
            cfg.color_enabled = match value {
                "true" | "on" | "1" => true,
                "false" | "off" | "0" => false,
                other => anyhow::bail!("invalid color_enabled: {other} (want true|false)"),
            };
        }
        other => anyhow::bail!("unknown config key: {other} (known: {})", KNOWN_KEYS.join(", ")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> UserConfig {
        UserConfig {
            default_url: "http://pi:41243".into(),
            default_robot_id: Some("so101-arm-001".into()),
            output_format: ConfigFormat::Json,
            color_enabled: false,
        }
    }

    #[test]
    fn defaults_match_ts_constants() {
        let cfg = UserConfig::default();
        assert_eq!(cfg.default_url, "http://localhost:41243");
        assert_eq!(cfg.default_robot_id, None);
        assert!(matches!(cfg.output_format, ConfigFormat::Table));
        assert!(cfg.color_enabled);
    }

    #[test]
    fn toml_round_trip() {
        let cfg = sample();
        let s = toml::to_string(&cfg).unwrap();
        let back: UserConfig = toml::from_str(&s).unwrap();
        assert_eq!(back.default_url, cfg.default_url);
        assert_eq!(back.default_robot_id, cfg.default_robot_id);
        assert!(matches!(back.output_format, ConfigFormat::Json));
        assert!(!back.color_enabled);
    }

    #[test]
    fn partial_config_uses_defaults_for_missing_fields() {
        // A config file written by an older roboctl version might not
        // carry every field. `#[serde(default)]` should fill in the
        // blanks.
        let toml_text = r#"default_url = "http://example:41243""#;
        let cfg: UserConfig = toml::from_str(toml_text).unwrap();
        assert_eq!(cfg.default_url, "http://example:41243");
        assert_eq!(cfg.default_robot_id, None);
        assert!(matches!(cfg.output_format, ConfigFormat::Table));
        assert!(cfg.color_enabled);
    }

    #[test]
    fn get_field_returns_values() {
        let cfg = sample();
        assert_eq!(
            get_field(&cfg, "default_url").as_deref(),
            Some("http://pi:41243")
        );
        assert_eq!(
            get_field(&cfg, "default_robot_id").as_deref(),
            Some("so101-arm-001")
        );
        assert_eq!(get_field(&cfg, "output_format").as_deref(), Some("json"));
        assert_eq!(get_field(&cfg, "color_enabled").as_deref(), Some("false"));
    }

    #[test]
    fn get_field_unset_robot_prints_placeholder() {
        let cfg = UserConfig::default();
        assert_eq!(
            get_field(&cfg, "default_robot_id").as_deref(),
            Some("(unset)")
        );
    }

    #[test]
    fn get_field_unknown_key_returns_none() {
        assert!(get_field(&UserConfig::default(), "bogus").is_none());
    }

    #[test]
    fn set_field_default_url() {
        let mut cfg = UserConfig::default();
        set_field(&mut cfg, "default_url", "http://host:9999").unwrap();
        assert_eq!(cfg.default_url, "http://host:9999");
    }

    #[test]
    fn set_field_default_robot_id_and_unset() {
        let mut cfg = UserConfig::default();
        set_field(&mut cfg, "default_robot_id", "bot-42").unwrap();
        assert_eq!(cfg.default_robot_id.as_deref(), Some("bot-42"));
        set_field(&mut cfg, "default_robot_id", "unset").unwrap();
        assert_eq!(cfg.default_robot_id, None);
        set_field(&mut cfg, "default_robot_id", "bot-43").unwrap();
        set_field(&mut cfg, "default_robot_id", "").unwrap();
        assert_eq!(cfg.default_robot_id, None);
    }

    #[test]
    fn set_field_output_format() {
        let mut cfg = UserConfig::default();
        set_field(&mut cfg, "output_format", "json").unwrap();
        assert!(matches!(cfg.output_format, ConfigFormat::Json));
        set_field(&mut cfg, "output_format", "minimal").unwrap();
        assert!(matches!(cfg.output_format, ConfigFormat::Minimal));
        set_field(&mut cfg, "output_format", "table").unwrap();
        assert!(matches!(cfg.output_format, ConfigFormat::Table));
    }

    #[test]
    fn set_field_output_format_invalid() {
        let mut cfg = UserConfig::default();
        let err = set_field(&mut cfg, "output_format", "yaml").unwrap_err();
        assert!(err.to_string().contains("invalid output_format"));
    }

    #[test]
    fn set_field_color_enabled_accepts_aliases() {
        let mut cfg = UserConfig::default();
        set_field(&mut cfg, "color_enabled", "off").unwrap();
        assert!(!cfg.color_enabled);
        set_field(&mut cfg, "color_enabled", "1").unwrap();
        assert!(cfg.color_enabled);
        set_field(&mut cfg, "color_enabled", "false").unwrap();
        assert!(!cfg.color_enabled);
    }

    #[test]
    fn set_field_unknown_key_errors() {
        let mut cfg = UserConfig::default();
        let err = set_field(&mut cfg, "bogus", "x").unwrap_err();
        assert!(err.to_string().contains("unknown config key"));
    }

    #[test]
    fn known_keys_match_get_field_accessors() {
        // Guardrail: every KNOWN_KEYS entry must be readable via
        // get_field. Catches the "added a key but forgot to wire it"
        // class of bug.
        let cfg = UserConfig::default();
        for key in KNOWN_KEYS {
            assert!(
                get_field(&cfg, key).is_some(),
                "{key} in KNOWN_KEYS but not get_field"
            );
        }
    }
}
