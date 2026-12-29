//! Persistent UI settings (`%APPDATA%/rdiff/settings.json` on Windows).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const RECENT_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemePref,
    pub show_whitespace: bool,
    pub auto_advance: bool,
    /// Whole-line regular expression used by regex auto-merge.
    pub regex_auto_merge: String,
    /// Run regex auto-merge automatically when a merge starts.
    pub regex_on_merge_start: bool,
    /// Recently used input files (most recent first).
    pub recent_inputs: Vec<String>,
    /// Recently used merge output paths (most recent first).
    pub recent_outputs: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemePref::System,
            show_whitespace: false,
            auto_advance: false,
            regex_auto_merge: String::new(),
            regex_on_merge_start: false,
            recent_inputs: Vec::new(),
            recent_outputs: Vec::new(),
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("rdiff").join("settings.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    fn touch_recent(list: &mut Vec<String>, value: &str) {
        if let Some(pos) = list.iter().position(|item| item == value) {
            list.remove(pos);
        }
        list.insert(0, value.to_owned());
        list.truncate(RECENT_LIMIT);
    }

    /// Remember opened/loaded input files (most recent first, deduplicated).
    pub fn remember_inputs(&mut self, paths: &[PathBuf]) {
        for path in paths {
            Self::touch_recent(&mut self.recent_inputs, &path.to_string_lossy());
        }
    }

    /// Remember a merge output path (most recent first, deduplicated).
    pub fn remember_output(&mut self, path: &Path) {
        Self::touch_recent(&mut self.recent_outputs, &path.to_string_lossy());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_inputs_dedupe_and_move_to_front() {
        let mut settings = Settings::default();
        settings.remember_inputs(&[
            PathBuf::from("a.txt"),
            PathBuf::from("b.txt"),
            PathBuf::from("c.txt"),
        ]);
        assert_eq!(settings.recent_inputs, vec!["c.txt", "b.txt", "a.txt"]);
        settings.remember_inputs(&[PathBuf::from("a.txt")]);
        assert_eq!(settings.recent_inputs, vec!["a.txt", "c.txt", "b.txt"]);
    }

    #[test]
    fn recent_outputs_are_remembered_and_limited() {
        let mut settings = Settings::default();
        settings.remember_output(Path::new("out/merged.txt"));
        settings.remember_output(Path::new("out/other.txt"));
        assert_eq!(
            settings.recent_outputs,
            vec!["out/other.txt", "out/merged.txt"]
        );
    }

    #[test]
    fn old_settings_json_without_recent_fields_still_loads() {
        let parsed: Settings =
            serde_json::from_str(r#"{"theme":"dark","show_whitespace":true}"#).unwrap();
        assert_eq!(parsed.theme, ThemePref::Dark);
        assert!(parsed.show_whitespace);
        assert!(parsed.recent_inputs.is_empty());
    }
}
