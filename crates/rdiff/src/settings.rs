//! Persistent UI settings (`%APPDATA%/rdiff/settings.json` on Windows).

use std::collections::BTreeMap;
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FineDiffMode {
    #[default]
    Characters,
    Words,
    Off,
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
    /// Show only difference blocks (plus context) instead of all rows.
    pub show_only_differences: bool,
    /// Context rows shown before/after each block in differences-only mode.
    pub context_lines: u8,
    /// Treat minor (whitespace / ignored-aspect) rows as unchanged.
    pub ignore_minor_differences: bool,
    /// Draw minor differences with a muted blue layer (Beyond Compare style).
    pub minor_differences_blue: bool,
    /// Granularity of intra-line emphasis.
    pub fine_diff_mode: FineDiffMode,
    /// Smart similarity pairing inside two-way change blocks.
    pub smart_line_pairing: bool,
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
    /// Syntax highlighting for input panes and merge output.
    pub syntax_highlight: bool,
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
    /// Monospace family used by input panes and the output editor ("" = theme).
    pub font_family: String,
    /// Font size in px for input panes and the output editor (8–18).
    pub font_size: f32,
    /// Visual width of a tab stop (1–16).
    pub tab_size: u8,
    /// Insert spaces instead of a literal tab when pressing Tab.
    pub replace_tabs: bool,
    /// Carry the current line's indentation onto a new line.
    pub auto_indentation: bool,
    /// UI language: "zh-CN" or "en".
    pub language: String,
    /// Action id -> keystroke override (restart required).
    pub shortcuts: BTreeMap<String, String>,
    /// Palette overrides: color key -> #RRGGBB / #RRGGBBAA.
    pub custom_colors: BTreeMap<String, String>,
    /// Semicolon-separated unknown CLI options that are ignored.
    pub ignorable_cmdline_options: String,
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
            show_only_differences: false,
            context_lines: crate::view_filter::DEFAULT_CONTEXT_LINES as u8,
            ignore_minor_differences: false,
            minor_differences_blue: false,
            fine_diff_mode: FineDiffMode::Characters,
            smart_line_pairing: false,
            auto_advance: false,
            auto_advance_delay_ms: 500,
            ignore_numbers: false,
            ignore_case: false,
            ignore_comments: false,
            white_space_2file_default: 0,
            white_space_3file_default: 0,
            word_wrap: false,
            show_line_numbers: true,
            syntax_highlight: true,
            split_orientation: SplitOrientation::SideBySide,
            pane_hidden: Vec::new(),
            layout_output_ratio: 0.28,
            layout_pane_ratios: Vec::new(),
            window_width: 0.0,
            window_height: 0.0,
            create_backup_files: true,
            auto_copy_selection: false,
            font_family: String::new(),
            font_size: 13.0,
            tab_size: 4,
            replace_tabs: true,
            auto_indentation: true,
            language: "zh-CN".to_owned(),
            shortcuts: BTreeMap::new(),
            custom_colors: BTreeMap::new(),
            ignorable_cmdline_options: "-u;-query;-html;-abort".to_owned(),
            regex_auto_merge: String::new(),
            regex_on_merge_start: false,
            recent_inputs: Vec::new(),
            recent_outputs: Vec::new(),
            path_override: None,
        }
    }
}

