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
    /// Show spaces/tabs as visible characters (`·`/`→`). Migrates the old
    /// `show_whitespace` key through serde alias.
    #[serde(alias = "show_whitespace")]
    pub show_whitespace_chars: bool,
    /// Highlight whitespace-only differences in the summary column/rows.
    pub highlight_whitespace_delta: bool,
    pub auto_advance: bool,
    /// Delay before auto-advance jumps to the next unsolved conflict (ms).
    pub auto_advance_delay_ms: u64,
    /// Ignore digits during line matching.
    pub ignore_numbers: bool,
    /// Ignore case during line matching.
    pub ignore_case: bool,
    /// Ignore C/C++ comments during line matching.
    pub ignore_comments: bool,
    /// Auto-solve whitespace-only conflicts at merge start (0=off, 1=A, 2=B, 3=C).
    pub white_space_2file_default: u8,
    pub white_space_3file_default: u8,
    /// Whole-line regular expression used by regex auto-merge.
    pub regex_auto_merge: String,
    /// Run regex auto-merge automatically when a merge starts.
    pub regex_on_merge_start: bool,
    /// Recently used input files (most recent first).
    pub recent_inputs: Vec<String>,
    /// Recently used merge output paths (most recent first).
    pub recent_outputs: Vec<String>,
    /// Test/config override for the settings file (never serialized).
    #[serde(skip)]
    pub path_override: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemePref::System,
            show_whitespace_chars: false,
            highlight_whitespace_delta: false,
            auto_advance: false,
            auto_advance_delay_ms: 500,
            ignore_numbers: false,
            ignore_case: false,
            ignore_comments: false,
            white_space_2file_default: 0,
            white_space_3file_default: 0,
            regex_auto_merge: String::new(),
            regex_on_merge_start: false,
            recent_inputs: Vec::new(),
            recent_outputs: Vec::new(),
            path_override: None,
        }
    }
}

impl Settings {
    /// Default settings file location (`RDIFF_CONFIG_PATH` overrides for tests).
    pub fn default_path() -> Option<PathBuf> {
        if let Ok(path) = std::env::var("RDIFF_CONFIG_PATH")
            && !path.is_empty()
        {
            return Some(PathBuf::from(path));
        }
        dirs::config_dir().map(|dir| dir.join("rdiff").join("settings.json"))
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.path_override.clone().or_else(Self::default_path)
    }

    pub fn load() -> Self {
        let Some(path) = Self::default_path() else {
            return Self::default();
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let mut settings: Settings = serde_json::from_str(&text).unwrap_or_default();
                settings.normalize();
                settings
            }
            Err(_) => Self::default(),
        }
    }

    /// Clamp numeric ranges.
    pub fn normalize(&mut self) {
        self.auto_advance_delay_ms = self.auto_advance_delay_ms.min(2000);
        self.white_space_2file_default = self.white_space_2file_default.min(3);
        self.white_space_3file_default = self.white_space_3file_default.min(3);
    }

    pub fn auto_advance_delay(&self) -> u64 {
        self.auto_advance_delay_ms.min(2000)
    }

    /// Comparison options derived from the settings.
    pub fn diff_options(&self) -> rdiff_core::DiffOptions {
        rdiff_core::DiffOptions {
            ignore_whitespace: true,
            ignore_case: self.ignore_case,
            ignore_numbers: self.ignore_numbers,
            ignore_comments: self.ignore_comments,
        }
    }

    /// Auto-solve side for whitespace-only conflicts at merge start.
    pub fn whitespace_default(&self, three_way: bool) -> Option<rdiff_core::Side> {
        let value = if three_way {
            self.white_space_3file_default
        } else {
            self.white_space_2file_default
        };
        match value {
            1 => Some(rdiff_core::Side::A),
            2 => Some(rdiff_core::Side::B),
            3 if three_way => Some(rdiff_core::Side::C),
            _ => None,
        }
    }

    pub fn save(&self) {
        let Some(path) = self.path() else {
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
    fn old_settings_json_migrates_show_whitespace_and_defaults() {
        let parsed: Settings =
            serde_json::from_str(r#"{"theme":"dark","show_whitespace":true}"#).unwrap();
        assert_eq!(parsed.theme, ThemePref::Dark);
        assert!(parsed.show_whitespace_chars);
        assert!(parsed.recent_inputs.is_empty());
        assert_eq!(parsed.auto_advance_delay_ms, 500);
        assert_eq!(parsed.white_space_3file_default, 0);
    }

    #[test]
    fn numeric_settings_clamp_and_map() {
        let mut settings = Settings {
            auto_advance_delay_ms: 9000,
            white_space_2file_default: 9,
            white_space_3file_default: 3,
            ..Settings::default()
        };
        settings.normalize();
        assert_eq!(settings.auto_advance_delay_ms, 2000);
        assert_eq!(settings.white_space_2file_default, 3);
        assert_eq!(settings.whitespace_default(true), Some(rdiff_core::Side::C));
        assert_eq!(
            settings.whitespace_default(false),
            None,
            "3 not valid for 2 files"
        );
        settings.white_space_2file_default = 2;
        assert_eq!(
            settings.whitespace_default(false),
            Some(rdiff_core::Side::B)
        );
    }

    #[test]
    fn diff_options_follow_settings() {
        let settings = Settings {
            ignore_case: true,
            ignore_numbers: true,
            ignore_comments: true,
            ..Settings::default()
        };
        let opts = settings.diff_options();
        assert!(opts.ignore_whitespace);
        assert!(opts.ignore_case);
        assert!(opts.ignore_numbers);
        assert!(opts.ignore_comments);
    }
}
