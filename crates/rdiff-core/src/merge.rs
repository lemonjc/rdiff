//! Three-way merge classification and the editable merge document.

use std::ops::Range;

use regex::Regex;

use crate::align::{AlignAnchor, AlignRow, align_rows};
use crate::text::{DiffOptions, LineEnding, serialize_lines};

/// Input file identity: A = base, B = local, C = remote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    A,
    B,
    C,
}

impl Side {
    pub fn index(self) -> usize {
        match self {
            Side::A => 0,
            Side::B => 1,
            Side::C => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Side::A => "A",
            Side::B => "B",
            Side::C => "C",
        }
    }
}

/// Result class of a single aligned row in a merge (KDiff3's `e_MergeDetails`
/// without its placeholder value).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeClass {
    NoChange,
    BChanged,
    CChanged,
    BCChangedEqual,
    BCChangedConflict,
    BDeleted,
    CDeleted,
    BCDeleted,
    BChangedCDeleted,
    CChangedBDeleted,
    BAdded,
    CAdded,
    BCAdded,
    BCAddedEqual,
}

/// Per-row merge decision derived from the aligned row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowDecision {
    pub class: MergeClass,
    pub conflict: bool,
    pub whitespace_conflict: bool,
    /// Automatically chosen source for non-conflict changes.
    pub src: Option<Side>,
    /// The selected source has no line here (deletion).
    pub removed: bool,
}

/// Classify a single aligned row for a two-file or three-file merge.
pub fn classify_row(row: &AlignRow, three_way: bool) -> RowDecision {
    if !three_way {
        return classify_two(row);
    }
    let has_a = row.a.is_some();
    let has_b = row.b.is_some();
    let has_c = row.c.is_some();
    let fab = row.fine_ab.is_some();
    let fbc = row.fine_bc.is_some();
    let fac = row.fine_ac.is_some();

    let (class, conflict, src, removed) = match (has_a, has_b, has_c) {
        (true, true, true) => match (fab, fbc, fac) {
            (false, false, false) => (MergeClass::NoChange, false, None, false),
            (false, true, true) => (MergeClass::CChanged, false, Some(Side::C), false),
            (true, true, false) => (MergeClass::BChanged, false, Some(Side::B), false),
            (true, false, true) => (MergeClass::BCChangedEqual, false, Some(Side::C), false),
            _ => (MergeClass::BCChangedConflict, true, None, false),
        },
        (true, true, false) => {
            if fab {
                (MergeClass::BChangedCDeleted, true, None, false)
            } else {
                (MergeClass::CDeleted, false, Some(Side::C), true)
            }
        }
        (true, false, true) => {
            if fac {
                (MergeClass::CChangedBDeleted, true, None, false)
            } else {
                (MergeClass::BDeleted, false, Some(Side::B), true)
            }
        }
        (false, true, true) => {
            if fbc {
                (MergeClass::BCAdded, true, None, false)
            } else {
                (MergeClass::BCAddedEqual, false, Some(Side::C), false)
            }
        }
        (false, false, true) => (MergeClass::CAdded, false, Some(Side::C), false),
        (false, true, false) => (MergeClass::BAdded, false, Some(Side::B), false),
        (true, false, false) => (MergeClass::BCDeleted, false, Some(Side::C), true),
        (false, false, false) => (MergeClass::NoChange, false, None, false),
    };

    let whitespace_conflict =
        conflict && ((row.eq_ab && row.eq_ac) || (row.white_a && row.white_b && row.white_c));
    RowDecision {
        class,
        conflict,
        whitespace_conflict,
        src,
        removed,
    }
}

fn classify_two(row: &AlignRow) -> RowDecision {
    let has_a = row.a.is_some();
    let has_b = row.b.is_some();
    if has_a && has_b {
        if row.fine_ab.is_none() {
            RowDecision {
                class: MergeClass::NoChange,
                conflict: false,
                whitespace_conflict: false,
                src: None,
                removed: false,
            }
        } else {
            RowDecision {
                class: MergeClass::BChanged,
                conflict: true,
                whitespace_conflict: row.eq_ab || (row.white_a && row.white_b),
                src: None,
                removed: false,
            }
        }
    } else if has_a {
        RowDecision {
            class: MergeClass::BDeleted,
            conflict: true,
            whitespace_conflict: false,
            src: None,
            removed: false,
        }
    } else {
        RowDecision {
            class: MergeClass::BAdded,
            conflict: true,
            whitespace_conflict: false,
            src: None,
            removed: false,
        }
    }
}

/// Validate a full-line regular expression pattern (KDiff3-style exact match).
pub fn validate_regex(pattern: &str) -> Result<(), regex::Error> {
    Regex::new(&format!("^(?:{pattern})$")).map(|_| ())
}

/// Which groups a global "choose side" applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlobalScope {
    /// Every changed group (deltas and conflicts).
    AllGroups,
    /// Unresolved conflict groups.
    UnsolvedConflicts,
    /// Unresolved whitespace-only conflict groups.
    UnsolvedWhitespaceConflicts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Stable,
    Delta,
    Conflict,
}

/// One output line inside a merge group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeLine {
    pub source: Option<Side>,
    /// Alignment row this line came from.
    pub row: usize,
    /// Placeholder row for an unresolved conflict (not written to output).
    pub conflict: bool,
    /// User edited or inserted line.
    pub edited: bool,
    /// Edited text overriding the source line.
    pub text: Option<String>,
}

/// A run of consecutive alignment rows of the same merge kind.
#[derive(Clone, Debug, PartialEq)]
pub struct MergeGroup {
    pub rows: Range<usize>,
    pub kind: GroupKind,
    pub whitespace_conflict: bool,
    /// Chosen sources in output order. Empty for stable and unresolved
    /// conflict groups.
    pub chosen: Vec<Side>,
    pub lines: Vec<MergeLine>,
}

