//! Static `GET /.well-known/agent-card.json` handler.
//!
//! The NeoDEM server's `AgentCardResolver` reads this exactly once at robot
//! registration. We pre-build the card from `Config` at startup and serve
//! the cached `Arc<AgentCard>` on every request.
//!
//! Wire shape matches `robot-agent/src/agent/agent-card.ts:29-107` field for
//! field, including the three hardcoded skills (navigation, manipulation,
//! status_control). The `protocolVersion` is `0.2.1` to match the TS source —
//! if/when the project migrates to A2A v1, the DTO in `robot_agent_api::types`
//! and this builder both need to update together.

use std::sync::Arc;

use axum::{extract::State, Json};
use robot_agent_api::types::{
    AgentCapabilities, AgentCard, AgentProvider, AgentSkill,
};

use super::AppState;
use crate::config::Config;

/// `GET /.well-known/agent-card.json`
pub async fn get_agent_card(State(app): State<AppState>) -> Json<AgentCard> {
    Json((*app.agent_card).clone())
}

/// Build the static agent card from process configuration. Called once at
/// startup; handlers serve clones of the cached `Arc<AgentCard>`.
pub fn build(config: &Config) -> Arc<AgentCard> {
    let class_description = class_description(&config.robot_class, config.max_payload_kg);
    let description = format!(
        "{class_description}. {desc}. Can execute natural language commands for movement, picking up objects, and placing items. This robot can be controlled via A2A protocol or REST API.",
        desc = config.robot_description
    );
    // Match the TS trailing slash on the public URL.
    let url = if config.public_url.ends_with('/') {
        config.public_url.clone()
    } else {
        format!("{}/", config.public_url)
    };

    let card = AgentCard {
        protocol_version: "0.2.1".to_string(),
        name: format!("Simulated Robot: {}", config.robot_name),
        description,
        url,
        provider: AgentProvider {
            organization: "NeoDEM".to_string(),
            url: "https://neodem.io".to_string(),
        },
        version: "1.0.0".to_string(),
        capabilities: AgentCapabilities {
            streaming: true,
            push_notifications: false,
            state_transition_history: true,
        },
        default_input_modes: vec!["text".to_string()],
        default_output_modes: vec!["text".to_string(), "task-status".to_string()],
        skills: vec![navigation_skill(), manipulation_skill(), status_skill()],
        supports_authenticated_extended_card: false,
    };
    Arc::new(card)
}

fn class_description(robot_class: &str, max_payload_kg: f64) -> String {
    match robot_class {
        "lightweight" => format!(
            "A lightweight humanoid robot designed for quick, nimble movements (max payload: {max_payload_kg}kg)"
        ),
        "heavy-duty" => format!(
            "An industrial-strength robot built for heavy lifting operations (max payload: {max_payload_kg}kg)"
        ),
        _ => format!(
            "A versatile humanoid robot for general tasks (max payload: {max_payload_kg}kg)"
        ),
    }
}

fn navigation_skill() -> AgentSkill {
    AgentSkill {
        id: "navigation".to_string(),
        name: "Navigation".to_string(),
        description:
            "Move the robot to specific locations, zones, or coordinates within the facility"
                .to_string(),
        tags: vec![
            "move".into(),
            "navigate".into(),
            "go".into(),
            "travel".into(),
            "location".into(),
        ],
        examples: vec![
            "Move to Warehouse A".into(),
            "Go to coordinates (25.5, 14.2)".into(),
            "Navigate to the loading dock".into(),
            "Return to home position".into(),
            "Go to the charging station".into(),
            "Move to the entrance".into(),
        ],
        input_modes: vec!["text".into()],
        output_modes: vec!["text".into(), "task-status".into()],
    }
}

fn manipulation_skill() -> AgentSkill {
    AgentSkill {
        id: "manipulation".to_string(),
        name: "Object Manipulation".to_string(),
        description: "Pick up, carry, and place/drop objects".to_string(),
        tags: vec![
            "pickup".into(),
            "drop".into(),
            "place".into(),
            "grab".into(),
            "carry".into(),
            "hold".into(),
        ],
        examples: vec![
            "Pick up the box".into(),
            "Grab package-123".into(),
            "Drop the item here".into(),
            "Put down what you are holding".into(),
            "Pick up the pallet".into(),
        ],
        input_modes: vec!["text".into()],
        output_modes: vec!["text".into(), "task-status".into()],
    }
}

