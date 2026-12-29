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
    /// Index into `MergeDoc::groups[group].lines`; `None` for placeholders.
    pub line: Option<usize>,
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
            if group.lines.is_empty() {
                let unresolved = group.is_unresolved_conflict();
                let text = if unresolved {
                    "«合并冲突»"
                } else {
                    "«无输出行（已删除）»"
                };
                rows.push(OutputRowView {
                    group: gi,
                    line: None,
                    text: text.to_owned(),
                    source: None,
                    conflict: unresolved,
                    edited: false,
                    placeholder: true,
                });
            } else {
                for (li, line) in group.lines.iter().enumerate() {
                    let conflict = line.conflict;
                    rows.push(OutputRowView {
                        group: gi,
                        line: if conflict { None } else { Some(li) },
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

    pub fn group_last_row(&self, group: usize) -> usize {
        self.group_rows
            .get(group)
            .map(|r| r.end.saturating_sub(1))
            .unwrap_or(0)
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
        assert_eq!(model.rows[1].line, Some(0));
    }

    #[test]
    fn output_model_conflict_placeholder_then_resolved() {
        let mut doc = doc3(&["base"], &["local"], &["remote"]);
        let model = OutputModel::build(&doc);
        assert_eq!(model.unsolved, 1);
        assert_eq!(model.rows.len(), 1);
        assert!(model.rows[0].conflict);
        assert!(model.rows[0].placeholder);
        assert_eq!(model.rows[0].line, None);

        doc.choose(0, Side::C);
        let model = OutputModel::build(&doc);
        assert_eq!(model.unsolved, 0);
        assert_eq!(model.solved, 1);
        assert_eq!(model.rows[0].text, "remote");
        assert_eq!(model.rows[0].source, Some(Side::C));
        assert_eq!(model.rows[0].line, Some(0));
    }

    #[test]
    fn output_model_removed_delta_placeholder() {
        let doc = doc3(&["gone", "keep"], &["keep"], &["keep"]);
        let model = OutputModel::build(&doc);
        // Row for "gone" is a delta group with no output lines -> placeholder.
        assert_eq!(model.rows.len(), 2);
        assert!(model.rows[0].placeholder);
        assert_eq!(model.rows[1].text, "keep");
    }
}
