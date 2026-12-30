//! Render-ready projections of the core engine state (no GPUI dependency).

use std::collections::{HashMap, VecDeque};
use std::ops::Range;

use rdiff_core::{
    AlignRow, FineDiff, GroupKind, MergeDoc, Side, changed_boundaries, changed_ranges,
    fine_diff_words,
};

use crate::settings::FineDiffMode;

/// Line index of `side` (0=A, 1=B, 2=C) at an alignment row.
pub fn row_line(row: &AlignRow, side: usize) -> Option<usize> {
    match side {
        0 => row.a,
        1 => row.b,
        2 => row.c,
        _ => None,
    }
}

/// Character ranges to highlight inside a source line for the given side.
pub fn highlight_ranges(row: &AlignRow, side: usize) -> Vec<(usize, usize)> {
    fn push(out: &mut Vec<(usize, usize)>, diff: &Option<FineDiff>, left: bool) {
        if let Some(diff) = diff {
            let (l, r) = changed_ranges(diff);
            out.extend(if left { l } else { r });
        }
    }
    let mut out = Vec::new();
    match side {
        0 => {
            push(&mut out, &row.fine_ab, true);
            push(&mut out, &row.fine_ac, true);
        }
        1 => {
            push(&mut out, &row.fine_ab, false);
            push(&mut out, &row.fine_bc, true);
        }
        2 => {
            push(&mut out, &row.fine_bc, false);
            push(&mut out, &row.fine_ac, false);
        }
        _ => {}
    }
    out.sort_unstable();
    out
}

/// Fine-diff ranges and zero-width markers for a pane side under the selected
/// granularity mode. Word mode uses source line text when available.
pub fn highlight_for(
    row: &AlignRow,
    side: usize,
    mode: FineDiffMode,
    lines: Option<&[&[String]; 3]>,
) -> (Vec<(usize, usize)>, Vec<usize>) {
    if mode == FineDiffMode::Off {
        return (Vec::new(), Vec::new());
    }
    if mode == FineDiffMode::Characters {
        return (highlight_ranges(row, side), highlight_markers(row, side));
    }
    let Some(lines) = lines else {
        return (highlight_ranges(row, side), highlight_markers(row, side));
    };
    let mut ranges = Vec::new();
    let mut markers = Vec::new();
    let mut add_pair = |left_line: Option<usize>,
                        right_line: Option<usize>,
                        left_text: usize,
                        right_text: usize,
                        take_left: bool| {
        let (Some(li), Some(ri)) = (left_line, right_line) else {
            return;
        };
        let (Some(a), Some(b)) = (
            lines
                .get(left_text)
                .and_then(|side_lines| side_lines.get(li)),
            lines
                .get(right_text)
                .and_then(|side_lines| side_lines.get(ri)),
        ) else {
            return;
        };
        let Some(diff) = fine_diff_words(a, b) else {
            return;
        };
        let (ra, rb) = changed_ranges(&diff);
        let (ma, mb) = changed_boundaries(&diff);
        if take_left {
            ranges.extend(ra);
            markers.extend(ma);
        } else {
            ranges.extend(rb);
            markers.extend(mb);
        }
    };
    match side {
        0 => {
            add_pair(row.a, row.b, 0, 1, true);
            add_pair(row.a, row.c, 0, 2, true);
        }
        1 => {
            add_pair(row.a, row.b, 0, 1, false);
            add_pair(row.b, row.c, 1, 2, true);
        }
        2 => {
            add_pair(row.b, row.c, 1, 2, false);
            add_pair(row.a, row.c, 0, 2, false);
        }
        _ => {}
    }
    ranges.sort_unstable();
    markers.sort_unstable();
    markers.dedup();
    (ranges, markers)
}

/// Zero-width fine-diff boundary markers for one pane side (pure insertions on
/// the left line, pure deletions on the right line), sorted and deduplicated.
pub fn highlight_markers(row: &AlignRow, side: usize) -> Vec<usize> {
    fn push(out: &mut Vec<usize>, diff: &Option<FineDiff>, left: bool) {
        if let Some(diff) = diff {
            let (l, r) = changed_boundaries(diff);
            out.extend(if left { l } else { r });
        }
    }
    let mut out = Vec::new();
    match side {
        0 => {
            push(&mut out, &row.fine_ab, true);
            push(&mut out, &row.fine_ac, true);
        }
        1 => {
            push(&mut out, &row.fine_ab, false);
            push(&mut out, &row.fine_bc, true);
        }
        2 => {
            push(&mut out, &row.fine_bc, false);
            push(&mut out, &row.fine_ac, false);
        }
        _ => {}
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Metadata about one merge group, shared by the input and output models.
#[derive(Clone, Debug)]
pub struct GroupMeta {
    pub rows: Range<usize>,
    pub kind: GroupKind,
    pub chosen: Vec<Side>,
}

impl GroupMeta {
    pub fn is_unresolved_conflict(&self) -> bool {
        self.kind == GroupKind::Conflict && self.chosen.is_empty()
    }
}

/// Visual classification of an aligned row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowDiffKind {
    Unchanged,
    Added,
    Removed,
    Modified,
    Moved,
    Whitespace,
}

/// Which non-base input(s) changed in a three-way row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowBranch {
    /// Local (B) differs from base.
    B,
    /// Remote (C) differs from base.
    C,
    /// Both changed identically (or both deleted/added identically).
    BothEqual,
    /// Both changed differently: conflict or three-way unequal.
    BothConflict,
}

