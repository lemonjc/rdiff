//! Flat output editor over `MergeDoc`: selection, editing primitives,
//! insert/delete line and snapshot undo/redo. Pure logic so it can be tested
//! without GPUI and shared by the custom-painted output pane.

use std::collections::BTreeMap;
use std::ops::Range;

use rdiff_core::{MergeDoc, MergeGroup};

pub const EDITOR_UNDO_LIMIT: usize = 200;
pub const CONFLICT_PLACEHOLDER: &str = "«合并冲突»";

/// Position inside the flat output editor. `col` is a UTF-8 byte offset in
/// the row's text (always on a character boundary after clamping).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct EditorPos {
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorError {
    /// Tried to edit or delete an unresolved conflict placeholder row.
    ReadOnly,
}

/// One visible output row: a line inside a `MergeGroup`, or the read-only
/// placeholder of an unresolved conflict group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlatRow {
    pub group: usize,
    pub line: Option<usize>,
    pub conflict: bool,
}

#[derive(Clone, Debug)]
struct Snapshot {
    groups: Vec<MergeGroup>,
    anchor: EditorPos,
    cursor: EditorPos,
}

#[derive(Clone, Debug)]
pub struct OutputEditor {
    pub anchor: EditorPos,
    pub cursor: EditorPos,
    pub dragging: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    coalesce: bool,
}

impl Default for OutputEditor {
    fn default() -> Self {
        Self::new()
    }
}

/// Flat rows exactly matching `OutputModel` rows: empty groups contribute
/// nothing, unresolved conflict groups contribute their placeholder line.
pub fn flat_rows(doc: &MergeDoc) -> Vec<FlatRow> {
    let mut rows = Vec::new();
    for (group_idx, group) in doc.groups.iter().enumerate() {
        for (line_idx, line) in group.lines.iter().enumerate() {
            rows.push(FlatRow {
                group: group_idx,
                line: Some(line_idx),
                conflict: line.conflict,
            });
        }
    }
    rows
}

pub fn row_text(doc: &MergeDoc, rows: &[FlatRow], row: usize) -> Option<String> {
    let info = rows.get(row)?;
    if info.conflict {
        return Some(CONFLICT_PLACEHOLDER.to_owned());
    }
    let line = doc.groups.get(info.group)?.lines.get(info.line?)?;
    Some(doc.line_text(line).to_owned())
}

pub fn clamp_col(text: &str, col: usize) -> usize {
    let mut col = col.min(text.len());
    while col > 0 && !text.is_char_boundary(col) {
        col -= 1;
    }
    col
}

fn prev_char_boundary(text: &str, col: usize) -> usize {
    let col = clamp_col(text, col);
    if col == 0 {
        return 0;
    }
    text[..col]
        .char_indices()
        .next_back()
        .map(|(idx, _)| idx)
        .unwrap_or(0)
}

fn next_char_boundary(text: &str, col: usize) -> usize {
    let col = clamp_col(text, col);
    if col >= text.len() {
        return text.len();
    }
    col + text[col..].chars().next().map(char::len_utf8).unwrap_or(1)
}

pub fn clamp_pos(doc: &MergeDoc, pos: EditorPos) -> EditorPos {
    let rows = flat_rows(doc);
    if rows.is_empty() {
        return EditorPos::default();
    }
    let row = pos.row.min(rows.len() - 1);
    let text = row_text(doc, &rows, row).unwrap_or_default();
    EditorPos {
        row,
        col: clamp_col(&text, pos.col),
    }
}

pub fn selection_range(anchor: EditorPos, cursor: EditorPos) -> Range<EditorPos> {
    if anchor <= cursor {
        anchor..cursor
    } else {
        cursor..anchor
    }
}

impl OutputEditor {
    pub fn new() -> Self {
        Self {
            anchor: EditorPos::default(),
            cursor: EditorPos::default(),
            dragging: false,
            undo: Vec::new(),
            redo: Vec::new(),
            coalesce: false,
        }
    }