/// Normalize a language setting to one of the supported UI locales.
pub fn canonical_language(language: &str) -> String {
    let lower = language.trim().to_ascii_lowercase();
    if lower == "en" || lower.starts_with("en-") || lower.starts_with("en_") || lower == "english" {
        "en".to_owned()
    } else {
        "zh-CN".to_owned()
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

    /// Load a specific JSON settings file (CLI `--config`). Missing or
    /// malformed files are reported instead of silently falling back.
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|err| format!("无法读取配置文件 {}: {err}", path.display()))?;
        let mut settings: Settings = serde_json::from_str(&text)
            .map_err(|err| format!("配置文件 {} 不是有效 JSON: {err}", path.display()))?;
        settings.normalize();
        settings.path_override = Some(path.to_path_buf());
        Ok(settings)
    }

    /// Clamp numeric ranges and sanitize layout values.
    pub fn normalize(&mut self) {
        self.auto_advance_delay_ms = self.auto_advance_delay_ms.min(2000);
        self.white_space_2file_default = self.white_space_2file_default.min(3);
        self.white_space_3file_default = self.white_space_3file_default.min(3);
        self.context_lines = self
            .context_lines
            .min(crate::view_filter::MAX_CONTEXT_LINES as u8);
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
        if !self.font_size.is_finite() || self.font_size <= 0.0 {
            self.font_size = 13.0;
        }
        self.font_size = self.font_size.clamp(8.0, 18.0);
        if self.tab_size == 0 {
            self.tab_size = 4;
        }
        self.tab_size = self.tab_size.clamp(1, 16);
        self.font_family = self.font_family.trim().to_owned();
        self.language = canonical_language(&self.language);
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

    pub fn font_size(&self) -> f32 {
        if self.font_size.is_finite() {
            self.font_size.clamp(8.0, 18.0)
        } else {
            13.0
        }
    }

    pub fn font_family(&self) -> Option<&str> {
        let family = self.font_family.trim();
        (!family.is_empty()).then_some(family)
    }

    /// Unknown CLI options to ignore (semicolon-separated, trimmed).
    pub fn ignorable_options(&self) -> Vec<String> {
        self.ignorable_cmdline_options
            .split(';')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// Reset user preferences while keeping the config file target and recent
    /// file lists (cleared separately from the settings panel).
    pub fn reset_defaults(&mut self) {
        let path = self.path_override.take();
        let recent_inputs = std::mem::take(&mut self.recent_inputs);
        let recent_outputs = std::mem::take(&mut self.recent_outputs);
        *self = Settings::default();
        self.path_override = path;
        self.recent_inputs = recent_inputs;
        self.recent_outputs = recent_outputs;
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
            smart_line_pairing: self.smart_line_pairing,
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
        assert_eq!(parsed.font_family, "");
        assert_eq!(parsed.font_size(), 13.0);
        assert_eq!(parsed.tab_size, 4);
        assert!(parsed.replace_tabs);
        assert!(parsed.auto_indentation);
        assert_eq!(parsed.language, "zh-CN");
        assert!(parsed.shortcuts.is_empty());
        assert!(parsed.custom_colors.is_empty());
        assert_eq!(parsed.ignorable_cmdline_options, "-u;-query;-html;-abort");
    }

    #[test]
    fn s7_fields_round_trip_normalize_and_reset() {
        let mut settings = Settings {
            font_family: "  Cascadia Mono  ".to_owned(),
            font_size: 99.0,
            tab_size: 0,
            replace_tabs: false,
            auto_indentation: false,
            language: "English".to_owned(),
            ignorable_cmdline_options: "-x; -y;;".to_owned(),
            ..Settings::default()
        };
        settings
            .shortcuts
            .insert("save".to_owned(), "ctrl-alt-s".to_owned());
        settings
            .custom_colors
            .insert("side_a".to_owned(), "#112233".to_owned());
        settings.normalize();
        assert_eq!(settings.font_family(), Some("Cascadia Mono"));
        assert_eq!(settings.font_size(), 18.0);
        assert_eq!(settings.tab_size, 4);
        assert_eq!(settings.language, "en");
        assert_eq!(settings.ignorable_options(), vec!["-x", "-y"]);
        let json = serde_json::to_string(&settings).unwrap();
        let parsed: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(
            parsed.shortcuts.get("save").map(String::as_str),
            Some("ctrl-alt-s")
        );
        assert_eq!(
            parsed.custom_colors.get("side_a").map(String::as_str),
            Some("#112233")
        );
        assert!(!parsed.replace_tabs);
        assert!(!parsed.auto_indentation);

        let dir = std::env::temp_dir().join(format!("rdiff-settings-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        settings.path_override = Some(path.clone());
        settings.save();
        let reloaded = Settings::load_from_path(&path).unwrap();
        assert_eq!(reloaded.font_family(), Some("Cascadia Mono"));
        assert_eq!(reloaded.font_size(), 18.0);
        assert_eq!(reloaded.tab_size, 4);
        assert_eq!(reloaded.language, "en");
        assert_eq!(
            reloaded.shortcuts.get("save").map(String::as_str),
            Some("ctrl-alt-s")
        );
        assert_eq!(
            reloaded.custom_colors.get("side_a").map(String::as_str),
            Some("#112233")
        );
        assert!(!reloaded.replace_tabs);
        assert!(!reloaded.auto_indentation);
        let _ = std::fs::remove_dir_all(&dir);

        settings.recent_inputs.push("in.txt".to_owned());
        settings.recent_outputs.push("out.txt".to_owned());
        settings.path_override = Some(PathBuf::from("custom.json"));
        settings.reset_defaults();
        assert_eq!(settings.path_override, Some(PathBuf::from("custom.json")));
        assert_eq!(settings.recent_inputs, vec!["in.txt"]);
        assert_eq!(settings.recent_outputs, vec!["out.txt"]);
        assert_eq!(settings.font_size(), 13.0);
        assert_eq!(settings.language, "zh-CN");
        assert!(settings.shortcuts.is_empty());
        assert!(settings.custom_colors.is_empty());
        assert!(settings.replace_tabs);
        assert!(settings.auto_indentation);
    }

    #[test]
    fn load_from_path_reports_errors_and_sets_path() {
        let dir = std::env::temp_dir().join(format!("rdiff-settings-s7-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, r#"{"theme":"light","font_size":16}"#).unwrap();
        let settings = Settings::load_from_path(&path).unwrap();
        assert_eq!(settings.theme, ThemePref::Light);
        assert_eq!(settings.font_size, 16.0);
        assert_eq!(settings.path_override, Some(path.clone()));
        assert!(Settings::load_from_path(&dir.join("missing.json")).is_err());
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Settings::load_from_path(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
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
    fn view_filter_settings_defaults_normalize_and_round_trip() {
        let parsed: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert!(!parsed.show_only_differences);
        assert_eq!(parsed.context_lines, 3);
        assert!(!parsed.ignore_minor_differences);

        let mut settings = Settings {
            show_only_differences: true,
            context_lines: 99,
            ignore_minor_differences: true,
            ..Settings::default()
        };
        settings.normalize();
        assert_eq!(settings.context_lines, 50);
        let back: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert!(back.show_only_differences);
        assert_eq!(back.context_lines, 50);
        assert!(back.ignore_minor_differences);
        settings.reset_defaults();
        assert!(!settings.show_only_differences);
        assert_eq!(settings.context_lines, 3);
        assert!(!settings.ignore_minor_differences);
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
