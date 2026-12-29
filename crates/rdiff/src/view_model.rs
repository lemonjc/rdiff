//! Render-ready projections of the core engine state (no GPUI dependency).

use std::ops::Range;

use rdiff_core::{AlignRow, FineDiff, GroupKind, MergeDoc, Side, changed_ranges};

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

impl OverviewMode {
    pub fn label(self) -> &'static str {
        match self {
            OverviewMode::Normal => "标准",
            OverviewMode::Ab => "A↔B",
            OverviewMode::Ac => "A↔C",
            OverviewMode::Bc => "B↔C",
        }
    }
}

impl InputModel {
    pub fn build(rows: &[AlignRow], three_way: bool, merge: bool, doc: Option<&MergeDoc>) -> Self {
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
        InputModel {
            rows: rows.to_vec(),
            merge,
            changed,
            conflict,
            whitespace_only,
            row_group,
            groups,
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
    pub fn build(doc: &MergeDoc) -> Self {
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
                        "«合并冲突»".to_owned()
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
