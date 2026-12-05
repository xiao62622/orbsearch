use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

use crate::models::ProviderSettings;

const MANIFEST_JSON: &str = include_str!("../resources/orbsearch-external-research.skill.json");
pub const SKILL_PROMPT: &str = include_str!("../resources/SKILL.md");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    manifest_version: u32,
    skill: SkillMeta,
    tools: Vec<Value>,
    limits: Value,
}

#[derive(Debug, Deserialize)]
struct SkillMeta {
    id: String,
    version: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchSkillView {
    pub active: bool,
    pub reason: Option<&'static str>,
    pub skill: Option<ActiveResearchSkill>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveResearchSkill {
    pub id: String,
    pub version: String,
    pub system_prompt: &'static str,
    pub tools: Vec<Value>,
    pub limits: Value,
}

/// The skill is exposed only when the external API, the model name and the
/// research switch are all configured. Anything else returns an inactive view
/// with a reason, so the caller never has to guess.
pub fn view(settings: &ProviderSettings) -> ResearchSkillView {
    let Some(manifest) = manifest() else {
        return inactive("skill_invalid");
    };
    if manifest.manifest_version != 1 {
        return inactive("skill_invalid");
    }

    if !settings.research_enabled {
        return inactive("research_disabled");
    }

    let api_url = settings.research_api_url.trim();
    if api_url.is_empty() {
        return inactive("api_missing");
    }
    if !is_usable_api_url(api_url) {
        return inactive("api_invalid");
    }

    if settings.research_model.trim().is_empty() {
        return inactive("model_missing");
    }

    ResearchSkillView {
        active: true,
        reason: None,
        skill: Some(ActiveResearchSkill {
            id: manifest.skill.id.clone(),
            version: manifest.skill.version.clone(),
            system_prompt: SKILL_PROMPT,
            tools: manifest.tools.clone(),
            limits: manifest.limits.clone(),
        }),
    }
}

fn manifest() -> Option<&'static Manifest> {
    static MANIFEST: OnceLock<Option<Manifest>> = OnceLock::new();
    MANIFEST
        .get_or_init(|| serde_json::from_str::<Manifest>(MANIFEST_JSON).ok())
        .as_ref()
}

fn inactive(reason: &'static str) -> ResearchSkillView {
    ResearchSkillView {
        active: false,
        reason: Some(reason),
        skill: None,
    }
}

fn is_usable_api_url(input: &str) -> bool {
    let Ok(url) = url::Url::parse(input) else {
        return false;
    };
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && crate::net::validate_static_public_url(input).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{view, SKILL_PROMPT};
    use crate::models::ProviderSettings;

    fn settings(enabled: bool, api_url: &str, model: &str) -> ProviderSettings {
        ProviderSettings {
            research_enabled: enabled,
            research_api_url: api_url.into(),
            research_model: model.into(),
            ..Default::default()
        }
    }

    #[test]
    fn stays_inactive_until_all_three_settings_exist() {
        let disabled = view(&settings(false, "https://api.example.com/v1/chat", "model"));
        assert!(!disabled.active);
        assert_eq!(disabled.reason, Some("research_disabled"));
        assert!(disabled.skill.is_none());

        let missing_url = view(&settings(true, "", "model"));
        assert_eq!(missing_url.reason, Some("api_missing"));

        let missing_model = view(&settings(true, "https://api.example.com/v1/chat", "  "));
        assert_eq!(missing_model.reason, Some("model_missing"));
    }

    #[test]
    fn rejects_insecure_or_private_api_endpoints() {
        let insecure = view(&settings(true, "http://api.example.com/v1/chat", "model"));
        assert_eq!(insecure.reason, Some("api_invalid"));

        let local = view(&settings(true, "https://127.0.0.1/v1/chat", "model"));
        assert_eq!(local.reason, Some("api_invalid"));
    }

    #[test]
    fn exposes_the_embedded_prompt_and_tools_when_active() {
        let active = view(&settings(
            true,
            "https://api.example.com/v1/chat/completions",
            "research-model",
        ));

        assert!(active.active);
        assert_eq!(active.reason, None);
        let skill = active.skill.expect("skill payload");
        assert_eq!(skill.id, "orbsearch-external-research");
        assert_eq!(skill.tools.len(), 3);
        assert!(skill
            .system_prompt
            .starts_with("---\nname: orbsearch-external-research"));

        let names = skill
            .tools
            .iter()
            .filter_map(|tool| tool["function"]["name"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            vec![
                "orb_research_search",
                "orb_research_read",
                "orb_research_safety"
            ]
        );
        assert!(SKILL_PROMPT.contains("orb_research_safety"));
    }

    #[test]
    fn manifest_conditions_are_fail_closed() {
        let manifest: serde_json::Value =
            serde_json::from_str(super::MANIFEST_JSON).expect("valid manifest");
        let activation = &manifest["activation"];

        assert_eq!(activation["mode"], "all");
        assert!(activation["failClosed"].as_bool().unwrap_or(false));
        let keys = activation["conditions"]
            .as_array()
            .expect("conditions")
            .iter()
            .filter_map(|condition| condition["config"].as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            keys,
            vec!["research_enabled", "research_api_url", "research_model"]
        );
    }
}