impl MergeGroup {
    /// A conflict group is resolved once at least one source is chosen.
    pub fn resolved(&self) -> bool {
        self.kind != GroupKind::Conflict || !self.chosen.is_empty()
    }

    pub fn is_unresolved_conflict(&self) -> bool {
        self.kind == GroupKind::Conflict && self.chosen.is_empty()
    }
}

/// The editable merge document.
#[derive(Clone, Debug)]
pub struct MergeDoc {
    a: Vec<String>,
    b: Vec<String>,
    c: Vec<String>,
    pub rows: Vec<AlignRow>,
    pub three_way: bool,
    pub groups: Vec<MergeGroup>,
}

/// Align and build a merge document in one step.
pub fn build_merge(
    a: &[String],
    b: &[String],
    c: Option<&[String]>,
    opts: &DiffOptions,
    anchors: &[AlignAnchor],
) -> Result<MergeDoc, String> {
    let rows = align_rows(a, b, c, opts, anchors)?;
    Ok(MergeDoc::new(
        a.to_vec(),
        b.to_vec(),
        c.map(|lines| lines.to_vec()),
        rows,
    ))
}

impl MergeDoc {
    /// Build a merge document from precomputed alignment rows. `c = None`
    /// selects the two-file merge interpretation.
    pub fn new(
        a: Vec<String>,
        b: Vec<String>,
        c: Option<Vec<String>>,
        rows: Vec<AlignRow>,
    ) -> Self {
        let three_way = c.is_some();
        let mut doc = MergeDoc {
            a,
            b,
            c: c.unwrap_or_default(),
            rows,
            three_way,
            groups: Vec::new(),
        };
        doc.rebuild_auto();
        doc
    }

    fn side_index(&self, row: usize, side: Side) -> Option<usize> {
        let r = &self.rows[row];
        match side {
            Side::A => r.a,
            Side::B => r.b,
            Side::C => r.c,
        }
    }

    /// Text of a source line at an alignment row.
    pub fn row_text(&self, row: usize, side: Side) -> Option<&str> {
        let idx = self.side_index(row, side)?;
        Some(match side {
            Side::A => &self.a[idx],
            Side::B => &self.b[idx],
            Side::C => &self.c[idx],
        })
    }

    /// Text of an output line (user edit or source line).
    pub fn line_text<'a>(&'a self, line: &'a MergeLine) -> &'a str {
        if let Some(text) = &line.text {
            return text;
        }
        if let Some(side) = line.source
            && let Some(text) = self.row_text(line.row, side)
        {
            return text;
        }
        ""
    }

    fn build_lines_for(&self, sides: &[Side], rows: Range<usize>) -> Vec<MergeLine> {
        let mut lines = Vec::new();
        for &side in sides {
            for row in rows.clone() {
                if self.side_index(row, side).is_some() {
                    lines.push(MergeLine {
                        source: Some(side),
                        row,
                        conflict: false,
                        edited: false,
                        text: None,
                    });
                }
            }
        }
        lines
    }

    fn build_stable_lines(&self, rows: Range<usize>) -> Vec<MergeLine> {
        let mut lines = Vec::new();
        for row in rows {
            let side = if self.rows[row].a.is_some() {
                Side::A
            } else if self.rows[row].b.is_some() {
                Side::B
            } else {
                Side::C
            };
            lines.push(MergeLine {
                source: Some(side),
                row,
                conflict: false,
                edited: false,
                text: None,
            });
        }
        lines
    }

    fn conflict_placeholder(&self, row: usize) -> MergeLine {
        MergeLine {
            source: None,
            row,
            conflict: true,
            edited: false,
            text: None,
        }
    }

    /// Rebuild all groups from the alignment with automatic merge decisions,
    /// discarding user choices and edits.
    pub fn reset_auto(&mut self) {
        self.rebuild_auto();
    }

    fn rebuild_auto(&mut self) {
        self.groups.clear();
        if self.rows.is_empty() {
            return;
        }
        let decisions: Vec<RowDecision> = self
            .rows
            .iter()
            .map(|row| classify_row(row, self.three_way))
            .collect();

        let mut start = 0usize;
        while start < self.rows.len() {
            let mut end = start + 1;
            while end < self.rows.len() && same_group(&decisions[end - 1], &decisions[end]) {
                end += 1;
            }
            let rows = start..end;
            let decision = decisions[start];
            let group = if decision.conflict {
                MergeGroup {
                    rows: rows.clone(),
                    kind: GroupKind::Conflict,
                    whitespace_conflict: decision.whitespace_conflict,
                    chosen: Vec::new(),
                    lines: vec![self.conflict_placeholder(start)],
                }
            } else if let Some(side) = decision.src {
                let chosen = vec![side];
                let lines = self.build_lines_for(&chosen, rows.clone());
                MergeGroup {
                    rows: rows.clone(),
                    kind: GroupKind::Delta,
                    whitespace_conflict: false,
                    chosen,
                    lines,
                }
            } else {
                let lines = self.build_stable_lines(rows.clone());
                MergeGroup {
                    rows: rows.clone(),
                    kind: GroupKind::Stable,
                    whitespace_conflict: false,
                    chosen: Vec::new(),
                    lines,
                }
            };
            self.groups.push(group);
            start = end;
        }
    }

    pub fn unsolved_conflicts(&self) -> usize {
        self.groups
            .iter()
            .filter(|g| g.is_unresolved_conflict())
            .count()
    }

