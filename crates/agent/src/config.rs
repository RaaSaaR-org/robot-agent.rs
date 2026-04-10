//! Process configuration loaded from environment variables (with `.env`
//! fallback). The set of supported variables matches `emai-rms/pi/.env.example`
//! exactly — nothing more, nothing less. LLM keys, federated learning, A2A,
//! and compliance settings are intentionally absent (see TASK-036..039 for
//! the dead-code rationale).

use anyhow::{Context, Result};

/// Daemon configuration. Constructed once at startup, then handed to the
/// axum app state read-only.
#[derive(Debug, Clone)]
#[allow(dead_code)] // fields are consumed by handler tasks (TASK-008..018)
pub struct Config {
    /// Bind port for the HTTP server. Default: 41243.
    pub port: u16,

    // ---- robot identity ----------------------------------------------------
    pub robot_id: String,
    pub robot_name: String,
    pub robot_model: String,
    /// e.g. `"so101"`. Drives the embodiment YAML loader (TASK-006).
    pub robot_type: String,
    /// e.g. `"lightweight"` / `"heavy-duty"`. Drives the agent-card description.
    pub robot_class: String,
    pub robot_description: String,
    pub max_payload_kg: f64,

    // ---- network ----------------------------------------------------------
    /// Server base URL (e.g. `http://100.x.x.x:3001`).
    pub server_url: String,
    /// Public URL the agent-card.json advertises (LAN/Tailscale address).
    pub public_url: String,
    /// `so101_sidecar.py` HTTP base. Default: `http://localhost:8765`.
    pub hardware_sidecar_url: String,
    /// VLA server base URL. `None` disables VLA features.
    pub vla_server_url: Option<String>,

    // ---- initial pose ------------------------------------------------------
    pub initial_x: f64,
    pub initial_y: f64,
    pub initial_zone: String,
    pub initial_floor: String,
}

impl Config {
    /// Load configuration from the process environment, optionally seeded
    /// from a `.env` file in the current directory.
    pub fn from_env() -> Result<Self> {
        // `.env` is best-effort: production Pi uses systemd EnvironmentFile.
        let _ = dotenvy::dotenv();

        Ok(Self {
            port: parse_or("PORT", 41243)?,
            robot_id: required("ROBOT_ID")?,
            robot_name: required("ROBOT_NAME")?,
            robot_model: required("ROBOT_MODEL")?,
            robot_type: required("ROBOT_TYPE")?,
            robot_class: required("ROBOT_CLASS")?,
            robot_description: optional("ROBOT_DESCRIPTION").unwrap_or_default(),
            max_payload_kg: parse_or("MAX_PAYLOAD_KG", 0.0)?,
            server_url: required("SERVER_URL")?,
            public_url: required("PUBLIC_URL")?,
            hardware_sidecar_url: optional("HARDWARE_SIDECAR_URL")
                .unwrap_or_else(|| "http://localhost:8765".to_string()),
            vla_server_url: optional("VLA_SERVER_URL"),
            initial_x: parse_or("INITIAL_X", 0.0)?,
            initial_y: parse_or("INITIAL_Y", 0.0)?,
            initial_zone: optional("INITIAL_ZONE").unwrap_or_default(),
            initial_floor: optional("INITIAL_FLOOR").unwrap_or_default(),
        })
    }
}

fn required(key: &str) -> Result<String> {
    std::env::var(key).with_context(|| format!("required env var {key} is not set"))
}

