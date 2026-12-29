//! Editable session model: ordered input slots (0..=3), output path and mode.
//!
//! Unlike the CLI/prepared path, the GUI owns an editable session where slots
//! can be opened, replaced, pasted, dropped or reloaded over time.

use std::path::{Path, PathBuf};

use rdiff_core::{
    AlignAnchor, AlignRow, DiffOptions, LineEnding, MergeDoc, OutputSettings, SourceText,
    TextEncoding, align_rows, default_output_settings,
};

/// Where an input slot's bytes came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputOrigin {
    File(PathBuf),
    Memory { name: String },
}

/// One input pane slot.
#[derive(Clone, Debug)]
pub struct InputSlot {
    pub source: SourceText,
    pub origin: InputOrigin,
    /// True when the encoding was chosen manually instead of auto-detected.
    pub encoding_manual: bool,
}

impl InputSlot {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let source =
            SourceText::load(path).map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
        Ok(Self {
            source,
            origin: InputOrigin::File(path.to_path_buf()),
            encoding_manual: false,
        })
    }

    pub fn from_memory(text: &str, name: impl Into<String>) -> Self {
        let source = SourceText::from_bytes(None, text.as_bytes().to_vec());
        Self {
            source,
            origin: InputOrigin::Memory { name: name.into() },
            encoding_manual: false,
        }
    }

    pub fn display_name(&self) -> String {
        match &self.origin {
            InputOrigin::File(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            InputOrigin::Memory { name } => name.clone(),
        }
    }

    pub fn file_path(&self) -> Option<&Path> {
        match &self.origin {
            InputOrigin::File(path) => Some(path),
            InputOrigin::Memory { .. } => None,
        }
    }

    pub fn is_memory(&self) -> bool {
        matches!(self.origin, InputOrigin::Memory { .. })
    }

    /// Reload from disk. Returns `Ok(true)` when reloaded, `Ok(false)` when
    /// the slot is an in-memory buffer (left untouched). A manual encoding
    /// override is preserved by re-decoding the fresh bytes with it.
    pub fn reload(&mut self) -> Result<bool, String> {
        match &self.origin {
            InputOrigin::File(path) => {
                let path = path.clone();
                let bytes = std::fs::read(&path)
                    .map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
                let mut source = SourceText::from_bytes(Some(path), bytes);
                if self.encoding_manual {
                    source.reload_with_encoding(self.source.encoding);
                }
                self.source = source;
                Ok(true)
            }
            InputOrigin::Memory { .. } => Ok(false),
        }
    }

    /// Apply an encoding override to this slot. `None` restores auto-detection
    /// from the retained raw bytes; `Some` re-decodes with that encoding and
    /// marks the slot as manual.
    pub fn set_encoding_override(&mut self, encoding: Option<TextEncoding>) {
        match encoding {
            Some(encoding) => {
                self.source.reload_with_encoding(encoding);
                self.encoding_manual = true;
            }
            None => {
                self.source =
                    SourceText::from_bytes(self.source.path.clone(), self.source.raw.clone());
                self.encoding_manual = false;
            }
        }
    }
}

/// Chosen output encoding override (default: auto = follow A).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputEncodingChoice {
    Auto,
    Input(usize),
    Encoding(TextEncoding),
}

/// Chosen output line-ending override (default: auto).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEndingChoice {
    Auto,
    Lf,
    CrLf,
    Cr,
}

impl LineEndingChoice {
    pub fn label(self) -> &'static str {
        match self {
            LineEndingChoice::Auto => "自动",
            LineEndingChoice::Lf => "LF",
            LineEndingChoice::CrLf => "CRLF",
            LineEndingChoice::Cr => "CR",
        }
    }

    pub fn resolve(self, default: LineEnding) -> LineEnding {
        match self {
            LineEndingChoice::Auto => default,
            LineEndingChoice::Lf => LineEnding::Lf,
            LineEndingChoice::CrLf => LineEnding::CrLf,
            LineEndingChoice::Cr => LineEnding::Cr,
        }
    }
}