    pub fn whitespace_conflicts(&self) -> usize {
        self.groups
            .iter()
            .filter(|g| g.is_unresolved_conflict() && g.whitespace_conflict)
            .count()
    }

    pub fn solved_conflicts(&self) -> usize {
        self.groups
            .iter()
            .filter(|g| g.kind == GroupKind::Conflict && g.resolved())
            .count()
    }

    pub fn group_for_row(&self, row: usize) -> Option<usize> {
        self.groups.iter().position(|g| g.rows.contains(&row))
    }

    pub fn has_edits(&self) -> bool {
        self.groups
            .iter()
            .any(|g| g.lines.iter().any(|line| line.edited))
    }

    /// Whether groups differ from the automatic merge result (user choices,
    /// edits, resolved/unresolved changes). Used to confirm before re-merging.
    pub fn has_manual_changes(&self) -> bool {
        let mut auto = self.clone();
        auto.rebuild_auto();
        self.groups != auto.groups
    }

    /// Toggle one source in a group (KDiff3's choose semantics). Toggling the
    /// last chosen source off turns the group back into a conflict.
    pub fn choose(&mut self, group_idx: usize, side: Side) {
        if self.three_way || side != Side::C {
            // allowed sides: A/B for two-way, A/B/C for three-way
        } else {
            return;
        }
        let Some(group) = self.groups.get(group_idx) else {
            return;
        };
        if group.kind == GroupKind::Stable {
            return;
        }
        let mut chosen = group.chosen.clone();
        if let Some(pos) = chosen.iter().position(|s| *s == side) {
            chosen.remove(pos);
        } else {
            chosen.push(side);
        }
        self.set_chosen(group_idx, &chosen);
    }

    /// Replace the chosen sources of a group. Empty sides restore an
    /// unresolved conflict.
    pub fn set_chosen(&mut self, group_idx: usize, sides: &[Side]) {
        if !self.three_way && sides.contains(&Side::C) {
            return;
        }
        let Some(group) = self.groups.get(group_idx) else {
            return;
        };
        if group.kind == GroupKind::Stable {
            return;
        }
        let rows = group.rows.clone();
        let mut chosen: Vec<Side> = Vec::new();
        for &side in sides {
            if !chosen.contains(&side) {
                chosen.push(side);
            }
        }
        if chosen.is_empty() {
            let start = self.groups[group_idx].rows.start;
            let placeholder = self.conflict_placeholder(start);
            let group = &mut self.groups[group_idx];
            group.kind = GroupKind::Conflict;
            group.chosen.clear();
            group.lines = vec![placeholder];
            return;
        }
        let lines = self.build_lines_for(&chosen, rows);
        let group = &mut self.groups[group_idx];
        group.chosen = chosen;
        group.lines = lines;
    }

    /// Resolve matching groups with one source, restarting from the automatic
    /// merge (user edits are discarded, like KDiff3's global choice).
    pub fn choose_global(&mut self, side: Side, scope: GlobalScope) {
        if !self.three_way && side == Side::C {
            return;
        }
        self.rebuild_auto();
        let targets: Vec<usize> = self
            .groups
            .iter()
            .enumerate()
            .filter_map(|(idx, group)| {
                let hit = match scope {
                    GlobalScope::AllGroups => group.kind != GroupKind::Stable,
                    GlobalScope::UnsolvedConflicts => group.kind == GroupKind::Conflict,
                    GlobalScope::UnsolvedWhitespaceConflicts => {
                        group.kind == GroupKind::Conflict && group.whitespace_conflict
                    }
                };
                hit.then_some(idx)
            })
            .collect();
        for idx in targets {
            let rows = self.groups[idx].rows.clone();
            let lines = self.build_lines_for(&[side], rows);
            let group = &mut self.groups[idx];
            group.chosen = vec![side];
            group.lines = lines;
        }
    }

    /// Turn every delta into a conflict (KDiff3's "Set deltas to conflicts").
    pub fn set_deltas_to_conflicts(&mut self) {
        self.rebuild_auto();
        for group in &mut self.groups {
            if group.kind == GroupKind::Delta {
                let start = group.rows.start;
                group.kind = GroupKind::Conflict;
                group.chosen.clear();
                group.whitespace_conflict = false;
                group.lines = vec![MergeLine {
                    source: None,
                    row: start,
                    conflict: true,
                    edited: false,
                    text: None,
                }];
            }
        }
    }

    /// Split merge groups at alignment-row boundaries inside a group
    /// (boundaries before `first_row` and after `last_row`). Returns the
    /// number of splits performed. Output content is preserved.
    pub fn split_at_row_bounds(&mut self, first_row: usize, last_row: usize) -> usize {
        let mut boundaries = Vec::new();
        if first_row > 0 {
            boundaries.push(first_row);
        }
        if let Some(after) = last_row.checked_add(1) {
            boundaries.push(after);
        }
        boundaries.sort_unstable();
        boundaries.dedup();

        let mut splits = 0usize;
        let old_groups = std::mem::take(&mut self.groups);
        let mut new_groups = Vec::with_capacity(old_groups.len() + 1);
        for group in old_groups {
            let cuts: Vec<usize> = boundaries
                .iter()
                .copied()
                .filter(|boundary| *boundary > group.rows.start && *boundary < group.rows.end)
                .collect();
            if cuts.is_empty() {
                new_groups.push(group);
                continue;
            }
            splits += cuts.len();
            let mut starts = Vec::with_capacity(cuts.len() + 2);
            starts.push(group.rows.start);
            starts.extend(cuts);
            starts.push(group.rows.end);
            for pair in starts.windows(2) {
                let rows = pair[0]..pair[1];
                // Preserve the group's existing output lines (choices, edits and
                // deletions) instead of rebuilding from the automatic merge.
                let lines = if group.kind == GroupKind::Conflict && group.chosen.is_empty() {
                    vec![self.conflict_placeholder(rows.start)]
                } else {
                    group
                        .lines
                        .iter()
                        .filter(|line| rows.contains(&line.row))
                        .cloned()
                        .collect()
                };
                let sub = MergeGroup {
                    rows,
                    kind: group.kind,
                    whitespace_conflict: group.whitespace_conflict,
                    chosen: group.chosen.clone(),
                    lines,
                };
                new_groups.push(sub);
            }
        }
        self.groups = new_groups;
        splits
    }

