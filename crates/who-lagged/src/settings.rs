//! settings.toml. A missing or broken file means defaults, never an error.
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "en" or "pt-BR"; None follows the Windows display language.
    pub lang: Option<String>,
    pub open_report_on_exit: bool,
    pub start_with_windows: bool,
    /// Exe names never recorded (case-insensitive).
    pub never_track: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { lang: None, open_report_on_exit: true, start_with_windows: true, never_track: Vec::new() }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Settings {
        std::fs::read_to_string(path).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string(self).map_err(std::io::Error::other)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, text)
    }
}