fn optional(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn parse_or<T>(key: &str, default: T) -> Result<T>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match optional(key) {
        Some(v) => v
            .parse::<T>()
            .map_err(|e| anyhow::anyhow!("env var {key}={v}: {e}")),
        None => Ok(default),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Env var manipulation must be serialized — Rust's test runner is
    // multi-threaded and `std::env::set_var` is process-global.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    const REQUIRED: &[&str] = &[
        "ROBOT_ID",
        "ROBOT_NAME",
        "ROBOT_MODEL",
        "ROBOT_TYPE",
        "ROBOT_CLASS",
        "SERVER_URL",
        "PUBLIC_URL",
    ];

    const OPTIONAL: &[&str] = &[
        "PORT",
        "ROBOT_DESCRIPTION",
        "MAX_PAYLOAD_KG",
        "HARDWARE_SIDECAR_URL",
        "VLA_SERVER_URL",
        "INITIAL_X",
        "INITIAL_Y",
        "INITIAL_ZONE",
        "INITIAL_FLOOR",
    ];

    fn clear_all() {
        for k in REQUIRED.iter().chain(OPTIONAL.iter()) {
            std::env::remove_var(k);
        }
    }

    fn set_required() {
        std::env::set_var("ROBOT_ID", "so101-arm-001");
        std::env::set_var("ROBOT_NAME", "SO101-Workshop");
        std::env::set_var("ROBOT_MODEL", "SO-101");
        std::env::set_var("ROBOT_TYPE", "so101");
        std::env::set_var("ROBOT_CLASS", "lightweight");
        std::env::set_var("SERVER_URL", "http://server:3001");
        std::env::set_var("PUBLIC_URL", "http://pi:41243");
    }

    #[test]
    fn loads_with_required_vars_and_defaults() {
        let _g = ENV_LOCK.lock().unwrap();
        clear_all();
        set_required();
        let cfg = Config::from_env().unwrap();
        assert_eq!(cfg.port, 41243);
        assert_eq!(cfg.robot_id, "so101-arm-001");
        assert_eq!(cfg.robot_type, "so101");
        assert_eq!(cfg.hardware_sidecar_url, "http://localhost:8765");
        assert_eq!(cfg.vla_server_url, None);
        assert_eq!(cfg.max_payload_kg, 0.0);
    }

    #[test]
    fn missing_required_var_errors_with_name() {
        let _g = ENV_LOCK.lock().unwrap();
        clear_all();
        set_required();
        std::env::remove_var("SERVER_URL");
        let err = Config::from_env().unwrap_err();
        assert!(
            err.to_string().contains("SERVER_URL"),
            "error should name the missing var, got: {err}"
        );
    }

    #[test]
    fn parses_pi_env_example_verbatim() {
        let _g = ENV_LOCK.lock().unwrap();
        clear_all();
        // Mirror emai-rms/pi/.env.example exactly.
        std::env::set_var("PORT", "41243");
        std::env::set_var("SERVER_URL", "http://100.x.x.VPS:3001");
        std::env::set_var("PUBLIC_URL", "http://100.x.x.PI:41243");
        std::env::set_var("ROBOT_ID", "so101-arm-001");
        std::env::set_var("ROBOT_NAME", "SO101-Workshop");
        std::env::set_var("ROBOT_MODEL", "SO-101");
        std::env::set_var("ROBOT_TYPE", "so101");
        std::env::set_var("ROBOT_CLASS", "lightweight");
        std::env::set_var("MAX_PAYLOAD_KG", "0.5");
        std::env::set_var(
            "ROBOT_DESCRIPTION",
            "SO-101 6-DOF robot arm for pick-and-place tasks",
        );
        std::env::set_var("INITIAL_X", "0.0");
        std::env::set_var("INITIAL_Y", "0.0");
        std::env::set_var("INITIAL_ZONE", "Workshop");
        std::env::set_var("INITIAL_FLOOR", "1");
        std::env::set_var("HARDWARE_SIDECAR_URL", "http://localhost:8765");
        std::env::set_var("VLA_SERVER_URL", "http://100.x.x.MAC:8000");

        let cfg = Config::from_env().unwrap();
        assert_eq!(cfg.port, 41243);
        assert_eq!(cfg.max_payload_kg, 0.5);
        assert_eq!(cfg.initial_zone, "Workshop");
        assert_eq!(
            cfg.vla_server_url.as_deref(),
            Some("http://100.x.x.MAC:8000")
        );
        assert_eq!(
            cfg.robot_description,
            "SO-101 6-DOF robot arm for pick-and-place tasks"
        );
    }

    #[test]
    fn empty_optional_treated_as_unset() {
        let _g = ENV_LOCK.lock().unwrap();
        clear_all();
        set_required();
        std::env::set_var("VLA_SERVER_URL", "");
        let cfg = Config::from_env().unwrap();
        assert_eq!(cfg.vla_server_url, None);
    }

    #[test]
    fn invalid_int_errors() {
        let _g = ENV_LOCK.lock().unwrap();
        clear_all();
        set_required();
        std::env::set_var("PORT", "not-a-number");
        let err = Config::from_env().unwrap_err();
        assert!(err.to_string().contains("PORT"));
    }
}