    /// Merge every group touched by `[first_row, last_row]` into one unresolved
    /// conflict group with a placeholder row. Requires at least two groups.
    pub fn join_groups(&mut self, first_row: usize, last_row: usize) -> bool {
        let Some(start_idx) = self
            .groups
            .iter()
            .position(|group| group.rows.end > first_row)
        else {
            return false;
        };
        let Some(end_idx) = self
            .groups
            .iter()
            .rposition(|group| group.rows.start <= last_row)
        else {
            return false;
        };
        if start_idx >= end_idx || end_idx >= self.groups.len() {
            return false;
        }
        let rows_start = self.groups[start_idx].rows.start;
        let rows_end = self.groups[end_idx].rows.end;
        let placeholder = self.conflict_placeholder(rows_start);
        let merged = MergeGroup {
            rows: rows_start..rows_end,
            kind: GroupKind::Conflict,
            whitespace_conflict: false,
            chosen: Vec::new(),
            lines: vec![placeholder],
        };
        self.groups.splice(start_idx..=end_idx, [merged]);
        true
    }

    /// Replace the text of one existing output line without splitting.
    /// Conflict placeholders are read-only and reject the change.
    pub fn set_line_text(&mut self, group_idx: usize, line_idx: usize, new_text: &str) -> bool {
        let Some(group) = self.groups.get_mut(group_idx) else {
            return false;
        };
        let Some(line) = group.lines.get_mut(line_idx) else {
            return false;
        };
        if line.conflict {
            return false;
        }
        if line.text.as_deref() == Some(new_text) && line.edited {
            return false;
        }
        line.text = Some(new_text.to_owned());
        line.edited = true;
        true
    }

    /// Insert a user-edited line at `line_idx` inside a resolved group.
    /// Unresolved conflict groups reject insertion until A/B/C is chosen.
    pub fn insert_line(&mut self, group_idx: usize, line_idx: usize, text: &str) -> bool {
        let Some(group) = self.groups.get_mut(group_idx) else {
            return false;
        };
        if group.is_unresolved_conflict() || line_idx > group.lines.len() {
            return false;
        }
        let anchor_row = group
            .lines
            .get(line_idx)
            .or_else(|| group.lines.last())
            .map(|line| line.row)
            .unwrap_or(group.rows.start);
        group.lines.insert(
            line_idx,
            MergeLine {
                source: None,
                row: anchor_row,
                conflict: false,
                edited: true,
                text: Some(text.to_owned()),
            },
        );
        true
    }

    /// Delete one output line. Conflict placeholders are read-only; deleting
    /// the last editable line leaves the group with no output lines.
    pub fn delete_line(&mut self, group_idx: usize, line_idx: usize) -> bool {
        let Some(group) = self.groups.get_mut(group_idx) else {
            return false;
        };
        if line_idx >= group.lines.len() || group.lines[line_idx].conflict {
            return false;
        }
        group.lines.remove(line_idx);
        true
    }

    /// Edit one output line; embedded newlines split it into multiple lines.
    pub fn edit_line(&mut self, group_idx: usize, line_idx: usize, new_text: &str) -> bool {
        let Some(group) = self.groups.get_mut(group_idx) else {
            return false;
        };
        if line_idx >= group.lines.len() || group.lines[line_idx].conflict {
            return false;
        }
        let normalized = new_text.replace("\r\n", "\n").replace('\r', "\n");
        let parts: Vec<&str> = normalized.split('\n').collect();
        if parts.len() == 1 {
            let line = &mut group.lines[line_idx];
            line.text = Some(parts[0].to_owned());
            line.edited = true;
        } else {
            let template = group.lines[line_idx].clone();
            let replacement: Vec<MergeLine> = parts
                .into_iter()
                .map(|part| MergeLine {
                    source: template.source,
                    row: template.row,
                    conflict: false,
                    edited: true,
                    text: Some(part.to_owned()),
                })
                .collect();
            group.lines.splice(line_idx..=line_idx, replacement);
        }
        true
    }