/// Editable document/session shared by the GUI.
#[derive(Clone, Debug)]
pub struct Session {
    /// Ordered inputs A, B, C (0..=3 entries).
    pub inputs: Vec<InputSlot>,
    pub output: Option<PathBuf>,
    pub merge: bool,
    pub options: DiffOptions,
    pub aliases: [Option<String>; 3],
    pub rows: Vec<AlignRow>,
    pub doc: Option<MergeDoc>,
    pub output_settings: OutputSettings,
    pub output_encoding_choice: OutputEncodingChoice,
    pub output_line_ending_choice: LineEndingChoice,
    pub is_binary: bool,
    pub binary_copy_source: Option<usize>,
    /// Per-input language override: `None` = auto detect, `Some("plain")` =
    /// force plain text, otherwise a canonical syntax name. Session-only.
    pub language_overrides: [Option<String>; 3],
    /// Output language override; same encoding as `language_overrides`.
    pub output_language_override: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Self::empty()
    }
}

impl Session {
    pub fn empty_output_settings() -> OutputSettings {
        OutputSettings {
            encoding: TextEncoding::Utf8,
            bom: false,
            line_ending: LineEnding::Lf,
            final_newline: true,
            line_ending_conflict: false,
        }
    }

    pub fn empty() -> Self {
        Self {
            inputs: Vec::new(),
            output: None,
            merge: false,
            options: DiffOptions::default(),
            aliases: [None, None, None],
            rows: Vec::new(),
            doc: None,
            output_settings: Self::empty_output_settings(),
            output_encoding_choice: OutputEncodingChoice::Auto,
            output_line_ending_choice: LineEndingChoice::Auto,
            is_binary: false,
            binary_copy_source: None,
            language_overrides: [None, None, None],
            output_language_override: None,
        }
    }

    fn normalize_language_override(choice: Option<String>) -> Option<String> {
        let choice = choice?;
        if choice.eq_ignore_ascii_case(crate::syntax::PLAIN_LANGUAGE) {
            return Some(crate::syntax::PLAIN_LANGUAGE.to_owned());
        }
        crate::syntax::canonical_language_name(&choice)
    }

    pub fn set_input_language_override(&mut self, side: usize, choice: Option<String>) {
        if side < self.language_overrides.len() {
            self.language_overrides[side] = Self::normalize_language_override(choice);
        }
    }

    pub fn set_output_language_override(&mut self, choice: Option<String>) {
        self.output_language_override = Self::normalize_language_override(choice);
    }

    /// Language detected automatically for an input (ignores manual override).
    pub fn input_detected_language(&self, side: usize) -> Option<String> {
        let slot = self.inputs.get(side)?;
        if slot.source.is_binary {
            return None;
        }
        let first_line = slot.source.lines.first().map(String::as_str);
        crate::syntax::detect_language(slot.file_path(), first_line)
    }

    /// Effective language for an input pane (manual override aware).
    pub fn input_language(&self, side: usize) -> Option<String> {
        let slot = self.inputs.get(side)?;
        if slot.source.is_binary {
            return None;
        }
        let first_line = slot.source.lines.first().map(String::as_str);
        crate::syntax::resolve_language(
            self.language_overrides
                .get(side)
                .and_then(|choice| choice.as_deref()),
            slot.file_path(),
            first_line,
        )
    }

    /// Language the output pane would use on automatic detection: output
    /// filename first, then the first non-plain input language.
    pub fn output_detected_language(&self) -> Option<String> {
        if let Some(language) = crate::syntax::detect_language(self.output.as_deref(), None) {
            return Some(language);
        }
        (0..self.inputs.len().min(3)).find_map(|side| self.input_language(side))
    }

    /// Effective language for the merge output pane (override aware).
    pub fn output_language(&self) -> Option<String> {
        if let Some(choice) = self.output_language_override.as_deref() {
            if choice.eq_ignore_ascii_case(crate::syntax::PLAIN_LANGUAGE) {
                return None;
            }
            return crate::syntax::canonical_language_name(choice);
        }
        self.output_detected_language()
    }