/// Projection of the aligned input panes.
pub struct InputModel {
    pub rows: Vec<AlignRow>,
    pub merge: bool,
    /// Per row: whether the row differs across the inputs.
    pub changed: Vec<bool>,
    /// Per row: whether the row belongs to an unresolved conflict group.
    pub conflict: Vec<bool>,
    /// Per row: the row differs only in whitespace / ignored aspects.
    pub whitespace_only: Vec<bool>,
    /// Per row: merge group index (merge mode only; `usize::MAX` otherwise).
    pub row_group: Vec<usize>,
    pub groups: Vec<GroupMeta>,
    /// Contiguous diff blocks (hunks) used by delta navigation and counting.
    /// In merge mode these are the non-stable merge groups so Split/Join is
    /// respected; otherwise contiguous changed/conflict rows are grouped.
    pub delta_blocks: Vec<Range<usize>>,
    /// Per-row semantic classification used for diff backgrounds and legends.
    pub row_kinds: Vec<RowDiffKind>,
    /// Per-row branch attribution in three-way mode (None for unchanged/two-way).
    pub row_branches: Vec<Option<RowBranch>>,
    /// Per-row counterpart alignment row for exact moved-block pairs.
    pub moved_partner: Vec<Option<usize>>,
}

/// Overview mark mode: normal (changes + conflicts), or pairwise diffs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverviewMode {
    #[default]
    Normal,
    Ab,
    Ac,
    Bc,
}

impl InputModel {
    #[cfg(test)]
    pub fn build(rows: &[AlignRow], three_way: bool, merge: bool, doc: Option<&MergeDoc>) -> Self {
        Self::build_with_lines(rows, three_way, merge, doc, None)
    }

    pub fn build_with_lines(
        rows: &[AlignRow],
        three_way: bool,
        merge: bool,
        doc: Option<&MergeDoc>,
        lines: Option<&[&[String]; 3]>,
    ) -> Self {
        let changed: Vec<bool> = rows.iter().map(|row| row_changed(row, three_way)).collect();
        let whitespace_only: Vec<bool> = rows
            .iter()
            .map(|row| row_whitespace_only(row, three_way))
            .collect();
        let mut conflict = vec![false; rows.len()];
        let mut row_group = vec![usize::MAX; rows.len()];
        let mut groups = Vec::new();
        if merge && let Some(doc) = doc {
            for (gi, group) in doc.groups.iter().enumerate() {
                let unresolved = group.kind == GroupKind::Conflict && group.chosen.is_empty();
                for row in group.rows.clone() {
                    if row < row_group.len() {
                        row_group[row] = gi;
                        if unresolved {
                            conflict[row] = true;
                        }
                    }
                }
                groups.push(GroupMeta {
                    rows: group.rows.clone(),
                    kind: group.kind,
                    chosen: group.chosen.clone(),
                });
            }
        }
        let _ = three_way;
        let delta_blocks = if merge && !groups.is_empty() {
            groups
                .iter()
                .filter(|group| group.kind != GroupKind::Stable)
                .map(|group| group.rows.clone())
                .collect()
        } else {
            let mut blocks = Vec::new();
            let mut start: Option<usize> = None;
            for row in 0..rows.len() {
                if changed[row] || conflict[row] {
                    start.get_or_insert(row);
                } else if let Some(block_start) = start.take() {
                    blocks.push(block_start..row);
                }
            }
            if let Some(block_start) = start {
                blocks.push(block_start..rows.len());
            }
            blocks
        };
        let (row_kinds, moved_partner) =
            classify_row_kinds(rows, three_way, &changed, &whitespace_only, lines);
        let row_branches = if three_way {
            rows.iter()
                .map(|row| row_branch(row, true))
                .collect::<Vec<_>>()
        } else {
            vec![None; rows.len()]
        };
        InputModel {
            rows: rows.to_vec(),
            merge,
            changed,
            conflict,
            whitespace_only,
            row_group,
            groups,
            delta_blocks,
            row_kinds,
            row_branches,
            moved_partner,
        }
    }

    pub fn group_of_row(&self, row: usize) -> Option<usize> {
        self.row_group
            .get(row)
            .copied()
            .filter(|&gi| gi != usize::MAX)
    }