    /// KDiff3-style regex auto-merge: a conflict group whose first row matches
    /// the pattern exactly on A, B (and C in three-way mode) selects C
    /// (or B for two inputs). Multi-row groups are split after the first row.
    pub fn apply_regex_auto_merge(&mut self, pattern: &str) -> Result<usize, regex::Error> {
        let full = Regex::new(&format!("^(?:{pattern})$"))?;
        let target_side = if self.three_way { Side::C } else { Side::B };
        let mut resolved = 0usize;
        let mut idx = 0usize;
        while idx < self.groups.len() {
            let (start, end, unresolved, ws) = {
                let group = &self.groups[idx];
                (
                    group.rows.start,
                    group.rows.end,
                    group.kind == GroupKind::Conflict && group.chosen.is_empty(),
                    group.whitespace_conflict,
                )
            };
            if !unresolved {
                idx += 1;
                continue;
            }
            let matched = {
                let text_a = self.rows[start]
                    .a
                    .and_then(|i| self.a.get(i))
                    .map(String::as_str)
                    .unwrap_or("");
                let text_b = self.rows[start]
                    .b
                    .and_then(|i| self.b.get(i))
                    .map(String::as_str)
                    .unwrap_or("");
                let text_c = self.rows[start]
                    .c
                    .and_then(|i| self.c.get(i))
                    .map(String::as_str)
                    .unwrap_or("");
                let full_match = |text: &str| {
                    full.find(text)
                        .is_some_and(|m| m.start() == 0 && m.end() == text.len())
                };
                full_match(text_a) && full_match(text_b) && (!self.three_way || full_match(text_c))
            };
            if !matched {
                idx += 1;
                continue;
            }
            resolved += 1;
            if start + 1 == end {
                let lines = self.build_lines_for(&[target_side], start..end);
                let group = &mut self.groups[idx];
                group.chosen = vec![target_side];
                group.lines = lines;
                idx += 1;
            } else {
                let first_lines = self.build_lines_for(&[target_side], start..start + 1);
                let rest_ws =
                    classify_row(&self.rows[start + 1], self.three_way).whitespace_conflict;
                let first_group = MergeGroup {
                    rows: start..start + 1,
                    kind: GroupKind::Conflict,
                    whitespace_conflict: ws,
                    chosen: vec![target_side],
                    lines: first_lines,
                };
                let rest_group = MergeGroup {
                    rows: start + 1..end,
                    kind: GroupKind::Conflict,
                    whitespace_conflict: rest_ws,
                    chosen: Vec::new(),
                    lines: vec![MergeLine {
                        source: None,
                        row: start + 1,
                        conflict: true,
                        edited: false,
                        text: None,
                    }],
                };
                self.groups.splice(idx..=idx, [first_group, rest_group]);
                idx += 1;
            }
        }
        Ok(resolved)
    }

    /// Rendered output lines; `Err(n)` when `n` conflicts are unresolved.
    pub fn output_lines(&self) -> Result<Vec<String>, usize> {
        let unresolved = self.unsolved_conflicts();
        if unresolved > 0 {
            return Err(unresolved);
        }
        let mut out = Vec::new();
        for group in &self.groups {
            for line in &group.lines {
                if line.conflict {
                    continue;
                }
                out.push(self.line_text(line).to_owned());
            }
        }
        Ok(out)
    }

    /// Rendered output text with the requested line ending settings.
    pub fn render_text(
        &self,
        line_ending: LineEnding,
        final_newline: bool,
    ) -> Result<String, usize> {
        let lines = self.output_lines()?;
        Ok(serialize_lines(&lines, line_ending, final_newline))
    }
}