fn status_skill() -> AgentSkill {
    AgentSkill {
        id: "status_control".to_string(),
        name: "Status & Control".to_string(),
        description:
            "Query robot status, stop operations, check battery level, emergency controls"
                .to_string(),
        tags: vec![
            "status".into(),
            "stop".into(),
            "battery".into(),
            "location".into(),
            "emergency".into(),
            "halt".into(),
        ],
        examples: vec![
            "What is your current location?".into(),
            "Stop moving".into(),
            "Emergency stop".into(),
            "What is your battery level?".into(),
            "Are you carrying anything?".into(),
            "What is your status?".into(),
            "Stop all operations".into(),
        ],
        input_modes: vec!["text".into()],
        output_modes: vec!["text".into(), "task-status".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::super::{build_router, AppState};
    use crate::config::Config;
    use crate::embodiment::load_so101;
    use crate::clients::sidecar::SidecarClient;
    use crate::state::SharedState;
    use crate::telemetry::{parse_robot_type, Telemetry};
    use axum_test::TestServer;
    use robot_agent_api::types::AgentCard;

    fn test_config() -> Config {
        Config {
            port: 41243,
            robot_id: "so101-test".into(),
            robot_name: "SO101-Workshop".into(),
            robot_model: "SO-101".into(),
            robot_type: "so101".into(),
            robot_class: "lightweight".into(),
            robot_description: "SO-101 6-DOF robot arm for pick-and-place tasks".into(),
            max_payload_kg: 0.5,
            server_url: "http://server:3001".into(),
            public_url: "http://pi:41243".into(),
            hardware_sidecar_url: "http://localhost:8765".into(),
            vla_server_url: None,
            initial_x: 0.0,
            initial_y: 0.0,
            initial_zone: "Workshop".into(),
            initial_floor: "1".into(),
        }
    }

    fn test_server() -> TestServer {
        let cfg = test_config();
        let state = SharedState::from_config(&cfg);
        let embodiment = load_so101().unwrap();
        let sidecar = SidecarClient::new(&cfg.hardware_sidecar_url).unwrap();
        let telemetry =
            Telemetry::new(cfg.robot_id.clone(), parse_robot_type(&cfg.robot_type));
        let app = AppState::new(cfg, state, embodiment, sidecar, telemetry);
        TestServer::new(build_router(app)).unwrap()
    }

    #[tokio::test]
    async fn agent_card_returns_static_document() {
        let s = test_server();
        let r = s.get("/.well-known/agent-card.json").await;
        r.assert_status_ok();
        let card: AgentCard = r.json();
        assert_eq!(card.protocol_version, "0.2.1");
        assert_eq!(card.version, "1.0.0");
        assert_eq!(card.name, "Simulated Robot: SO101-Workshop");
        assert!(card.description.starts_with("A lightweight"));
        assert!(card.description.contains("max payload: 0.5kg"));
        assert!(card
            .description
            .contains("SO-101 6-DOF robot arm for pick-and-place tasks"));
        assert_eq!(card.url, "http://pi:41243/");
        assert_eq!(card.provider.organization, "NeoDEM");
        assert!(card.capabilities.streaming);
        assert!(!card.capabilities.push_notifications);
        assert!(card.capabilities.state_transition_history);
        assert_eq!(card.skills.len(), 3);
        assert_eq!(card.skills[0].id, "navigation");
        assert_eq!(card.skills[1].id, "manipulation");
        assert_eq!(card.skills[2].id, "status_control");
        assert!(!card.supports_authenticated_extended_card);
    }

    #[tokio::test]
    async fn agent_card_uses_camel_case_keys_on_wire() {
        let s = test_server();
        let v: serde_json::Value = s.get("/.well-known/agent-card.json").await.json();
        assert!(v["protocolVersion"].is_string());
        assert!(v["defaultInputModes"].is_array());
        assert!(v["defaultOutputModes"].is_array());
        assert!(v["capabilities"]["pushNotifications"].is_boolean());
        assert!(v["capabilities"]["stateTransitionHistory"].is_boolean());
        assert!(v["supportsAuthenticatedExtendedCard"].is_boolean());
        assert!(v["skills"][0]["inputModes"].is_array());
        assert!(v["skills"][0]["outputModes"].is_array());
    }

    #[tokio::test]
    async fn public_url_gets_trailing_slash() {
        let mut cfg = test_config();
        cfg.public_url = "http://no-slash:9999".into();
        let card = super::build(&cfg);
        assert_eq!(card.url, "http://no-slash:9999/");
    }

    #[tokio::test]
    async fn public_url_with_trailing_slash_kept() {
        let mut cfg = test_config();
        cfg.public_url = "http://has-slash:9999/".into();
        let card = super::build(&cfg);
        assert_eq!(card.url, "http://has-slash:9999/");
    }

    #[tokio::test]
    async fn class_description_variants() {
        for (class, expected_prefix) in [
            ("lightweight", "A lightweight"),
            ("heavy-duty", "An industrial-strength"),
            ("custom", "A versatile"),
        ] {
            let mut cfg = test_config();
            cfg.robot_class = class.into();
            let card = super::build(&cfg);
            assert!(
                card.description.starts_with(expected_prefix),
                "{class}: {}",
                card.description
            );
        }
    }
}