    pub fn is_unresolved_conflict_row(&self, row: usize) -> bool {
        self.group_of_row(row)
            .and_then(|gi| self.groups.get(gi))
            .is_some_and(|g| g.is_unresolved_conflict())
    }

    /// Pairwise overview marks for A↔B/A↔C/B↔C (or the normal mode).
    pub fn overview_marks_for(&self, mode: OverviewMode) -> Vec<(usize, u8)> {
        if mode == OverviewMode::Normal {
            return self.overview_marks();
        }
        let mut marks = Vec::new();
        for (row, aligned) in self.rows.iter().enumerate() {
            let differs = match mode {
                OverviewMode::Ab => {
                    aligned.a.is_some() != aligned.b.is_some() || aligned.fine_ab.is_some()
                }
                OverviewMode::Ac => {
                    aligned.a.is_some() != aligned.c.is_some() || aligned.fine_ac.is_some()
                }
                OverviewMode::Bc => {
                    aligned.b.is_some() != aligned.c.is_some() || aligned.fine_bc.is_some()
                }
                OverviewMode::Normal => false,
            };
            if differs {
                let kind = if self.is_unresolved_conflict_row(row) {
                    2
                } else {
                    1
                };
                marks.push((row, kind));
            }
        }
        marks
    }

    /// Marks for the overview bar: (row, kind) where 2 = conflict, 1 = change.
    pub fn overview_marks(&self) -> Vec<(usize, u8)> {
        let mut marks = Vec::new();
        for (row, changed) in self.changed.iter().enumerate() {
            if self.is_unresolved_conflict_row(row) {
                marks.push((row, 2));
            } else if *changed {
                marks.push((row, 1));
            }
        }
        marks
    }
}

fn classify_row_kinds(
    rows: &[AlignRow],
    three_way: bool,
    changed: &[bool],
    whitespace_only: &[bool],
    lines: Option<&[&[String]; 3]>,
) -> (Vec<RowDiffKind>, Vec<Option<usize>>) {
    let mut kinds: Vec<RowDiffKind> = rows
        .iter()
        .enumerate()
        .map(|(row_idx, row)| {
            if !changed[row_idx] {
                return RowDiffKind::Unchanged;
            }
            if whitespace_only[row_idx] {
                return RowDiffKind::Whitespace;
            }
            let has_a = row.a.is_some();
            let has_b = row.b.is_some();
            let has_c = row.c.is_some();
            if three_way {
                if !has_a && (has_b || has_c) {
                    RowDiffKind::Added
                } else if has_a && !(has_b && has_c) {
                    RowDiffKind::Removed
                } else if has_a && has_b && has_c {
                    RowDiffKind::Modified
                } else {
                    RowDiffKind::Unchanged
                }
            } else {
                match (has_a, has_b) {
                    (true, false) => RowDiffKind::Removed,
                    (false, true) => RowDiffKind::Added,
                    (true, true) => RowDiffKind::Modified,
                    (false, false) => RowDiffKind::Unchanged,
                }
            }
        })
        .collect();
    let mut partners = vec![None; rows.len()];
    if let Some(lines) = lines {
        let branches: &[usize] = if three_way { &[1, 2] } else { &[1] };
        for &branch in branches {
            mark_moved_blocks(rows, lines, branch, &mut kinds, &mut partners);
        }
    }
    (kinds, partners)
}

fn row_branch(row: &AlignRow, three_way: bool) -> Option<RowBranch> {
    if !three_way {
        return None;
    }
    use rdiff_core::MergeClass;
    match rdiff_core::classify_row(row, true).class {
        MergeClass::NoChange => None,
        MergeClass::BChanged | MergeClass::BDeleted | MergeClass::BAdded => Some(RowBranch::B),
        MergeClass::CChanged | MergeClass::CDeleted | MergeClass::CAdded => Some(RowBranch::C),
        MergeClass::BCChangedEqual | MergeClass::BCAddedEqual | MergeClass::BCDeleted => {
            Some(RowBranch::BothEqual)
        }
        MergeClass::BCChangedConflict
        | MergeClass::BChangedCDeleted
        | MergeClass::CChangedBDeleted
        | MergeClass::BCAdded => Some(RowBranch::BothConflict),
    }
}