    /// Called when the merge document was rebuilt by an external action
    /// (choose side, global choose, options, reload, ...). History is cleared
    /// because the document structure was replaced.
    pub fn reset(&mut self, doc: Option<&MergeDoc>) {
        self.undo.clear();
        self.redo.clear();
        self.coalesce = false;
        self.dragging = false;
        match doc {
            Some(doc) => {
                self.cursor = clamp_pos(doc, self.cursor);
                self.anchor = self.cursor;
            }
            None => {
                self.cursor = EditorPos::default();
                self.anchor = EditorPos::default();
            }
        }
    }

    pub fn clamp(&mut self, doc: &MergeDoc) {
        self.cursor = clamp_pos(doc, self.cursor);
        self.anchor = clamp_pos(doc, self.anchor);
    }

    pub fn collapse_selection(&mut self) {
        self.anchor = self.cursor;
        self.coalesce = false;
    }

    pub fn selection(&self) -> Range<EditorPos> {
        selection_range(self.anchor, self.cursor)
    }

    pub fn has_selection(&self) -> bool {
        self.anchor != self.cursor
    }

    pub fn set_cursor(&mut self, doc: &MergeDoc, pos: EditorPos, extend: bool) {
        self.cursor = clamp_pos(doc, pos);
        if !extend {
            self.anchor = self.cursor;
        }
        self.coalesce = false;
    }

    pub fn selection_bounds(&self) -> (EditorPos, EditorPos) {
        let range = self.selection();
        (range.start, range.end)
    }

    pub fn select_all(&mut self, doc: &MergeDoc) {
        let rows = flat_rows(doc);
        self.coalesce = false;
        if rows.is_empty() {
            self.anchor = EditorPos::default();
            self.cursor = EditorPos::default();
            return;
        }
        self.anchor = EditorPos::default();
        let last = rows.len() - 1;
        let col = row_text(doc, &rows, last)
            .map(|text| text.len())
            .unwrap_or(0);
        self.cursor = EditorPos { row: last, col };
    }

