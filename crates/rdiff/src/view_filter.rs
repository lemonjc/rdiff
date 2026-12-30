//! Display-row filtering for "show all" vs "differences only" views.
//!
//! The full alignment model is never mutated: `RowViewState` maps display rows
//! to model rows so merge groups, selections and document operations can keep
//! using model-row indices.

use std::ops::Range;

use crate::view_model::InputModel;

pub const DEFAULT_CONTEXT_LINES: usize = 3;
pub const MAX_CONTEXT_LINES: usize = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffDisplayMode {
    #[default]
    All,
    ChangesOnly,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowViewState {
    /// Display row -> model row.
    pub visible_rows: Vec<usize>,
    /// Model row -> display row (if currently visible).
    pub model_to_display: Vec<Option<usize>>,
    /// Effective difference blocks in model-row coordinates after ignoring
    /// minor rows. In merge mode separate Split/Join groups stay separate.
    pub delta_blocks: Vec<Range<usize>>,
    /// Per model row: whether the row is a significant difference.
    pub significant: Vec<bool>,
    /// Hidden model-row intervals in changes-only mode, in order.
    pub hidden_gaps: Vec<Range<usize>>,
}

impl RowViewState {
    pub fn build(
        model: &InputModel,
        mode: DiffDisplayMode,
        context_lines: usize,
        ignore_minor: bool,
    ) -> Self {
        Self::build_with_expanded(model, mode, context_lines, ignore_minor, &[])
    }

    pub fn build_with_expanded(
        model: &InputModel,
        mode: DiffDisplayMode,
        context_lines: usize,
        ignore_minor: bool,
        expanded: &[Range<usize>],
    ) -> Self {
        let row_count = model.rows.len();
        let mut significant = vec![false; row_count];
        for (row, slot) in significant.iter_mut().enumerate().take(row_count) {
            let conflict = model.conflict.get(row).copied().unwrap_or(false);
            let minor = ignore_minor
                && model.whitespace_only.get(row).copied().unwrap_or(false)
                && !conflict;
            *slot = ((model.changed.get(row).copied().unwrap_or(false) || conflict) && !minor)
                || conflict;
        }

        let mut delta_blocks = Vec::new();
        for block in &model.delta_blocks {
            let start = block.start.min(row_count);
            let end = block.end.min(row_count);
            if start >= end {
                continue;
            }
            if !ignore_minor {
                delta_blocks.push(start..end);
                continue;
            }
            let first = (start..end).find(|&row| significant[row]);
            let last = (start..end).rev().find(|&row| significant[row]);
            if let (Some(first), Some(last)) = (first, last) {
                delta_blocks.push(first..last + 1);
            }
        }

        let intervals: Vec<Range<usize>> = if mode == DiffDisplayMode::All {
            std::iter::once(0..row_count).collect()
        } else {
            let context = context_lines.min(MAX_CONTEXT_LINES);
            let mut intervals: Vec<Range<usize>> = Vec::new();
            for block in &delta_blocks {
                let start = block.start.saturating_sub(context);
                let end = block.end.saturating_add(context).min(row_count);
                if start < end {
                    intervals.push(start..end);
                }
            }
            for range in expanded {
                let start = range.start.min(row_count);
                let end = range.end.min(row_count);
                if start < end {
                    intervals.push(start..end);
                }
            }
            intervals.sort_unstable_by_key(|range| range.start);
            let mut merged: Vec<Range<usize>> = Vec::new();
            for range in intervals {
                if let Some(last) = merged.last_mut()
                    && range.start <= last.end
                {
                    last.end = last.end.max(range.end);
                } else {
                    merged.push(range);
                }
            }
            merged
        };
        let hidden_gaps: Vec<Range<usize>> = if mode == DiffDisplayMode::All {
            Vec::new()
        } else {
            let mut gaps = Vec::new();
            let mut cursor = 0usize;
            for range in &intervals {
                if cursor < range.start {
                    gaps.push(cursor..range.start);
                }
                cursor = cursor.max(range.end);
            }
            if cursor < row_count {
                gaps.push(cursor..row_count);
            }
            gaps
        };
        let visible_rows: Vec<usize> = intervals.into_iter().flatten().collect();
        let mut model_to_display = vec![None; row_count];
        for (display_row, &model_row) in visible_rows.iter().enumerate() {
            if let Some(slot) = model_to_display.get_mut(model_row) {
                *slot = Some(display_row);
            }
        }
        Self {
            visible_rows,
            model_to_display,
            delta_blocks,
            significant,
            hidden_gaps,
        }
    }

    pub fn display_of(&self, model_row: usize) -> Option<usize> {
        self.model_to_display.get(model_row).copied().flatten()
    }

    pub fn model_row(&self, display_row: usize) -> Option<usize> {
        self.visible_rows.get(display_row).copied()
    }

    pub fn has_visible_rows(&self) -> bool {
        !self.visible_rows.is_empty()
    }

    pub fn significant_count(&self) -> usize {
        self.significant.iter().filter(|&&row| row).count()
    }

    /// Clamp a model row to the nearest visible row, preferring `row` itself,
    /// then rows below it, then rows above it.
    pub fn nearest_visible_row(&self, model_row: usize) -> Option<usize> {
        if self.visible_rows.is_empty() {
            return None;
        }
        let row = model_row.min(self.model_to_display.len().saturating_sub(1));
        if self.model_to_display.get(row).copied().flatten().is_some() {
            return Some(row);
        }
        if let Some(next) = (row..self.model_to_display.len())
            .find(|&candidate| self.model_to_display[candidate].is_some())
        {
            return Some(next);
        }
        self.model_to_display
            .iter()
            .enumerate()
            .take(row)
            .rev()
            .find_map(|(candidate, slot)| slot.is_some().then_some(candidate))
    }

    /// Visible model rows inside `start..end` in display order.
    pub fn visible_rows_in(&self, start: usize, end: usize) -> impl Iterator<Item = usize> + '_ {
        self.visible_rows
            .iter()
            .copied()
            .filter(move |&row| row >= start && row < end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rdiff_core::AlignRow;

    fn make_model(
        rows: usize,
        changed: Vec<bool>,
        conflict: Vec<bool>,
        whitespace_only: Vec<bool>,
        delta_blocks: Vec<Range<usize>>,
    ) -> InputModel {
        InputModel {
            rows: vec![AlignRow::default(); rows],
            merge: false,
            changed,
            conflict,
            whitespace_only,
            row_group: vec![usize::MAX; rows],
            groups: Vec::new(),
            delta_blocks,
            row_kinds: Vec::new(),
            row_branches: Vec::new(),
            moved_partner: Vec::new(),
        }
    }

    #[test]
    fn all_mode_keeps_every_row_and_all_blocks() {
        let model = make_model(
            8,
            vec![false, true, true, false, false, true, true, false],
            vec![false; 8],
            vec![false; 8],
            vec![1..3, 5..7],
        );
        let view = RowViewState::build(&model, DiffDisplayMode::All, 3, false);
        assert_eq!(view.visible_rows, (0..8).collect::<Vec<_>>());
        assert_eq!(view.model_to_display, (0..8).map(Some).collect::<Vec<_>>());
        assert_eq!(view.delta_blocks, vec![1..3, 5..7]);
        assert_eq!(view.significant_count(), 4);
    }

    #[test]
    fn changes_only_adds_context_and_merges_overlapping_intervals() {
        let model = make_model(
            10,
            vec![
                false, true, false, false, false, false, true, false, false, false,
            ],
            vec![false; 10],
            vec![false; 10],
            vec![1..2, 6..7],
        );
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 3, false);
        // 1..2 with context 3 => 0..5, 6..7 with context 3 => 3..10, merged 0..10.
        assert_eq!(view.visible_rows, (0..10).collect::<Vec<_>>());

        let model2 = make_model(
            15,
            vec![
                false, true, false, false, false, false, true, false, false, false, false, false,
                false, false, false,
            ],
            vec![false; 15],
            vec![false; 15],
            vec![1..2, 6..7],
        );
        let view2 = RowViewState::build(&model2, DiffDisplayMode::ChangesOnly, 1, false);
        assert_eq!(view2.visible_rows, vec![0, 1, 2, 5, 6, 7]);
        assert_eq!(view2.display_of(1), Some(1));
        assert_eq!(view2.display_of(4), None);
        assert_eq!(view2.model_row(3), Some(5));
        assert_eq!(view2.hidden_gaps, vec![3..5, 8..15]);
        let expanded_range = 3..5;
        let expanded = RowViewState::build_with_expanded(
            &model2,
            DiffDisplayMode::ChangesOnly,
            1,
            false,
            std::slice::from_ref(&expanded_range),
        );
        assert_eq!(expanded.visible_rows, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(expanded.hidden_gaps, vec![8..15]);
    }

    #[test]
    fn context_zero_shows_only_changed_rows_and_clamps_file_edges() {
        let model = make_model(
            6,
            vec![true, false, false, true, false, false],
            vec![false; 6],
            vec![false; 6],
            vec![0..1, 3..4],
        );
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 0, false);
        assert_eq!(view.visible_rows, vec![0, 3]);
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 2, false);
        assert_eq!(view.visible_rows, vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn ignore_minor_removes_minor_rows_but_keeps_conflicts() {
        let model = make_model(
            6,
            vec![true, true, true, false, true, false],
            vec![false, false, true, false, false, false],
            vec![true, true, false, false, true, false],
            vec![0..3, 4..5],
        );
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 1, true);
        // Row 0 is minor and ignored; row 1 minor ignored; row 2 conflict kept;
        // row 4 minor ignored. Only the conflict block remains.
        assert_eq!(view.delta_blocks, vec![2..3]);
        assert_eq!(
            view.significant,
            vec![false, false, true, false, false, false]
        );
        assert_eq!(view.visible_rows, vec![1, 2, 3]);
        assert_eq!(view.significant_count(), 1);
    }

    #[test]
    fn changes_only_without_differences_is_empty() {
        let model = make_model(
            4,
            vec![false; 4],
            vec![false; 4],
            vec![false; 4],
            Vec::new(),
        );
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 3, false);
        assert!(view.visible_rows.is_empty());
        assert_eq!(view.nearest_visible_row(2), None);
        assert_eq!(view.visible_rows_in(0, 4).count(), 0);
    }

    #[test]
    fn nearest_visible_prefers_self_then_below_then_above() {
        let model = make_model(
            6,
            vec![false, true, false, false, true, false],
            vec![false; 6],
            vec![false; 6],
            vec![1..2, 4..5],
        );
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 0, false);
        assert_eq!(view.visible_rows, vec![1, 4]);
        assert_eq!(view.nearest_visible_row(1), Some(1));
        assert_eq!(view.nearest_visible_row(2), Some(4));
        assert_eq!(view.nearest_visible_row(5), Some(4));
        assert_eq!(view.nearest_visible_row(0), Some(1));
        assert_eq!(view.visible_rows_in(0, 4).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn split_merge_groups_stay_separate_blocks() {
        let mut model = make_model(
            5,
            vec![false, true, true, true, false],
            vec![false; 5],
            vec![false; 5],
            vec![1..2, 2..3, 3..4],
        );
        model.merge = true;
        let view = RowViewState::build(&model, DiffDisplayMode::ChangesOnly, 0, false);
        assert_eq!(view.delta_blocks, vec![1..2, 2..3, 3..4]);
        assert_eq!(view.visible_rows, vec![1, 2, 3]);
    }
}
