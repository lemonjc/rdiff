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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitOrientation {
    #[default]
    SideBySide,
    Stacked,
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
    /// Soft-wrap long lines in the input panes and output editor.
    pub word_wrap: bool,
    pub show_line_numbers: bool,
    /// Input pane arrangement: side by side (columns) or stacked (rows).
    pub split_orientation: SplitOrientation,
    /// Per-input-pane hidden flags (A/B/C); hidden panes stay in the merge.
    pub pane_hidden: Vec<bool>,
    /// Fraction of workspace height assigned to the output pane.
    pub layout_output_ratio: f32,
    /// Relative widths/heights of the input panes (normalized when set).
    pub layout_pane_ratios: Vec<f32>,
    /// Last window viewport size; 0 uses the default size.
    pub window_width: f32,
    pub window_height: f32,
    /// Copy an existing output file to `<output>.orig` before overwriting.
    pub create_backup_files: bool,
    /// Copy new input/output selections to the clipboard automatically.
    pub auto_copy_selection: bool,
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
            word_wrap: false,
            show_line_numbers: true,
            split_orientation: SplitOrientation::SideBySide,
            pane_hidden: Vec::new(),
            layout_output_ratio: 0.28,
            layout_pane_ratios: Vec::new(),
            window_width: 0.0,
            window_height: 0.0,
            create_backup_files: true,
            auto_copy_selection: false,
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

    /// Clamp numeric ranges and sanitize layout values.
    pub fn normalize(&mut self) {
        self.auto_advance_delay_ms = self.auto_advance_delay_ms.min(2000);
        self.white_space_2file_default = self.white_space_2file_default.min(3);
        self.white_space_3file_default = self.white_space_3file_default.min(3);
        if !self.layout_output_ratio.is_finite() || self.layout_output_ratio <= 0.0 {
            self.layout_output_ratio = 0.28;
        }
        self.layout_output_ratio = self.layout_output_ratio.clamp(0.12, 0.6);
        self.pane_hidden.truncate(3);
        self.layout_pane_ratios.truncate(3);
        for ratio in &mut self.layout_pane_ratios {
            if !ratio.is_finite() || *ratio <= 0.0 {
                *ratio = 1.0;
            }
        }
        let sum: f32 = self.layout_pane_ratios.iter().sum();
        if sum > 0.0 && !self.layout_pane_ratios.is_empty() {
            for ratio in &mut self.layout_pane_ratios {
                *ratio /= sum;
            }
        }
        if !self.window_width.is_finite() || self.window_width <= 0.0 {
            self.window_width = 0.0;
        } else {
            self.window_width = self.window_width.clamp(1000.0, 8000.0);
        }
        if !self.window_height.is_finite() || self.window_height <= 0.0 {
            self.window_height = 0.0;
        } else {
            self.window_height = self.window_height.clamp(640.0, 8000.0);
        }
    }

    pub fn output_ratio(&self) -> f32 {
        if self.layout_output_ratio.is_finite() && self.layout_output_ratio > 0.0 {
            self.layout_output_ratio.clamp(0.12, 0.6)
        } else {
            0.28
        }
    }

    pub fn pane_ratio(&self, side: usize) -> f32 {
        self.layout_pane_ratios
            .get(side)
            .copied()
            .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
            .unwrap_or(1.0)
    }

    pub fn pane_is_hidden(&self, side: usize) -> bool {
        self.pane_hidden.get(side).copied().unwrap_or(false)
    }

    pub fn toggle_pane_hidden(&mut self, side: usize) {
        if side >= 3 {
            return;
        }
        if self.pane_hidden.len() < 3 {
            self.pane_hidden.resize(3, false);
        }
        self.pane_hidden[side] = !self.pane_hidden[side];
    }

    /// Restore default split ratios, pane visibility, orientation and window
    /// size (display toggles such as word wrap/line numbers stay untouched).
    pub fn reset_layout_defaults(&mut self) {
        self.pane_hidden.clear();
        self.layout_output_ratio = 0.28;
        self.layout_pane_ratios.clear();
        self.split_orientation = SplitOrientation::SideBySide;
        self.window_width = 0.0;
        self.window_height = 0.0;
    }

    /// Window size to open with (width, height), falling back to 1320×880.
    pub fn window_size(&self) -> (f32, f32) {
        let width = if self.window_width.is_finite() && self.window_width > 0.0 {
            self.window_width.clamp(1000.0, 8000.0)
        } else {
            1320.0
        };
        let height = if self.window_height.is_finite() && self.window_height > 0.0 {
            self.window_height.clamp(640.0, 8000.0)
        } else {
            880.0
        };
        (width, height)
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
    fn layout_settings_defaults_normalize_and_round_trip() {
        let parsed: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert!(!parsed.word_wrap);
        assert!(parsed.show_line_numbers);
        assert!(parsed.create_backup_files);
        assert!(!parsed.auto_copy_selection);
        assert_eq!(parsed.split_orientation, SplitOrientation::SideBySide);
        assert!(!parsed.pane_is_hidden(1));
        assert!((parsed.output_ratio() - 0.28).abs() < f32::EPSILON);
        assert_eq!(parsed.pane_ratio(0), 1.0);
        assert_eq!(parsed.window_size(), (1320.0, 880.0));

        let mut settings = Settings {
            word_wrap: true,
            show_line_numbers: false,
            split_orientation: SplitOrientation::Stacked,
            pane_hidden: vec![true, false, true, true],
            layout_output_ratio: 9.0,
            layout_pane_ratios: vec![2.0, 2.0, -1.0],
            window_width: 200.0,
            window_height: 99999.0,
            ..Settings::default()
        };
        settings.normalize();
        assert_eq!(settings.layout_output_ratio, 0.6);
        assert_eq!(settings.pane_hidden, vec![true, false, true]);
        assert_eq!(settings.layout_pane_ratios.len(), 3);
        let sum: f32 = settings.layout_pane_ratios.iter().sum();
        assert!((sum - 1.0).abs() < 1e-5);
        assert!((settings.window_width - 1000.0).abs() < f32::EPSILON);
        assert!((settings.window_height - 8000.0).abs() < f32::EPSILON);

        settings.toggle_pane_hidden(1);
        assert!(settings.pane_is_hidden(1));
        settings.reset_layout_defaults();
        assert!(settings.pane_hidden.is_empty());
        assert_eq!(settings.split_orientation, SplitOrientation::SideBySide);
        assert_eq!(settings.output_ratio(), 0.28);
        assert_eq!(settings.window_size(), (1320.0, 880.0));
        assert!(settings.word_wrap, "display toggles untouched");
        assert!(!settings.show_line_numbers);

        let json = serde_json::to_string(&settings).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(back.word_wrap);
        assert!(!back.show_line_numbers);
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