    pub fn current_row_text(&self, doc: &MergeDoc) -> Option<String> {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return None;
        }
        let pos = clamp_pos(doc, self.cursor);
        row_text(doc, &rows, pos.row)
    }

    pub fn selected_text(&self, doc: &MergeDoc) -> Option<String> {
        if self.anchor == self.cursor {
            return None;
        }
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return None;
        }
        let range = self.selection();
        let start = clamp_pos(doc, range.start);
        let end = clamp_pos(doc, range.end);
        let mut out = String::new();
        for row in start.row..=end.row {
            let text = row_text(doc, &rows, row).unwrap_or_default();
            let s = if row == start.row {
                clamp_col(&text, start.col)
            } else {
                0
            };
            let e = if row == end.row {
                clamp_col(&text, end.col)
            } else {
                text.len()
            };
            if row > start.row {
                out.push('\n');
            }
            if s <= e {
                out.push_str(&text[s..e]);
            }
        }
        Some(out)
    }

    pub fn move_left(&mut self, doc: &MergeDoc, extend: bool) {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return;
        }
        self.coalesce = false;
        if !extend && self.has_selection() {
            let start = self.selection().start;
            self.cursor = start;
            self.anchor = start;
            return;
        }
        let cur = clamp_pos(doc, self.cursor);
        let text = row_text(doc, &rows, cur.row).unwrap_or_default();
        let next = if cur.col > 0 {
            EditorPos {
                row: cur.row,
                col: prev_char_boundary(&text, cur.col),
            }
        } else if cur.row > 0 {
            let prev = cur.row - 1;
            let prev_text = row_text(doc, &rows, prev).unwrap_or_default();
            EditorPos {
                row: prev,
                col: prev_text.len(),
            }
        } else {
            cur
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
    }

    pub fn move_right(&mut self, doc: &MergeDoc, extend: bool) {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return;
        }
        self.coalesce = false;
        if !extend && self.has_selection() {
            let end = self.selection().end;
            self.cursor = end;
            self.anchor = end;
            return;
        }
        let cur = clamp_pos(doc, self.cursor);
        let text = row_text(doc, &rows, cur.row).unwrap_or_default();
        let next = if cur.col < text.len() {
            EditorPos {
                row: cur.row,
                col: next_char_boundary(&text, cur.col),
            }
        } else if cur.row + 1 < rows.len() {
            EditorPos {
                row: cur.row + 1,
                col: 0,
            }
        } else {
            cur
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
    }

    pub fn move_vertical(&mut self, doc: &MergeDoc, down: bool, extend: bool) {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return;
        }
        self.coalesce = false;
        let cur = clamp_pos(doc, self.cursor);
        let target_row = if down {
            (cur.row + 1).min(rows.len() - 1)
        } else {
            cur.row.saturating_sub(1)
        };
        if target_row == cur.row {
            if !extend {
                self.anchor = self.cursor;
            }
            return;
        }
        let text = row_text(doc, &rows, target_row).unwrap_or_default();
        let next = EditorPos {
            row: target_row,
            col: clamp_col(&text, cur.col),
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
    }

    pub fn move_home(&mut self, doc: &MergeDoc, extend: bool) {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return;
        }
        self.coalesce = false;
        let cur = clamp_pos(doc, self.cursor);
        let next = EditorPos {
            row: cur.row,
            col: 0,
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
    }

    pub fn move_end(&mut self, doc: &MergeDoc, extend: bool) {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return;
        }
        self.coalesce = false;
        let cur = clamp_pos(doc, self.cursor);
        let len = row_text(doc, &rows, cur.row)
            .map(|text| text.len())
            .unwrap_or(0);
        let next = EditorPos {
            row: cur.row,
            col: len,
        };
        self.cursor = next;
        if !extend {
            self.anchor = next;
        }
    }

    fn push_undo(&mut self, doc: &MergeDoc) {
        self.undo.push(Snapshot {
            groups: doc.groups.clone(),
            anchor: self.anchor,
            cursor: self.cursor,
        });
        if self.undo.len() > EDITOR_UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Replace `start..end` with `text` (may contain `\n`). `typing` marks
    /// single-line text insertion that coalesces with the previous typing
    /// session into one undo step.
    fn replace_range(
        &mut self,
        doc: &mut MergeDoc,
        start: EditorPos,
        end: EditorPos,
        text: &str,
        typing: bool,
    ) -> Result<bool, EditorError> {
        let rows = flat_rows(doc);
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let parts: Vec<&str> = normalized.split('\n').collect();

        if rows.is_empty() {
            if normalized.is_empty() {
                return Ok(false);
            }
            let Some(group_idx) = doc
                .groups
                .iter()
                .position(|group| !group.is_unresolved_conflict())
            else {
                return Err(EditorError::ReadOnly);
            };
            if !(typing && self.coalesce) {
                self.push_undo(doc);
            }
            for (idx, part) in parts.iter().enumerate() {
                doc.insert_line(group_idx, idx, part);
            }
            self.cursor = EditorPos {
                row: parts.len() - 1,
                col: parts.last().map(|p| p.len()).unwrap_or(0),
            };
            self.anchor = self.cursor;
            self.coalesce = typing && parts.len() == 1;
            return Ok(true);
        }

        let start = clamp_pos(doc, start);
        let end = clamp_pos(doc, end);
        let (s, e) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        let affected = rows.get(s.row..=e.row).ok_or(EditorError::ReadOnly)?;
        for info in affected {
            if info.conflict || info.line.is_none() {
                return Err(EditorError::ReadOnly);
            }
        }

        let start_text = row_text(doc, &rows, s.row).unwrap_or_default();
        let end_text = if e.row == s.row {
            start_text.clone()
        } else {
            row_text(doc, &rows, e.row).unwrap_or_default()
        };
        let s_col = clamp_col(&start_text, s.col);
        let e_col = clamp_col(&end_text, e.col);
        let prefix = &start_text[..s_col];
        let suffix = &end_text[e_col..];
        let mut replacement: Vec<String> = Vec::with_capacity(parts.len());
        if parts.len() == 1 {
            replacement.push(format!("{prefix}{}{suffix}", parts[0]));
        } else {
            replacement.push(format!("{prefix}{}", parts[0]));
            for part in &parts[1..parts.len() - 1] {
                replacement.push((*part).to_owned());
            }
            replacement.push(format!("{}{suffix}", parts[parts.len() - 1]));
        }

        let cursor_col = if parts.len() == 1 {
            s_col + parts[0].len()
        } else {
            parts[parts.len() - 1].len()
        };

        if s == e && replacement.len() == 1 && replacement[0] == start_text {
            // Empty insertion / no-op: only advance the cursor to the
            // intended insertion point.
            if !normalized.is_empty() {
                self.cursor = EditorPos {
                    row: s.row,
                    col: clamp_col(&start_text, cursor_col),
                };
                self.anchor = self.cursor;
            }
            return Ok(false);
        }

        if !(typing && self.coalesce) {
            self.push_undo(doc);
        }

        let first = rows[s.row];
        let first_group = first.group;
        let first_line = first.line.ok_or(EditorError::ReadOnly)?;

        // Delete every affected line except the anchor line of the first row.
        let mut deletions: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        if s.row < e.row {
            for info in rows[s.row + 1..=e.row].iter() {
                let Some(line_idx) = info.line else {
                    return Err(EditorError::ReadOnly);
                };
                deletions.entry(info.group).or_default().push(line_idx);
            }
        }
        for (group_idx, mut indices) in deletions {
            indices.sort_unstable();
            for line_idx in indices.into_iter().rev() {
                doc.delete_line(group_idx, line_idx);
            }
        }

        doc.set_line_text(first_group, first_line, &replacement[0]);
        for (offset, line) in replacement[1..].iter().enumerate() {
            doc.insert_line(first_group, first_line + 1 + offset, line);
        }

        let new_rows = flat_rows(doc);
        let last_line_in_group = first_line + replacement.len() - 1;
        let cursor_row = new_rows
            .iter()
            .position(|row| row.group == first_group && row.line == Some(last_line_in_group))
            .unwrap_or_else(|| s.row.min(new_rows.len().saturating_sub(1)));
        self.cursor = EditorPos {
            row: cursor_row,
            col: clamp_col(
                replacement.last().map(String::as_str).unwrap_or(""),
                cursor_col,
            ),
        };
        self.anchor = self.cursor;
        self.coalesce = typing && replacement.len() == 1;
        Ok(true)
    }

    pub fn insert_text(&mut self, doc: &mut MergeDoc, text: &str) -> Result<bool, EditorError> {
        let single_line = !text.contains('\n') && !text.contains('\r');
        let selection = self.has_selection();
        let start = self.anchor;
        let end = self.cursor;
        let result = self.replace_range(doc, start, end, text, single_line);
        if !selection && single_line && matches!(result, Ok(true)) {
            // Keep coalescing consecutive single-line typing.
        }
        result
    }

    pub fn insert_newline(&mut self, doc: &mut MergeDoc) -> Result<bool, EditorError> {
        let start = self.anchor;
        let end = self.cursor;
        self.replace_range(doc, start, end, "\n", false)
    }

    /// Insert a newline followed by `indent` (auto-indentation on Enter).
    pub fn insert_newline_with_indent(
        &mut self,
        doc: &mut MergeDoc,
        indent: &str,
    ) -> Result<bool, EditorError> {
        if indent.is_empty() {
            return self.insert_newline(doc);
        }
        let start = self.anchor;
        let end = self.cursor;
        let text = format!("\n{indent}");
        self.replace_range(doc, start, end, &text, false)
    }

    pub fn delete_selection(&mut self, doc: &mut MergeDoc) -> Result<bool, EditorError> {
        if !self.has_selection() {
            return Ok(false);
        }
        let start = self.anchor;
        let end = self.cursor;
        self.replace_range(doc, start, end, "", false)
    }

    pub fn backspace(&mut self, doc: &mut MergeDoc) -> Result<bool, EditorError> {
        if self.has_selection() {
            let start = self.anchor;
            let end = self.cursor;
            return self.replace_range(doc, start, end, "", false);
        }
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return Ok(false);
        }
        let cur = clamp_pos(doc, self.cursor);
        let text = row_text(doc, &rows, cur.row).unwrap_or_default();
        if cur.col > 0 {
            let prev = prev_char_boundary(&text, cur.col);
            self.replace_range(
                doc,
                EditorPos {
                    row: cur.row,
                    col: prev,
                },
                cur,
                "",
                false,
            )
        } else if cur.row > 0 {
            let prev_row = cur.row - 1;
            let prev_text = row_text(doc, &rows, prev_row).unwrap_or_default();
            self.replace_range(
                doc,
                EditorPos {
                    row: prev_row,
                    col: prev_text.len(),
                },
                cur,
                "",
                false,
            )
        } else {
            Ok(false)
        }
    }

    pub fn delete(&mut self, doc: &mut MergeDoc) -> Result<bool, EditorError> {
        if self.has_selection() {
            let start = self.anchor;
            let end = self.cursor;
            return self.replace_range(doc, start, end, "", false);
        }
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return Ok(false);
        }
        let cur = clamp_pos(doc, self.cursor);
        let text = row_text(doc, &rows, cur.row).unwrap_or_default();
        if cur.col < text.len() {
            let next = next_char_boundary(&text, cur.col);
            self.replace_range(
                doc,
                cur,
                EditorPos {
                    row: cur.row,
                    col: next,
                },
                "",
                false,
            )
        } else if cur.row + 1 < rows.len() {
            self.replace_range(
                doc,
                cur,
                EditorPos {
                    row: cur.row + 1,
                    col: 0,
                },
                "",
                false,
            )
        } else {
            Ok(false)
        }
    }

    pub fn insert_line_below(&mut self, doc: &mut MergeDoc) -> Result<bool, EditorError> {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            let Some(group_idx) = doc
                .groups
                .iter()
                .position(|group| !group.is_unresolved_conflict())
            else {
                return Err(EditorError::ReadOnly);
            };
            self.push_undo(doc);
            doc.insert_line(group_idx, 0, "");
            self.cursor = EditorPos::default();
            self.anchor = self.cursor;
            self.coalesce = false;
            return Ok(true);
        }
        let cur = clamp_pos(doc, self.cursor);
        let info = rows[cur.row];
        if info.conflict {
            return Err(EditorError::ReadOnly);
        }
        let line_idx = info.line.ok_or(EditorError::ReadOnly)?;
        self.push_undo(doc);
        doc.insert_line(info.group, line_idx + 1, "");
        self.cursor = EditorPos {
            row: cur.row + 1,
            col: 0,
        };
        self.anchor = self.cursor;
        self.coalesce = false;
        Ok(true)
    }

    pub fn delete_current_line(&mut self, doc: &mut MergeDoc) -> Result<bool, EditorError> {
        let rows = flat_rows(doc);
        if rows.is_empty() {
            return Ok(false);
        }
        let cur = clamp_pos(doc, self.cursor);
        let info = rows[cur.row];
        if info.conflict {
            return Err(EditorError::ReadOnly);
        }
        let line_idx = info.line.ok_or(EditorError::ReadOnly)?;
        self.push_undo(doc);
        doc.delete_line(info.group, line_idx);
        let new_rows = flat_rows(doc);
        if new_rows.is_empty() {
            self.cursor = EditorPos::default();
            self.anchor = self.cursor;
        } else {
            let row = cur.row.min(new_rows.len() - 1);
            self.cursor = EditorPos { row, col: 0 };
            self.anchor = self.cursor;
        }
        self.coalesce = false;
        Ok(true)
    }

    pub fn undo(&mut self, doc: &mut MergeDoc) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut doc.groups, snapshot.groups);
        self.redo.push(Snapshot {
            groups: current,
            anchor: self.anchor,
            cursor: self.cursor,
        });
        self.anchor = snapshot.anchor;
        self.cursor = snapshot.cursor;
        self.coalesce = false;
        true
    }

    pub fn redo(&mut self, doc: &mut MergeDoc) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut doc.groups, snapshot.groups);
        self.undo.push(Snapshot {
            groups: current,
            anchor: self.anchor,
            cursor: self.cursor,
        });
        self.anchor = snapshot.anchor;
        self.cursor = snapshot.cursor;
        self.coalesce = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rdiff_core::{DiffOptions, align_three, align_two};

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn doc3(a: &[&str], b: &[&str], c: &[&str]) -> MergeDoc {
        let (a, b, c) = (lines(a), lines(b), lines(c));
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        MergeDoc::new(a, b, Some(c), rows)
    }

    fn conflict_doc() -> MergeDoc {
        doc3(
            &["keep", "base", "tail"],
            &["keep", "local", "tail"],
            &["keep", "remote", "tail"],
        )
    }

    #[test]
    fn conflict_placeholder_is_read_only_without_silent_resolution() {
        let mut doc = conflict_doc();
        let mut editor = OutputEditor::new();
        let rows = flat_rows(&doc);
        assert_eq!(rows.len(), 3);
        assert!(rows[1].conflict);
        assert_eq!(row_text(&doc, &rows, 1).unwrap(), CONFLICT_PLACEHOLDER);

        editor.set_cursor(&doc, EditorPos { row: 1, col: 0 }, false);
        assert_eq!(
            editor.insert_text(&mut doc, "X"),
            Err(EditorError::ReadOnly)
        );
        assert_eq!(editor.backspace(&mut doc), Err(EditorError::ReadOnly));
        assert_eq!(editor.insert_newline(&mut doc), Err(EditorError::ReadOnly));
        assert_eq!(
            editor.delete_current_line(&mut doc),
            Err(EditorError::ReadOnly)
        );
        editor.select_all(&doc);
        assert_eq!(
            editor.insert_text(&mut doc, "Z"),
            Err(EditorError::ReadOnly)
        );
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert!(!doc.has_edits());
        let groups_before = doc.groups.clone();
        assert!(!editor.undo(&mut doc));
        assert_eq!(doc.groups, groups_before);
    }

    #[test]
    fn edits_resolved_rows_with_split_paste_and_join() {
        let mut doc = conflict_doc();
        doc.choose(1, rdiff_core::Side::B);
        let mut editor = OutputEditor::new();
        let rows = flat_rows(&doc);
        assert_eq!(rows.len(), 3);

        // Edit in the middle of "local": cursor after "loc".
        editor.set_cursor(&doc, EditorPos { row: 1, col: 3 }, false);
        assert_eq!(editor.insert_text(&mut doc, "X"), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["keep", "locXal", "tail"]);
        assert_eq!(editor.cursor, EditorPos { row: 1, col: 4 });
        assert!(doc.groups[1].lines[0].edited);
        assert_eq!(doc.groups[1].lines[0].source, Some(rdiff_core::Side::B));

        // Multi-line paste splits the current line into three.
        assert_eq!(editor.insert_text(&mut doc, "\nnew\n"), Ok(true));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "locX", "new", "al", "tail"]
        );
        assert_eq!(editor.cursor, EditorPos { row: 3, col: 0 });

        // Backspace at row start joins with the previous line.
        editor.set_cursor(&doc, EditorPos { row: 3, col: 0 }, false);
        assert_eq!(editor.backspace(&mut doc), Ok(true));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "locX", "newal", "tail"]
        );
        assert_eq!(editor.cursor, EditorPos { row: 2, col: 3 });

        // Enter at end of "tail" adds an empty line below.
        editor.set_cursor(&doc, EditorPos { row: 3, col: 4 }, false);
        assert_eq!(editor.insert_newline(&mut doc), Ok(true));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "locX", "newal", "tail", ""]
        );
        assert_eq!(editor.cursor, EditorPos { row: 4, col: 0 });
    }

    #[test]
    fn typing_coalesces_into_one_undo_and_navigation_starts_new_group() {
        let mut doc = conflict_doc();
        doc.choose(1, rdiff_core::Side::B);
        let mut editor = OutputEditor::new();
        editor.set_cursor(&doc, EditorPos { row: 1, col: 0 }, false);
        assert_eq!(editor.insert_text(&mut doc, "A"), Ok(true));
        assert_eq!(editor.insert_text(&mut doc, "B"), Ok(true));
        assert_eq!(editor.insert_text(&mut doc, "C"), Ok(true));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "ABClocal", "tail"]
        );
        // One undo removes the whole coalesced typing session.
        assert!(editor.undo(&mut doc));
        assert_eq!(doc.output_lines().unwrap(), vec!["keep", "local", "tail"]);
        assert!(editor.redo(&mut doc));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "ABClocal", "tail"]
        );
        // Moving the cursor ends coalescing; next typing is a separate step.
        editor.move_end(&doc, false);
        assert_eq!(editor.insert_text(&mut doc, "!"), Ok(true));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "ABClocal!", "tail"]
        );
        assert!(editor.undo(&mut doc));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "ABClocal", "tail"]
        );
        assert!(editor.undo(&mut doc));
        assert_eq!(doc.output_lines().unwrap(), vec!["keep", "local", "tail"]);
    }

    #[test]
    fn selection_copy_replace_and_select_all() {
        let mut doc = conflict_doc();
        doc.choose(1, rdiff_core::Side::B);
        let mut editor = OutputEditor::new();
        editor.set_cursor(&doc, EditorPos { row: 0, col: 1 }, false);
        editor.set_cursor(&doc, EditorPos { row: 2, col: 2 }, true);
        assert_eq!(editor.selected_text(&doc).unwrap(), "eep\nlocal\nta");

        // Typing over the selection replaces it.
        assert_eq!(editor.insert_text(&mut doc, "X"), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["kXil"]);
        assert!(!editor.has_selection());

        let mut doc = conflict_doc();
        doc.choose(1, rdiff_core::Side::B);
        let mut editor = OutputEditor::new();
        editor.select_all(&doc);
        assert_eq!(editor.selected_text(&doc).unwrap(), "keep\nlocal\ntail");
        assert_eq!(editor.insert_text(&mut doc, "only"), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["only"]);
        let rows = flat_rows(&doc);
        assert_eq!(rows.len(), 1);
        assert_eq!(editor.cursor, EditorPos { row: 0, col: 4 });
    }

    #[test]
    fn insert_delete_line_undo_redo_and_delete_all() {
        let mut doc = conflict_doc();
        doc.choose(1, rdiff_core::Side::B);
        let mut editor = OutputEditor::new();
        editor.set_cursor(&doc, EditorPos { row: 1, col: 0 }, false);
        assert_eq!(editor.insert_line_below(&mut doc), Ok(true));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "local", "", "tail"]
        );
        assert_eq!(editor.cursor, EditorPos { row: 2, col: 0 });

        assert_eq!(editor.delete_current_line(&mut doc), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["keep", "local", "tail"]);
        assert!(editor.undo(&mut doc));
        assert_eq!(
            doc.output_lines().unwrap(),
            vec!["keep", "local", "", "tail"]
        );
        assert!(editor.redo(&mut doc));
        assert_eq!(doc.output_lines().unwrap(), vec!["keep", "local", "tail"]);

        // Deleting every line empties the output; typing recovers into a line.
        let mut doc = doc3(&["a"], &["a"], &["a"]);
        let mut editor = OutputEditor::new();
        assert_eq!(editor.delete_current_line(&mut doc), Ok(true));
        assert!(flat_rows(&doc).is_empty());
        assert_eq!(doc.output_lines().unwrap(), Vec::<String>::new());
        assert_eq!(editor.insert_text(&mut doc, "recovered"), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["recovered"]);
    }

    #[test]
    fn reset_after_external_rebuild_clamps_and_clears_history() {
        let mut doc = conflict_doc();
        doc.choose(1, rdiff_core::Side::B);
        let mut editor = OutputEditor::new();
        editor.set_cursor(&doc, EditorPos { row: 1, col: 3 }, false);
        assert_eq!(editor.insert_text(&mut doc, "Z"), Ok(true));
        // External rebuild: conflict resolved to A (lines change) and undo cleared.
        doc.set_chosen(1, &[rdiff_core::Side::A]);
        editor.set_cursor(&doc, EditorPos { row: 9, col: 99 }, false);
        editor.reset(Some(&doc));
        assert_eq!(editor.cursor, EditorPos { row: 2, col: 4 });
        assert!(!editor.has_selection());
        assert!(!editor.undo(&mut doc));
        // Editing works again on the rebuilt document.
        editor.set_cursor(&doc, EditorPos { row: 1, col: 0 }, false);
        assert_eq!(editor.insert_text(&mut doc, "X"), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["keep", "Xbase", "tail"]);
    }

    #[test]
    fn two_file_merge_conflict_placeholder_read_only_after_choose() {
        let a = lines(&["a"]);
        let b = lines(&["b"]);
        let rows = align_two(&a, &b, &DiffOptions::default());
        let mut doc = MergeDoc::new(a, b, None, rows);
        let mut editor = OutputEditor::new();
        editor.set_cursor(&doc, EditorPos::default(), false);
        assert_eq!(
            editor.insert_text(&mut doc, "x"),
            Err(EditorError::ReadOnly)
        );
        doc.choose(0, rdiff_core::Side::B);
        assert_eq!(editor.insert_text(&mut doc, "x"), Ok(true));
        assert_eq!(doc.output_lines().unwrap(), vec!["xb"]);
    }
}
