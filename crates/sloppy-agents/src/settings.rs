//! owner: D8-WP5 — 80 §6.3 R64–R67: AgentSettings load/save

use sloppy_core::json::write_json_tabs;
use sloppy_core::paths::{agent_settings_path, settings_dir};
use sloppy_core::types::AgentSettings;
use sloppy_core::{Result, types::check_model};

/// R67: the defaults overlaid with the file, field by field; a missing or invalid file is `{}`.
pub(crate) async fn load_settings() -> AgentSettings {
    let saved = tokio::fs::read(agent_settings_path())
        .await
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .unwrap_or_default();
    AgentSettings::from(saved)
}

/// R38: writes them, then every session's process starts again with them once it's between turns.
pub(crate) async fn save_settings(settings: &AgentSettings) -> Result<()> {
    tokio::fs::create_dir_all(settings_dir()).await?;
    write_json_tabs(&agent_settings_path(), settings).await?;
    crate::sessions::settings_changed();
    Ok(())
}

/// R67: the wrapper trimmed and the model checked; the rest are typed already.
pub(crate) fn normalise(settings: AgentSettings) -> Result<AgentSettings> {
    check_model(&settings.model)?;
    Ok(AgentSettings {
        wrapper: sloppy_core::js::js_trim(&settings.wrapper).to_string(),
        ..settings
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalising_trims_the_wrapper_and_checks_the_model() {
        let s = AgentSettings {
            wrapper: "  nono run -- ".into(),
            ..AgentSettings::default()
        };
        assert_eq!(normalise(s).unwrap().wrapper, "nono run --");
        let bad = AgentSettings {
            model: "op us".into(),
            ..AgentSettings::default()
        };
        assert_eq!(normalise(bad).unwrap_err().to_string(), "Not a model");
    }
}