fn mark_moved_blocks(
    rows: &[AlignRow],
    lines: &[&[String]; 3],
    branch: usize,
    kinds: &mut [RowDiffKind],
    partners: &mut [Option<usize>],
) {
    let source_runs = collect_move_runs(rows, lines, 0, |row| {
        row.a.is_some() && row_line(row, branch).is_none()
    });
    if source_runs.is_empty() {
        return;
    }
    let dest_runs = collect_move_runs(rows, lines, branch, |row| {
        row.a.is_none() && row_line(row, branch).is_some()
    });
    if dest_runs.is_empty() {
        return;
    }
    let mut destinations: HashMap<Vec<&str>, VecDeque<Range<usize>>> = HashMap::new();
    for (range, content) in dest_runs {
        destinations.entry(content).or_default().push_back(range);
    }
    for (source_range, content) in source_runs {
        let Some(queue) = destinations.get_mut(&content) else {
            continue;
        };
        let Some(destination_range) = queue.pop_front() else {
            continue;
        };
        let source_start = source_range.start;
        let dest_start = destination_range.start;
        for row in source_range.clone() {
            if let Some(kind) = kinds.get_mut(row) {
                *kind = RowDiffKind::Moved;
            }
        }
        for row in destination_range.clone() {
            if let Some(kind) = kinds.get_mut(row) {
                *kind = RowDiffKind::Moved;
            }
        }
        for (offset, row) in source_range.enumerate() {
            if let Some(entry) = partners.get_mut(row)
                && entry.is_none()
            {
                *entry = Some(dest_start + offset);
            }
        }
        for (offset, row) in destination_range.enumerate() {
            if let Some(entry) = partners.get_mut(row)
                && entry.is_none()
            {
                *entry = Some(source_start + offset);
            }
        }
    }
}

fn collect_move_runs<'a>(
    rows: &[AlignRow],
    lines: &'a [&'a [String]; 3],
    content_side: usize,
    predicate: impl Fn(&AlignRow) -> bool,
) -> Vec<(Range<usize>, Vec<&'a str>)> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    let mut content: Vec<&'a str> = Vec::new();
    for (row_idx, row) in rows.iter().enumerate() {
        let line = if predicate(row) {
            row_line(row, content_side)
                .and_then(|idx| lines.get(content_side)?.get(idx))
                .map(String::as_str)
        } else {
            None
        };
        if let Some(line) = line {
            start.get_or_insert(row_idx);
            content.push(line);
        } else if let Some(run_start) = start.take() {
            runs.push((run_start..row_idx, std::mem::take(&mut content)));
        }
    }
    if let Some(run_start) = start {
        runs.push((run_start..rows.len(), content));
    }
    runs
}

fn row_whitespace_only(row: &AlignRow, three_way: bool) -> bool {
    if three_way {
        if row.a.is_none() || row.b.is_none() || row.c.is_none() {
            return false;
        }
        (row.fine_ab.is_some() || row.fine_bc.is_some() || row.fine_ac.is_some())
            && row.eq_ab
            && row.eq_ac
            && row.eq_bc
    } else {
        row.a.is_some() && row.b.is_some() && row.fine_ab.is_some() && row.eq_ab
    }
}

fn row_changed(row: &AlignRow, three_way: bool) -> bool {
    if three_way {
        if row.a.is_none() || row.b.is_none() || row.c.is_none() {
            return true;
        }
    } else if row.a.is_none() || row.b.is_none() {
        return true;
    }
    row.fine_ab.is_some() || row.fine_bc.is_some() || row.fine_ac.is_some()
}

/// Character position inside one input pane: aligned row + character offset
/// (not a byte offset) in that side's source line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputPos {
    pub row: usize,
    pub col: usize,
}

/// Character-level selection inside one input pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputTextSelection {
    pub side: usize,
    pub anchor: InputPos,
    pub focus: InputPos,
}

impl InputTextSelection {
    /// Selection endpoints ordered start <= end.
    pub fn bounds(&self) -> (InputPos, InputPos) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }
}

#[cfg(test)]
fn char_slice(line: &str, start: usize, end: usize) -> String {
    if start >= end {
        return String::new();
    }
    line.chars().skip(start).take(end - start).collect()
}

/// Plain text covered by `selection` on its side. Filler rows (aligned rows
/// where that side has no source line) are skipped so remaining real lines
/// stay separated by exactly one newline.
#[cfg(test)]
pub fn input_selection_text(
    rows: &[AlignRow],
    lines: &[Vec<String>; 3],
    selection: &InputTextSelection,
) -> String {
    let side = selection.side;
    if side >= 3 || rows.is_empty() {
        return String::new();
    }
    let Some(side_lines) = lines.get(side) else {
        return String::new();
    };
    let (start, end) = selection.bounds();
    let last_row = rows.len() - 1;
    let start_row = start.row.min(last_row);
    let end_row = end.row.min(last_row);
    if start_row > end_row {
        return String::new();
    }
    let mut parts = Vec::new();
    for (row, aligned) in rows.iter().enumerate().take(end_row + 1).skip(start_row) {
        let Some(line_idx) = row_line(aligned, side) else {
            continue;
        };
        let Some(line) = side_lines.get(line_idx) else {
            continue;
        };
        let line_chars = line.chars().count();
        let begin = if row == start_row {
            start.col.min(line_chars)
        } else {
            0
        };
        let finish = if row == end_row {
            end.col.min(line_chars)
        } else {
            line_chars
        };
        parts.push(char_slice(line, begin.min(finish), finish));
    }
    parts.join("\n")
}