    /// Recompute alignment (and merge document in merge mode) from the
    /// current inputs.
    pub fn compute(&mut self, anchors: &[AlignAnchor]) -> Result<(), String> {
        self.is_binary = self.inputs.iter().any(|slot| slot.source.is_binary);
        self.binary_copy_source = if self.is_binary {
            binary_copy_source(&self.inputs)
        } else {
            None
        };
        self.rows.clear();
        self.doc = None;
        if self.inputs.is_empty() {
            self.output_settings = Self::empty_output_settings();
            return Ok(());
        }
        self.refresh_output_settings();
        if self.is_binary || self.inputs.len() < 2 {
            return Ok(());
        }

        let a = self.inputs[0].source.lines.clone();
        let b = self.inputs[1].source.lines.clone();
        let c = self.inputs.get(2).map(|slot| slot.source.lines.clone());
        let rows = align_rows(&a, &b, c.as_deref(), &self.options, anchors)?;
        if self.merge {
            let doc = MergeDoc::new(a, b, c, rows);
            self.rows = doc.rows.clone();
            self.doc = Some(doc);
        } else {
            self.rows = rows;
        }
        Ok(())
    }

    /// Recompute `output_settings` from the inputs, then layer the user's
    /// explicit encoding / line-ending choices on top.
    pub fn refresh_output_settings(&mut self) {
        let Some(first) = self.inputs.first() else {
            self.output_settings = Self::empty_output_settings();
            return;
        };
        let second = self
            .inputs
            .get(1)
            .map(|s| &s.source)
            .unwrap_or(&first.source);
        let third = self.inputs.get(2).map(|s| &s.source);
        let mut settings = default_output_settings(&first.source, second, third);
        match self.output_encoding_choice {
            OutputEncodingChoice::Auto => {}
            OutputEncodingChoice::Input(idx) => {
                if let Some(slot) = self.inputs.get(idx) {
                    settings.encoding = slot.source.encoding;
                    settings.bom = slot.source.bom;
                }
            }
            OutputEncodingChoice::Encoding(encoding) => {
                settings.encoding = encoding;
                settings.bom = false;
            }
        }
        settings.line_ending = self.output_line_ending_choice.resolve(settings.line_ending);
        self.output_settings = settings;
    }

    /// True when saving should ask the user to confirm the line ending:
    /// automatic line ending plus conflicting input styles.
    pub fn line_ending_prompt_needed(&self) -> bool {
        self.output_line_ending_choice == LineEndingChoice::Auto
            && self.output_settings.line_ending_conflict
    }