fn same_group(prev: &RowDecision, cur: &RowDecision) -> bool {
    if prev.conflict || cur.conflict {
        return prev.conflict
            && cur.conflict
            && prev.whitespace_conflict == cur.whitespace_conflict;
    }
    match (prev.src, cur.src) {
        (None, None) => true,
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::align::{align_three, align_two};

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn merge3(a: &[&str], b: &[&str], c: &[&str]) -> MergeDoc {
        let (a, b, c) = (lines(a), lines(b), lines(c));
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        MergeDoc::new(a, b, Some(c), rows)
    }

    fn merge2(a: &[&str], b: &[&str]) -> MergeDoc {
        let (a, b) = (lines(a), lines(b));
        let rows = align_two(&a, &b, &DiffOptions::default());
        MergeDoc::new(a, b, None, rows)
    }

    fn output(doc: &MergeDoc) -> Vec<String> {
        doc.output_lines().expect("no unresolved conflicts")
    }

    #[test]
    fn clean_auto_merge_takes_each_side() {
        let doc = merge3(
            &["top", "base1", "base2", "bottom"],
            &["top", "local1", "base2", "bottom"],
            &["top", "base1", "remote2", "bottom"],
        );
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["top", "local1", "remote2", "bottom"]));
        let delta_sides: Vec<Vec<Side>> = doc
            .groups
            .iter()
            .filter(|g| g.kind == GroupKind::Delta)
            .map(|g| g.chosen.clone())
            .collect();
        assert_eq!(delta_sides, vec![vec![Side::B], vec![Side::C]]);
    }

    #[test]
    fn both_sides_same_change_picks_c() {
        let doc = merge3(&["old", "keep"], &["new", "keep"], &["new", "keep"]);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["new", "keep"]));
    }

    #[test]
    fn conflicting_change_blocks_save_until_resolved() {
        let mut doc = merge3(&["foo"], &["foo2"], &["bar"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert_eq!(doc.output_lines(), Err(1));
        assert!(doc.groups[0].is_unresolved_conflict());

        // The conflict group has a single placeholder line.
        assert!(doc.groups[0].lines[0].conflict);
        assert_eq!(doc.groups[0].chosen, Vec::<Side>::new());

        doc.choose(0, Side::B);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["foo2"]));
        assert_eq!(doc.groups[0].chosen, vec![Side::B]);

        // Toggling B off restores the conflict.
        doc.choose(0, Side::B);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert!(doc.groups[0].lines[0].conflict);

        // Choosing A then B concatenates in click order.
        doc.choose(0, Side::A);
        doc.choose(0, Side::B);
        assert_eq!(output(&doc), lines(&["foo", "foo2"]));
        assert_eq!(doc.groups[0].chosen, vec![Side::A, Side::B]);
    }

    #[test]
    fn change_vs_delete_conflicts_and_resolutions() {
        // B changed line 0, C deleted it.
        let mut doc = merge3(&["line", "tail"], &["changed", "tail"], &["tail"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        let conflict = doc
            .groups
            .iter()
            .position(|g| g.is_unresolved_conflict())
            .unwrap();
        doc.choose(conflict, Side::B);
        assert_eq!(output(&doc), lines(&["changed", "tail"]));
        // Clicking C toggles it on; C has no line in this group, so the
        // output is unchanged (KDiff3 choose semantics: click B off first).
        doc.choose(conflict, Side::C);
        assert_eq!(doc.groups[conflict].chosen, vec![Side::B, Side::C]);
        assert_eq!(output(&doc), lines(&["changed", "tail"]));
        doc.set_chosen(conflict, &[Side::C]);
        assert_eq!(output(&doc), lines(&["tail"]));

        // B deleted line 0, C changed it.
        let mut doc = merge3(&["line", "tail"], &["tail"], &["changed", "tail"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        let conflict = doc
            .groups
            .iter()
            .position(|g| g.is_unresolved_conflict())
            .unwrap();
        doc.choose(conflict, Side::C);
        assert_eq!(output(&doc), lines(&["changed", "tail"]));
        doc.set_chosen(conflict, &[Side::B]);
        assert_eq!(output(&doc), lines(&["tail"]));
    }

    #[test]
    fn deletions_and_additions() {
        // Both delete -> auto remove.
        let doc = merge3(&["gone", "keep"], &["keep"], &["keep"]);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["keep"]));

        // Only B adds -> auto add B line.
        let doc = merge3(&["keep"], &["added", "keep"], &["keep"]);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["added", "keep"]));

        // Both add the same line -> auto add once.
        let doc = merge3(&["keep"], &["same", "keep"], &["same", "keep"]);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["same", "keep"]));

        // Both add different lines -> conflict.
        let mut doc = merge3(&["keep"], &["mine", "keep"], &["yours", "keep"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        doc.choose(0, Side::B);
        assert_eq!(output(&doc), lines(&["mine", "keep"]));
    }

    #[test]
    fn whitespace_conflict_is_flagged_and_globally_resolvable() {
        let mut doc = merge3(&["value;"], &[" value;"], &["  value;"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert_eq!(doc.whitespace_conflicts(), 1);
        assert!(doc.groups[0].whitespace_conflict);

        doc.choose_global(Side::B, GlobalScope::UnsolvedWhitespaceConflicts);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&[" value;"]));
        assert_eq!(doc.whitespace_conflicts(), 0);
    }

    #[test]
    fn real_conflict_not_resolved_by_whitespace_scope() {
        let mut doc = merge3(&["base"], &["local"], &["remote"]);
        doc.choose_global(Side::C, GlobalScope::UnsolvedWhitespaceConflicts);
        assert_eq!(doc.unsolved_conflicts(), 1);
        doc.choose_global(Side::C, GlobalScope::UnsolvedConflicts);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["remote"]));
    }

    #[test]
    fn global_choose_all_overrides_deltas() {
        let mut doc = merge3(&["a", "b", "c"], &["a1", "b", "c"], &["a", "b", "c1"]);
        doc.choose_global(Side::A, GlobalScope::AllGroups);
        assert_eq!(output(&doc), lines(&["a", "b", "c"]));
    }

    #[test]
    fn deltas_to_conflicts_and_reset() {
        let mut doc = merge3(&["a", "keep"], &["b", "keep"], &["a", "keep"]);
        assert_eq!(doc.unsolved_conflicts(), 0);
        doc.set_deltas_to_conflicts();
        assert_eq!(doc.unsolved_conflicts(), 1);
        doc.reset_auto();
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["b", "keep"]));
    }

    #[test]
    fn two_file_merge_marks_every_difference_as_conflict() {
        let mut doc = merge2(&["same", "old"], &["same", "new"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert_eq!(doc.groups[0].kind, GroupKind::Stable);
        doc.choose(1, Side::B);
        assert_eq!(output(&doc), lines(&["same", "new"]));
        // Choosing C is ignored for two-file merges.
        doc.set_chosen(1, &[Side::C]);
        assert_eq!(doc.groups[1].chosen, vec![Side::B]);
    }

    #[test]
    fn two_file_whitespace_conflict_scope() {
        let mut doc = merge2(&["value;"], &[" value;"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert!(doc.groups[0].whitespace_conflict);
        doc.choose_global(Side::B, GlobalScope::UnsolvedWhitespaceConflicts);
        assert_eq!(output(&doc), lines(&[" value;"]));
    }

    #[test]
    fn regex_auto_merge_resolves_matching_conflicts() {
        let mut doc = merge3(&["$Id: a $"], &["$Id: b $"], &["$Id: c $"]);
        assert_eq!(doc.unsolved_conflicts(), 1);
        let count = doc.apply_regex_auto_merge(r"\$Id: .* \$").unwrap();
        assert_eq!(count, 1);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["$Id: c $"]));

        // Non-matching pattern leaves the conflict untouched.
        let mut doc = merge3(&["base"], &["local"], &["remote"]);
        let count = doc.apply_regex_auto_merge(r"$^").unwrap();
        assert_eq!(count, 0);
        assert_eq!(doc.unsolved_conflicts(), 1);

        // Invalid pattern reports an error.
        assert!(doc.apply_regex_auto_merge("(").is_err());
    }

    #[test]
    fn regex_auto_merge_two_file_picks_b() {
        let mut doc = merge2(&["$Rev: 1 $"], &["$Rev: 2 $"]);
        let count = doc.apply_regex_auto_merge(r"\$Rev: \d+ \$").unwrap();
        assert_eq!(count, 1);
        assert_eq!(output(&doc), lines(&["$Rev: 2 $"]));
    }

    #[test]
    fn regex_auto_merge_splits_multi_row_group() {
        let mut doc = merge3(
            &["baseA", "baseB"],
            &["$Id: b $", "baseB"],
            &["$Id: c $", "baseB"],
        );
        // Ensure first row is a conflict; pattern matches only the first row's
        // three versions.
        let count = doc.apply_regex_auto_merge(r"\$Id: .* \$").unwrap();
        assert_eq!(count, 0, "baseA does not match");
        let mut doc = merge3(
            &["$Id: a $", "$file: a $"],
            &["$Id: b $", "$file: b $"],
            &["$Id: c $", "$file: c $"],
        );
        assert_eq!(doc.unsolved_conflicts(), 1);
        let count = doc.apply_regex_auto_merge(r".*").unwrap();
        assert_eq!(count, 2);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(output(&doc), lines(&["$Id: c $", "$file: c $"]));
    }

    #[test]
    fn editing_output_lines() {
        let mut doc = merge3(&["a", "b"], &["A", "b"], &["a", "b"]);
        assert_eq!(output(&doc), lines(&["A", "b"]));
        let group = doc
            .groups
            .iter()
            .position(|g| g.kind == GroupKind::Delta)
            .unwrap();
        assert!(doc.edit_line(group, 0, "edited"));
        assert!(doc.has_edits());
        assert_eq!(output(&doc), lines(&["edited", "b"]));

        // Multi-line edit splits into multiple output lines.
        assert!(doc.edit_line(group, 0, "one\ntwo"));
        assert_eq!(output(&doc), lines(&["one", "two", "b"]));

        // Conflict placeholders cannot be edited.
        let mut doc = merge3(&["x"], &["y"], &["z"]);
        assert!(!doc.edit_line(0, 0, "nope"));
        assert_eq!(doc.unsolved_conflicts(), 1);
    }

    #[test]
    fn render_text_applies_line_endings() {
        let doc = merge3(&["a"], &["A"], &["a"]);
        assert_eq!(doc.render_text(LineEnding::CrLf, true).unwrap(), "A\r\n");
        assert_eq!(doc.render_text(LineEnding::Lf, false).unwrap(), "A");
        let mut conflict = merge3(&["x"], &["y"], &["z"]);
        assert_eq!(conflict.render_text(LineEnding::Lf, true), Err(1));
        // Resolve to get output back.
        conflict.choose(0, Side::A);
        assert_eq!(conflict.render_text(LineEnding::Lf, true).unwrap(), "x\n");
    }

    #[test]
    fn manual_anchor_changes_merge_result() {
        // Without anchors the two changed blocks pair index-wise; with an
        // anchor we can force different row pairing.
        let a = lines(&["start", "x", "end"]);
        let b = lines(&["start", "y", "z", "end"]);
        let c = lines(&["start", "x", "end"]);
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        let doc = MergeDoc::new(a.clone(), b.clone(), Some(c.clone()), rows);
        assert_eq!(doc.unsolved_conflicts(), 0);

        let anchors = vec![AlignAnchor {
            a: 1..2,
            b: 1..2,
            c: Some(1..2),
        }];
        let doc = build_merge(&a, &b, Some(&c), &DiffOptions::default(), &anchors).unwrap();
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert!(doc.rows.iter().any(|r| r.a == Some(1) && r.b == Some(1)));
        assert!(!doc.rows.iter().any(|r| r.a == Some(1) && r.b == Some(2)));
        assert_eq!(output(&doc), lines(&["start", "y", "z", "end"]));
    }
}

#[cfg(test)]
mod s2_tests {
    use super::*;
    use crate::align::align_three;

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn merge3_opts(a: &[&str], b: &[&str], c: &[&str], opts: &DiffOptions) -> MergeDoc {
        let (a, b, c) = (lines(a), lines(b), lines(c));
        let rows = align_three(&a, &b, &c, opts);
        MergeDoc::new(a, b, Some(c), rows)
    }

    #[test]
    fn line_insert_delete_and_set_operations() {
        let opts = DiffOptions::default();
        let mut doc = merge3_opts(&["base"], &["local"], &["remote"], &opts);
        assert_eq!(doc.unsolved_conflicts(), 1);
        // Unresolved conflict placeholder rejects line edits and insertion.
        assert!(!doc.set_line_text(0, 0, "x"));
        assert!(!doc.insert_line(0, 0, "x"));
        assert!(!doc.delete_line(0, 0));

        doc.choose(0, Side::B);
        assert!(doc.set_line_text(0, 0, "custom"));
        assert_eq!(doc.line_text(&doc.groups[0].lines[0]), "custom");
        assert!(doc.groups[0].lines[0].edited);

        assert!(doc.insert_line(0, 1, "inserted"));
        assert_eq!(doc.output_lines().unwrap(), vec!["custom", "inserted"]);
        let inserted = &doc.groups[0].lines[1];
        assert!(inserted.edited);
        assert_eq!(inserted.source, None);

        assert!(doc.delete_line(0, 1));
        assert_eq!(doc.output_lines().unwrap(), vec!["custom"]);
        assert!(doc.delete_line(0, 0));
        assert!(doc.groups[0].lines.is_empty());
        assert_eq!(doc.output_lines().unwrap(), Vec::<String>::new());
        assert!(doc.has_manual_changes());
    }

    #[test]
    fn split_and_join_merge_groups() {
        let opts = DiffOptions::default();
        // One delta group spanning three rows.
        let mut doc = merge3_opts(&["a", "b", "c"], &["A", "B", "C"], &["a", "b", "c"], &opts);
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.output_lines().unwrap(), vec!["A", "B", "C"]);
        assert!(doc.split_at_row_bounds(1, 1) >= 2);
        assert_eq!(doc.groups.len(), 3);
        assert_eq!(doc.output_lines().unwrap(), vec!["A", "B", "C"]);
        assert!(doc.has_manual_changes());
        doc.reset_auto();
        assert_eq!(doc.groups.len(), 1);
        assert!(!doc.has_manual_changes());

        // Splitting an unresolved conflict group creates one conflict group per part.
        let mut doc = merge3_opts(&["a", "b"], &["x", "y"], &["z", "w"], &opts);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert_eq!(doc.split_at_row_bounds(1, 1), 1);
        assert_eq!(doc.groups.len(), 2);
        assert_eq!(doc.unsolved_conflicts(), 2);
        doc.reset_auto();
        assert_eq!(doc.unsolved_conflicts(), 1);

        // Join multiple groups into one unresolved conflict with a placeholder.
        let mut doc = merge3_opts(
            &["a", "keep", "b"],
            &["A", "keep", "B"],
            &["a", "keep", "b"],
            &opts,
        );
        assert_eq!(doc.groups.len(), 3);
        assert!(doc.join_groups(0, 2));
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert!(doc.output_lines().is_err());
        assert!(doc.has_manual_changes());
        doc.reset_auto();
        assert_eq!(doc.groups.len(), 3);
        assert_eq!(doc.output_lines().unwrap(), vec!["A", "keep", "B"]);

        // Join inside a single group is a no-op.
        assert!(!doc.join_groups(0, 0));

        // Splitting preserves user edits and deletions in delta/stable groups.
        let mut edited = merge3_opts(&["a", "b", "c"], &["A", "B", "C"], &["a", "b", "c"], &opts);
        assert!(edited.set_line_text(0, 0, "edited"));
        assert!(edited.delete_line(0, 2));
        assert!(edited.split_at_row_bounds(1, 1) >= 2);
        assert_eq!(edited.output_lines().unwrap(), vec!["edited", "B"]);
        assert!(edited.groups[0].lines[0].edited);

        let mut stable = merge3_opts(&["a", "b"], &["a", "b"], &["a", "b"], &opts);
        assert_eq!(stable.groups.len(), 1);
        assert!(stable.set_line_text(0, 0, "kept edit"));
        assert_eq!(stable.split_at_row_bounds(1, 1), 1);
        assert_eq!(stable.groups.len(), 2);
        assert_eq!(stable.output_lines().unwrap(), vec!["kept edit", "b"]);
        let mut emptied = merge3_opts(&["a", "b"], &["a", "b"], &["a", "b"], &opts);
        assert!(emptied.delete_line(0, 0));
        assert_eq!(emptied.split_at_row_bounds(1, 1), 1);
        assert_eq!(emptied.output_lines().unwrap(), vec!["b"]);
    }

    #[test]
    fn manual_changes_detected_and_reset() {
        let opts = DiffOptions::default();
        let mut doc = merge3_opts(&["base"], &["local"], &["remote"], &opts);
        assert!(!doc.has_manual_changes());
        doc.choose(0, Side::B);
        assert!(doc.has_manual_changes());
        doc.reset_auto();
        assert!(!doc.has_manual_changes());

        let mut doc = merge3_opts(&["base"], &["local"], &["base"], &opts);
        assert!(!doc.has_manual_changes());
        assert!(doc.edit_line(0, 0, "edited"));
        assert!(doc.has_manual_changes());
        doc.reset_auto();
        assert!(!doc.has_manual_changes());

        // Choosing the already auto-selected side keeps the auto result.
        let mut doc = merge3_opts(
            &["same", "base", "tail"],
            &["same", "local", "tail"],
            &["same", "base", "tail"],
            &opts,
        );
        let delta_group = doc
            .groups
            .iter()
            .position(|g| g.kind == GroupKind::Delta)
            .unwrap();
        doc.set_chosen(delta_group, &[Side::B]);
        assert!(!doc.has_manual_changes());

        let mut doc = merge3_opts(&["x"], &["x"], &["x"], &opts);
        doc.set_deltas_to_conflicts();
        assert!(!doc.has_manual_changes(), "no deltas to convert");
    }

    #[test]
    fn comment_only_conflicts_are_whitespace_classified() {
        let opts = DiffOptions {
            ignore_comments: true,
            ..DiffOptions::default()
        };
        let mut doc = merge3_opts(
            &["int x; // base"],
            &["int x; // local"],
            &["int x; // remote"],
            &opts,
        );
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert_eq!(doc.whitespace_conflicts(), 1);
        doc.choose_global(Side::C, GlobalScope::UnsolvedWhitespaceConflicts);
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert_eq!(doc.output_lines().unwrap(), vec!["int x; // remote"]);
    }

    #[test]
    fn number_and_case_only_differences_are_whitespace_classified() {
        let opts = DiffOptions {
            ignore_numbers: true,
            ignore_case: true,
            ..DiffOptions::default()
        };
        let doc = merge3_opts(&["Value = 1;"], &["value = 2;"], &["VALUE = 3;"], &opts);
        assert_eq!(doc.unsolved_conflicts(), 1);
        assert_eq!(doc.whitespace_conflicts(), 1);
    }

    #[test]
    fn comment_ignored_delta_auto_selects_changed_side() {
        let opts = DiffOptions {
            ignore_comments: true,
            ..DiffOptions::default()
        };
        let doc = merge3_opts(
            &["int x; // base"],
            &["int x; // local"],
            &["int x; // base"],
            &opts,
        );
        assert_eq!(doc.unsolved_conflicts(), 0);
        assert!(doc.groups.iter().any(|g| g.kind == GroupKind::Delta));
        assert_eq!(doc.output_lines().unwrap(), vec!["int x; // local"]);
    }
}