/// Plain text of aligned rows `[start, end)` on one side, without role labels.
#[cfg(test)]
pub fn input_rows_text(
    rows: &[AlignRow],
    lines: &[Vec<String>; 3],
    side: usize,
    start: usize,
    end: usize,
) -> String {
    if side >= 3 || rows.is_empty() {
        return String::new();
    }
    let Some(side_lines) = lines.get(side) else {
        return String::new();
    };
    let mut parts = Vec::new();
    for aligned in rows
        .iter()
        .take(end.min(rows.len()))
        .skip(start.min(rows.len()))
    {
        if let Some(line_idx) = row_line(aligned, side)
            && let Some(line) = side_lines.get(line_idx)
        {
            parts.push(line.as_str());
        }
    }
    parts.join("\n")
}

/// One visible row of the merge output pane.
#[derive(Clone, Debug)]
pub struct OutputRowView {
    pub group: usize,
    pub text: String,
    pub source: Option<Side>,
    pub conflict: bool,
    pub edited: bool,
    pub placeholder: bool,
}

/// Projection of the merge output pane.
pub struct OutputModel {
    pub rows: Vec<OutputRowView>,
    pub group_rows: Vec<Range<usize>>,
    pub groups: Vec<GroupMeta>,
    pub unsolved: usize,
    pub solved: usize,
    pub whitespace_conflicts: usize,
}

impl OutputModel {
    #[cfg(test)]
    pub fn build(doc: &MergeDoc) -> Self {
        Self::build_with_placeholder(doc, "«合并冲突»")
    }

    /// Build with a localized placeholder text for unresolved conflicts.
    pub fn build_with_placeholder(doc: &MergeDoc, placeholder: &str) -> Self {
        let mut rows = Vec::new();
        let mut group_rows = Vec::new();
        let mut groups = Vec::new();
        for (gi, group) in doc.groups.iter().enumerate() {
            let start = rows.len();
            groups.push(GroupMeta {
                rows: group.rows.clone(),
                kind: group.kind,
                chosen: group.chosen.clone(),
            });
            // Empty groups (all editable lines deleted) contribute no visible
            // rows; unresolved conflicts always keep their placeholder line.
            for line in &group.lines {
                let conflict = line.conflict;
                rows.push(OutputRowView {
                    group: gi,
                    text: if conflict {
                        placeholder.to_owned()
                    } else {
                        doc.line_text(line).to_owned()
                    },
                    source: line.source,
                    conflict,
                    edited: line.edited,
                    placeholder: conflict,
                });
            }
            group_rows.push(start..rows.len());
        }
        OutputModel {
            unsolved: doc.unsolved_conflicts(),
            solved: doc.solved_conflicts(),
            whitespace_conflicts: doc.whitespace_conflicts(),
            rows,
            group_rows,
            groups,
        }
    }