    /// Human-readable input line-ending styles like `A=LF B=CRLF`.
    pub fn line_ending_conflict_detail(&self) -> String {
        let names = ["A", "B", "C"];
        self.inputs
            .iter()
            .take(3)
            .enumerate()
            .filter(|(_, slot)| slot.source.line_ending != LineEnding::None)
            .map(|(idx, slot)| format!("{}={}", names[idx], slot.source.line_ending.label()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn three_way(&self) -> bool {
        self.inputs.len() == 3
    }

    /// Merge mode with a computed merge document (output pane visible).
    pub fn merge_active(&self) -> bool {
        self.merge && self.doc.is_some()
    }

    pub fn has_file_inputs(&self) -> bool {
        self.inputs.iter().any(|slot| !slot.is_memory())
    }

    /// Reload every file input from disk. Returns (reloaded, skipped_memory,
    /// errors).
    pub fn reload_inputs(&mut self) -> (usize, usize, Vec<String>) {
        let mut reloaded = 0usize;
        let mut skipped = 0usize;
        let mut errors = Vec::new();
        for slot in &mut self.inputs {
            match slot.reload() {
                Ok(true) => reloaded += 1,
                Ok(false) => skipped += 1,
                Err(err) => errors.push(err),
            }
        }
        (reloaded, skipped, errors)
    }

    /// Display labels for panes: explicit aliases win; file slots with the
    /// same file name are disambiguated with the minimal distinguishing
    /// parent-directory suffix (KDiff3 `improveFilenames` behaviour).
    pub fn pane_labels(&self) -> Vec<String> {
        display_labels(&self.inputs, &self.aliases)
    }
}

pub fn display_labels(inputs: &[InputSlot], aliases: &[Option<String>; 3]) -> Vec<String> {
    let count = inputs.len();
    let mut labels: Vec<String> = inputs
        .iter()
        .enumerate()
        .map(|(idx, slot)| {
            aliases
                .get(idx)
                .and_then(|alias| alias.clone())
                .unwrap_or_else(|| slot.display_name())
        })
        .collect();

    // Number of trailing path components to include for un-aliased file slots.
    let mut depths: Vec<usize> = vec![1; count];
    let file_slot = |idx: usize| -> bool {
        aliases.get(idx).and_then(|alias| alias.as_ref()).is_none()
            && inputs[idx].file_path().is_some()
    };
    let component_count = |idx: usize| -> usize {
        inputs[idx]
            .file_path()
            .map(|path| path.components().count())
            .unwrap_or(0)
    };
    let candidate = |idx: usize, depth: usize| -> String {
        let Some(path) = inputs[idx].file_path() else {
            return String::new();
        };
        let components: Vec<String> = path
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let start = components.len().saturating_sub(depth.max(1));
        components[start..].join("/")
    };

    loop {
        let mut changed = false;
        for i in 0..count {
            if !file_slot(i) {
                continue;
            }
            for j in (i + 1)..count {
                if !file_slot(j) {
                    continue;
                }
                if candidate(i, depths[i]) == candidate(j, depths[j]) {
                    if depths[i] < component_count(i) {
                        depths[i] += 1;
                        changed = true;
                    }
                    if depths[j] < component_count(j) {
                        depths[j] += 1;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    for i in 0..count {
        if file_slot(i) {
            labels[i] = candidate(i, depths[i]);
        }
    }

    // Disambiguate duplicate in-memory input names by slot letter.
    for i in 0..count {
        let aliased = aliases.get(i).and_then(|alias| alias.as_ref()).is_some();
        if aliased || inputs[i].file_path().is_some() {
            continue;
        }
        let duplicates = (0..count)
            .filter(|&j| {
                !aliases.get(j).and_then(|alias| alias.as_ref()).is_some()
                    && inputs[j].file_path().is_none()
                    && labels[j].starts_with(&labels[i])
            })
            .count();
        if duplicates > 1 {
            labels[i] = format!("{} ({})", labels[i], ["A", "B", "C"][i.min(2)]);
        }
    }
    labels
}

fn binary_copy_source(inputs: &[InputSlot]) -> Option<usize> {
    let raw = |idx: usize| inputs[idx].source.raw.as_slice();
    if inputs.len() == 2 {
        return (raw(0) == raw(1)).then_some(0);
    }
    if inputs.len() == 3 {
        if raw(1) == raw(2) {
            return Some(2);
        }
        if raw(0) == raw(1) {
            return Some(2);
        }
        if raw(0) == raw(2) {
            return Some(1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file_slot(path: &str, text: &str) -> InputSlot {
        let mut source = SourceText::from_text(text);
        source.path = Some(PathBuf::from(path));
        InputSlot {
            source,
            origin: InputOrigin::File(PathBuf::from(path)),
            encoding_manual: false,
        }
    }

    #[test]
    fn memory_slot_has_name_and_is_not_reloadable() {
        let mut slot = InputSlot::from_memory("a\nb\n", "剪贴板文本");
        assert_eq!(slot.display_name(), "剪贴板文本");
        assert!(slot.is_memory());
        assert!(!slot.reload().unwrap());
        assert_eq!(slot.source.lines, vec!["a", "b"]);
    }

    #[test]
    fn same_name_files_are_disambiguated_by_parent() {
        let inputs = vec![file_slot("a/base.txt", "x"), file_slot("b/base.txt", "x")];
        let labels = display_labels(&inputs, &[None, None, None]);
        assert_eq!(labels, vec!["a/base.txt", "b/base.txt"]);

        // Deeper conflict needs two parent levels.
        let inputs = vec![
            file_slot("x/a/base.txt", "x"),
            file_slot("y/a/base.txt", "x"),
        ];
        let labels = display_labels(&inputs, &[None, None, None]);
        assert_eq!(labels, vec!["x/a/base.txt", "y/a/base.txt"]);
    }

    #[test]
    fn different_names_and_aliases_are_untouched() {
        let inputs = vec![
            file_slot("dir/one.txt", "x"),
            file_slot("other/two.txt", "y"),
        ];
        let labels = display_labels(&inputs, &[None, None, None]);
        assert_eq!(labels, vec!["one.txt", "two.txt"]);

        let inputs = vec![
            file_slot("a/base.txt", "x"),
            file_slot("b/base.txt", "y"),
            file_slot("c/base.txt", "z"),
        ];
        let aliases = [Some("Base".to_owned()), None, None];
        let labels = display_labels(&inputs, &aliases);
        assert_eq!(labels[0], "Base");
        assert_eq!(labels[1], "b/base.txt");
        assert_eq!(labels[2], "c/base.txt");
    }

    #[test]
    fn single_input_has_no_rows_and_no_merge_doc() {
        let mut session = Session {
            inputs: vec![file_slot("a.txt", "a\nb\n")],
            merge: true,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        assert!(session.rows.is_empty());
        assert!(session.doc.is_none());
        assert!(!session.merge_active());
    }

    #[test]
    fn merge_session_builds_doc_for_two_and_three_inputs() {
        let mut two = Session {
            inputs: vec![
                file_slot("a.txt", "same\nold\n"),
                file_slot("b.txt", "same\nnew\n"),
            ],
            merge: true,
            ..Session::empty()
        };
        two.compute(&[]).unwrap();
        assert!(two.merge_active());
        assert_eq!(two.doc.as_ref().unwrap().unsolved_conflicts(), 1);

        let mut three = Session {
            inputs: vec![
                file_slot("a.txt", "x\n"),
                file_slot("b.txt", "y\n"),
                file_slot("c.txt", "x\n"),
            ],
            merge: true,
            ..Session::empty()
        };
        three.compute(&[]).unwrap();
        assert_eq!(three.doc.as_ref().unwrap().unsolved_conflicts(), 0);
        assert_eq!(
            three.doc.as_ref().unwrap().output_lines().unwrap(),
            vec!["y"]
        );
    }

    #[test]
    fn binary_inputs_set_copy_source() {
        let mut a = SourceText::from_bytes(None, b"abc\0def".to_vec());
        a.path = Some(PathBuf::from("a.bin"));
        let mut b = SourceText::from_bytes(None, b"abc\0def".to_vec());
        b.path = Some(PathBuf::from("b.bin"));
        let mut session = Session {
            inputs: vec![
                InputSlot {
                    origin: InputOrigin::File(PathBuf::from("a.bin")),
                    source: a,
                    encoding_manual: false,
                },
                InputSlot {
                    origin: InputOrigin::File(PathBuf::from("b.bin")),
                    source: b,
                    encoding_manual: false,
                },
            ],
            merge: true,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        assert!(session.is_binary);
        assert_eq!(session.binary_copy_source, Some(0));
        assert!(session.doc.is_none());
    }

    #[test]
    fn output_choices_layer_over_defaults() {
        let a = InputSlot::from_memory("a\n", "a");
        let mut b_src = SourceText::from_text("b\r\n");
        b_src.reload_with_encoding(TextEncoding::from_label("GBK").unwrap());
        let b = InputSlot {
            source: b_src,
            origin: InputOrigin::Memory {
                name: "b".to_owned(),
            },
            encoding_manual: true,
        };
        let c = InputSlot::from_memory("a\n", "c");
        let mut session = Session {
            inputs: vec![a, b, c],
            merge: false,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        assert!(session.output_settings.line_ending_conflict);
        assert_eq!(session.output_settings.line_ending, LineEnding::Lf);
        assert_eq!(session.output_settings.encoding, TextEncoding::Utf8);
        assert!(!session.output_settings.bom);

        session.output_encoding_choice = OutputEncodingChoice::Input(1);
        session.refresh_output_settings();
        assert_eq!(session.output_settings.encoding.label(), "GBK");
        assert!(!session.output_settings.bom);

        session.output_encoding_choice = OutputEncodingChoice::Encoding(TextEncoding::Utf16Le);
        session.refresh_output_settings();
        assert_eq!(session.output_settings.encoding, TextEncoding::Utf16Le);
        assert!(!session.output_settings.bom);
        assert!(session.output_settings.line_ending_conflict);

        session.output_line_ending_choice = LineEndingChoice::CrLf;
        session.refresh_output_settings();
        assert_eq!(session.output_settings.line_ending, LineEnding::CrLf);
        assert!(!session.line_ending_prompt_needed());

        session.output_encoding_choice = OutputEncodingChoice::Auto;
        session.output_line_ending_choice = LineEndingChoice::Auto;
        session.refresh_output_settings();
        assert_eq!(session.output_settings.encoding, TextEncoding::Utf8);
        assert_eq!(session.output_settings.line_ending, LineEnding::Lf);
        assert!(session.line_ending_prompt_needed());
        assert_eq!(session.line_ending_conflict_detail(), "A=LF B=CRLF C=LF");
    }

    #[test]
    fn input_slot_encoding_override_toggles_manual_and_restores() {
        let mut slot = InputSlot::from_memory("café\n", "m");
        assert!(!slot.encoding_manual);
        slot.set_encoding_override(Some(TextEncoding::from_label("windows-1252").unwrap()));
        assert!(slot.encoding_manual);
        assert_eq!(slot.source.encoding.label(), "windows-1252");
        assert_ne!(slot.source.lines[0], "café");
        assert_eq!(slot.source.raw, "café\n".as_bytes());
        slot.set_encoding_override(None);
        assert!(!slot.encoding_manual);
        assert_eq!(slot.source.encoding, TextEncoding::Utf8);
        assert_eq!(slot.source.lines[0], "café");
    }

    #[test]
    fn language_overrides_select_input_and_output_grammars() {
        let mut session = Session {
            inputs: vec![
                file_slot("a.txt", "fn main() {}\n"),
                file_slot("b.py", "def f():\n    return 1\n"),
            ],
            output: Some(PathBuf::from("merged.txt")),
            merge: true,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        assert_eq!(session.input_detected_language(0), None);
        assert_eq!(session.input_language(0), None);
        assert_eq!(session.input_language(1).as_deref(), Some("Python"));
        // Output auto falls back to the first non-plain input language.
        assert_eq!(session.output_language().as_deref(), Some("Python"));

        session.set_input_language_override(0, Some("Rust".to_owned()));
        assert_eq!(session.input_language(0).as_deref(), Some("Rust"));
        assert_eq!(session.input_detected_language(0), None);
        assert_eq!(session.output_language().as_deref(), Some("Rust"));

        session.output = Some(PathBuf::from("out.rs"));
        assert_eq!(session.output_language().as_deref(), Some("Rust"));
        session.set_output_language_override(Some("plain".to_owned()));
        assert_eq!(session.output_language(), None);
        session.set_output_language_override(Some("Python".to_owned()));
        assert_eq!(session.output_language().as_deref(), Some("Python"));
        session.set_output_language_override(None);
        assert_eq!(session.output_language().as_deref(), Some("Rust"));

        session.set_input_language_override(0, Some("plain".to_owned()));
        assert_eq!(session.input_language(0), None);
        session.set_input_language_override(0, None);
        assert_eq!(session.input_language(0), None);
        assert_eq!(session.input_language(1).as_deref(), Some("Python"));
    }

    #[test]
    fn reload_preserves_manual_encoding_override() {
        let dir = std::env::temp_dir().join(format!(
            "rdiff-session-reload-enc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        std::fs::write(&path, "café\n").unwrap();
        let mut slot = InputSlot::from_file(&path).unwrap();
        assert_eq!(slot.source.encoding, TextEncoding::Utf8);
        slot.set_encoding_override(Some(TextEncoding::from_label("windows-1252").unwrap()));
        assert_eq!(slot.source.lines[0], "cafÃ©");
        std::fs::write(&path, "naïve\n").unwrap();
        assert!(slot.reload().unwrap());
        assert!(slot.encoding_manual);
        assert_eq!(slot.source.encoding.label(), "windows-1252");
        assert_eq!(slot.source.lines[0], "naÃ¯ve");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
