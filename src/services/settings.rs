//! Persistent preferences, stored at `$XDG_CONFIG_HOME/openplant/settings.json`.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sidebar_w: f32,
    pub navigator_w: f32,
    pub drawer_h: f32,
    pub ai_provider: String,
    pub ai_endpoint: String,
    pub ai_local_endpoint: String,
    pub ai_key: String,
    pub ai_model: String,
    pub ai_local_model: String,
    /// Path to `plantuml.jar`; empty = `PLANTUML_JAR` or the config folder.
    pub plantuml_jar: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sidebar_w: 264.0,
            navigator_w: 300.0,
            drawer_h: 300.0,
            ai_provider: "local".into(),
            ai_endpoint: "https://api.openai.com/v1".into(),
            ai_local_endpoint: "http://localhost:11434/v1".into(),
            ai_key: String::new(),
            ai_model: "gpt-4o-mini".into(),
            ai_local_model: String::new(),
            plantuml_jar: String::new(),
        }
    }
}

/// `~/.config/openplant` (Windows: `%USERPROFILE%\.config\openplant`).
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".config"))
        })?;
    Some(base.join("openplant"))
}

fn path() -> Option<PathBuf> {
    // Tests never read or write the user's real preferences.
    if cfg!(test) {
        return None;
    }
    Some(config_dir()?.join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }
}