    pub fn group_first_row(&self, group: usize) -> usize {
        self.group_rows.get(group).map(|r| r.start).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rdiff_core::{DiffOptions, align_rows};

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn doc3(a: &[&str], b: &[&str], c: &[&str]) -> MergeDoc {
        let (a, b, c) = (lines(a), lines(b), lines(c));
        let rows = align_rows(&a, &b, Some(&c), &DiffOptions::default(), &[]).unwrap();
        MergeDoc::new(a, b, Some(c), rows)
    }

    #[test]
    fn fine_markers_merge_pair_boundaries_and_dedup() {
        let row = AlignRow {
            a: Some(0),
            b: Some(0),
            c: Some(0),
            fine_ab: rdiff_core::fine_diff("hello world", "hello brave world"),
            fine_ac: rdiff_core::fine_diff("hello world", "hello"),
            fine_bc: None,
            ..Default::default()
        };
        assert_eq!(highlight_markers(&row, 0), vec![6]);
        assert!(highlight_markers(&row, 1).is_empty());
        assert_eq!(highlight_markers(&row, 2), vec![5]);

        let delete_row = AlignRow {
            a: Some(0),
            b: Some(0),
            fine_ab: rdiff_core::fine_diff("hello brave world", "hello world"),
            ..Default::default()
        };
        assert_eq!(highlight_markers(&delete_row, 1), vec![6]);
        assert!(highlight_markers(&delete_row, 0).is_empty());
    }

    #[test]
    fn highlight_for_respects_word_and_off_modes() {
        let a = lines(&["let x = 1;"]);
        let b = lines(&["let brave x = 1;"]);
        let row = AlignRow {
            a: Some(0),
            b: Some(0),
            fine_ab: rdiff_core::fine_diff(&a[0], &b[0]),
            ..Default::default()
        };
        let refs = [a.as_slice(), b.as_slice(), &[]];
        let (ranges, markers) = highlight_for(&row, 1, FineDiffMode::Words, Some(&refs));
        assert_eq!(ranges, vec![(4, 10)]);
        assert!(markers.is_empty());
        let (_, markers) = highlight_for(&row, 0, FineDiffMode::Words, Some(&refs));
        assert_eq!(markers, vec![4]);
        let (ranges, _) = highlight_for(&row, 1, FineDiffMode::Characters, Some(&refs));
        assert_eq!(ranges, vec![(4, 10)]);
        let (ranges, markers) = highlight_for(&row, 1, FineDiffMode::Off, Some(&refs));
        assert!(ranges.is_empty());
        assert!(markers.is_empty());
    }

    #[test]
    fn input_model_flags_changed_and_conflict_rows() {
        let doc = doc3(
            &["same", "base", "tail"],
            &["same", "local", "tail"],
            &["same", "remote", "tail"],
        );
        let model = InputModel::build(&doc.rows, true, true, Some(&doc));
        assert_eq!(model.changed, vec![false, true, false]);
        assert_eq!(model.conflict, vec![false, true, false]);
        assert_eq!(model.whitespace_only, vec![false, false, false]);
        assert!(model.is_unresolved_conflict_row(1));
        assert_eq!(model.group_of_row(1), Some(1));
        assert_eq!(model.groups.len(), 3);
        assert_eq!(model.overview_marks(), vec![(1, 2)]);
    }

    #[test]
    fn delta_blocks_group_contiguous_changed_rows_in_diff_mode() {
        let a = lines(&["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"]);
        let b = lines(&["r0", "R1", "R2", "R3", "r4", "r5", "R6", "R7"]);
        let rows = align_rows(&a, &b, None, &DiffOptions::default(), &[]).unwrap();
        let model = InputModel::build(&rows, false, false, None);
        assert_eq!(model.delta_blocks, vec![1..4, 6..8]);
    }

    #[test]
    fn delta_blocks_follow_merge_groups_and_split_join() {
        let base = ["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"];
        let local = ["r0", "R1", "R2", "R3", "r4", "r5", "R6", "R7"];
        let doc = doc3(&base, &local, &base);
        let model = InputModel::build(&doc.rows, true, true, Some(&doc));
        assert_eq!(model.delta_blocks, vec![1..4, 6..8]);

        let mut split = doc3(&base, &local, &base);
        split.split_at_row_bounds(2, 2);
        let split_model = InputModel::build(&split.rows, true, true, Some(&split));
        assert_eq!(split_model.delta_blocks, vec![1..2, 2..3, 3..4, 6..8]);

        let mut joined = doc3(&base, &local, &base);
        assert!(joined.join_groups(1, 7));
        let joined_model = InputModel::build(&joined.rows, true, true, Some(&joined));
        assert_eq!(joined_model.delta_blocks, vec![1..8]);
    }

    #[test]
    fn row_kinds_classify_two_way_diff() {
        let a = lines(&["same", "gone", "old", "ws ", "tail"]);
        let b = lines(&["same", "new", "ws", "tail", "added"]);
        let rows = vec![
            AlignRow {
                a: Some(0),
                b: Some(0),
                ..Default::default()
            },
            AlignRow {
                a: Some(1),
                ..Default::default()
            },
            AlignRow {
                a: Some(2),
                b: Some(1),
                fine_ab: Some(Vec::new()),
                ..Default::default()
            },
            AlignRow {
                a: Some(3),
                b: Some(2),
                eq_ab: true,
                fine_ab: Some(Vec::new()),
                ..Default::default()
            },
            AlignRow {
                a: Some(4),
                b: Some(3),
                eq_ab: true,
                ..Default::default()
            },
            AlignRow {
                b: Some(4),
                ..Default::default()
            },
        ];
        let refs = [a.as_slice(), b.as_slice(), &[]];
        let model = InputModel::build_with_lines(&rows, false, false, None, Some(&refs));
        assert_eq!(
            model.row_kinds,
            vec![
                RowDiffKind::Unchanged,
                RowDiffKind::Removed,
                RowDiffKind::Modified,
                RowDiffKind::Whitespace,
                RowDiffKind::Unchanged,
                RowDiffKind::Added,
            ]
        );
    }

    #[test]
    fn row_kinds_pair_exact_moved_blocks_but_not_modified_blocks() {
        let a = lines(&["h0", "moved1", "moved2", "h1", "keep"]);
        let b = lines(&["h0", "h1", "keep", "moved1", "moved2"]);
        let mut rows = vec![
            AlignRow {
                a: Some(0),
                b: Some(0),
                ..Default::default()
            },
            AlignRow {
                a: Some(1),
                ..Default::default()
            },
            AlignRow {
                a: Some(2),
                ..Default::default()
            },
            AlignRow {
                a: Some(3),
                b: Some(1),
                ..Default::default()
            },
            AlignRow {
                a: Some(4),
                b: Some(2),
                ..Default::default()
            },
            AlignRow {
                b: Some(3),
                ..Default::default()
            },
            AlignRow {
                b: Some(4),
                ..Default::default()
            },
        ];
        let refs = [a.as_slice(), b.as_slice(), &[]];
        let model = InputModel::build_with_lines(&rows, false, false, None, Some(&refs));
        assert_eq!(
            model.row_kinds,
            vec![
                RowDiffKind::Unchanged,
                RowDiffKind::Moved,
                RowDiffKind::Moved,
                RowDiffKind::Unchanged,
                RowDiffKind::Unchanged,
                RowDiffKind::Moved,
                RowDiffKind::Moved,
            ]
        );
        assert_eq!(
            model.moved_partner,
            vec![None, Some(5), Some(6), None, None, Some(1), Some(2)]
        );
        // A single changed line means this is an add/remove, not a move.
        rows[6].b = Some(4);
        let modified_b = lines(&["h0", "h1", "keep", "moved1", "movedX"]);
        let refs = [a.as_slice(), modified_b.as_slice(), &[]];
        let model = InputModel::build_with_lines(&rows, false, false, None, Some(&refs));
        assert_eq!(model.row_kinds[1], RowDiffKind::Removed);
        assert_eq!(model.row_kinds[2], RowDiffKind::Removed);
        assert_eq!(model.row_kinds[5], RowDiffKind::Added);
        assert_eq!(model.row_kinds[6], RowDiffKind::Added);
        assert!(model.moved_partner.iter().all(Option::is_none));
    }

    #[test]
    fn row_branches_identify_b_c_equal_and_conflict() {
        let doc = doc3(
            &["keep", "b-base", "c-base", "shared", "conflict", "tail"],
            &["keep", "b-local", "c-base", "same", "local-c", "tail"],
            &["keep", "b-base", "c-remote", "same", "remote-c", "tail"],
        );
        let model = InputModel::build(&doc.rows, true, true, Some(&doc));
        assert_eq!(
            model.row_branches,
            vec![
                None,
                Some(RowBranch::B),
                Some(RowBranch::C),
                Some(RowBranch::BothEqual),
                Some(RowBranch::BothConflict),
                None,
            ]
        );
    }

    #[test]
    fn row_kinds_three_way_and_branch_moves() {
        let base = lines(&["h", "m1", "m2", "x"]);
        let local = lines(&["h", "x", "m1", "m2"]);
        let remote = lines(&["h", "m1", "m2", "x"]);
        let rows = vec![
            AlignRow {
                a: Some(0),
                b: Some(0),
                c: Some(0),
                ..Default::default()
            },
            AlignRow {
                a: Some(1),
                c: Some(1),
                ..Default::default()
            },
            AlignRow {
                a: Some(2),
                c: Some(2),
                ..Default::default()
            },
            AlignRow {
                a: Some(3),
                b: Some(1),
                c: Some(3),
                ..Default::default()
            },
            AlignRow {
                b: Some(2),
                ..Default::default()
            },
            AlignRow {
                b: Some(3),
                ..Default::default()
            },
        ];
        let refs = [base.as_slice(), local.as_slice(), remote.as_slice()];
        let model = InputModel::build_with_lines(&rows, true, true, None, Some(&refs));
        assert_eq!(
            model.row_kinds,
            vec![
                RowDiffKind::Unchanged,
                RowDiffKind::Moved,
                RowDiffKind::Moved,
                RowDiffKind::Unchanged,
                RowDiffKind::Moved,
                RowDiffKind::Moved,
            ]
        );
        assert_eq!(model.moved_partner[1], Some(4));
        assert_eq!(model.moved_partner[2], Some(5));
        assert_eq!(model.moved_partner[4], Some(1));
        assert_eq!(model.moved_partner[5], Some(2));
        assert_eq!(model.row_branches[1], Some(RowBranch::B));
        assert_eq!(model.row_branches[4], Some(RowBranch::B));
    }

    #[test]
    fn whitespace_only_rows_are_flagged() {
        let doc = doc3(
            &["x = 1;", "tail"],
            &["x  =  1;", "tail"],
            &["x = 1;", "tail"],
        );
        let model = InputModel::build(&doc.rows, true, true, Some(&doc));
        assert_eq!(model.changed, vec![true, false]);
        assert_eq!(model.whitespace_only, vec![true, false]);
        // B-only whitespace change is an auto delta, not an unresolved conflict.
        assert_eq!(model.conflict, vec![false, false]);
    }

    #[test]
    fn output_model_contains_placeholders_and_lines() {
        let doc = doc3(&["a", "b"], &["a1", "b"], &["a", "b"]);
        let model = OutputModel::build(&doc);
        assert_eq!(model.rows.len(), 2);
        assert_eq!(model.rows[0].text, "a1");
        assert_eq!(model.rows[0].source, Some(Side::B));
        assert!(!model.rows[0].placeholder);
        assert_eq!(model.rows[1].text, "b");
        assert_eq!(model.rows[1].group, 1);
    }

    #[test]
    fn output_model_conflict_placeholder_then_resolved() {
        let mut doc = doc3(&["base"], &["local"], &["remote"]);
        let model = OutputModel::build(&doc);
        assert_eq!(model.unsolved, 1);
        assert_eq!(model.rows.len(), 1);
        assert!(model.rows[0].conflict);
        assert!(model.rows[0].placeholder);
        assert_eq!(model.rows[0].group, 0);

        doc.choose(0, Side::C);
        let model = OutputModel::build(&doc);
        assert_eq!(model.unsolved, 0);
        assert_eq!(model.solved, 1);
        assert_eq!(model.rows[0].text, "remote");
        assert_eq!(model.rows[0].source, Some(Side::C));
        assert_eq!(model.rows[0].group, 0);
    }

    #[test]
    fn output_model_skips_empty_groups() {
        let doc = doc3(&["gone", "keep"], &["keep"], &["keep"]);
        let model = OutputModel::build(&doc);
        // A deletion delta has no output lines and contributes no visible row.
        assert_eq!(model.rows.len(), 1);
        assert_eq!(model.rows[0].text, "keep");
        assert_eq!(model.rows[0].group, 1);
        assert!(model.group_rows[0].is_empty());
    }

    fn input_rows() -> (Vec<AlignRow>, [Vec<String>; 3]) {
        let rows = vec![
            AlignRow {
                a: Some(0),
                b: Some(0),
                ..Default::default()
            },
            AlignRow {
                a: Some(1),
                ..Default::default()
            },
            AlignRow {
                b: Some(1),
                ..Default::default()
            },
            AlignRow {
                a: Some(2),
                b: Some(2),
                ..Default::default()
            },
        ];
        let lines = [
            lines(&["中文一行", "gone", "tail"]),
            lines(&["中文一行", "", "tail"]),
            Vec::new(),
        ];
        (rows, lines)
    }

    #[test]
    fn input_selection_text_extracts_chars_across_rows_and_filler() {
        let (rows, lines) = input_rows();
        let selection = InputTextSelection {
            side: 0,
            anchor: InputPos { row: 0, col: 2 },
            focus: InputPos { row: 3, col: 2 },
        };
        assert_eq!(
            input_selection_text(&rows, &lines, &selection),
            "一行\ngone\nta"
        );

        // Reversed drag normalizes to the same text.
        let reversed = InputTextSelection {
            anchor: selection.focus,
            focus: selection.anchor,
            ..selection
        };
        assert_eq!(
            input_selection_text(&rows, &lines, &reversed),
            "一行\ngone\nta"
        );

        // B has an empty real line at row 2 and no line at row 1.
        let side_b = InputTextSelection {
            side: 1,
            anchor: InputPos { row: 0, col: 2 },
            focus: InputPos { row: 3, col: 2 },
        };
        assert_eq!(input_selection_text(&rows, &lines, &side_b), "一行\n\nta");

        // Single-row range clamps to the line length.
        let whole = InputTextSelection {
            side: 0,
            anchor: InputPos { row: 0, col: 0 },
            focus: InputPos { row: 0, col: 99 },
        };
        assert_eq!(input_selection_text(&rows, &lines, &whole), "中文一行");
    }

    #[test]
    fn input_rows_text_skips_filler_rows_without_labels() {
        let (rows, lines) = input_rows();
        assert_eq!(input_rows_text(&rows, &lines, 0, 1, 3), "gone");
        assert_eq!(input_rows_text(&rows, &lines, 1, 0, 4), "中文一行\n\ntail");
        assert_eq!(input_rows_text(&rows, &lines, 2, 0, 4), "");
    }

    #[test]
    fn overview_modes_select_pairwise_differences() {
        // Row0: B changed only (AB diff, AC same, BC diff).
        // Row1: C changed only (AB same, AC diff, BC diff).
        // Row2: unchanged.
        // Row3: A/B/C all different (conflict; all pairwise differ).
        let doc = doc3(
            &["base", "same", "tail", "x"],
            &["B", "same", "tail", "y"],
            &["base", "C", "tail", "z"],
        );
        let model = InputModel::build(&doc.rows, true, true, Some(&doc));
        let normal = model.overview_marks_for(OverviewMode::Normal);
        assert!(normal.contains(&(0, 1)));
        assert!(normal.contains(&(1, 1)));
        assert!(normal.contains(&(3, 2)));
        assert!(!normal.iter().any(|(row, _)| *row == 2));

        let ab = model.overview_marks_for(OverviewMode::Ab);
        assert_eq!(ab, vec![(0, 1), (3, 2)]);
        let ac = model.overview_marks_for(OverviewMode::Ac);
        assert_eq!(ac, vec![(1, 1), (3, 2)]);
        let bc = model.overview_marks_for(OverviewMode::Bc);
        assert_eq!(bc, vec![(0, 1), (1, 1), (3, 2)]);
    }
}
