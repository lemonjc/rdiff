//! Multi-pane find: collect character-range hits across A/B/C inputs and the
//! merge output, skipping unresolved conflict placeholder rows.

use rdiff_core::AlignRow;

use crate::view_model::{OutputModel, row_line};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTarget {
    Input(usize),
    Output,
}

/// Character ranges per input/output line.
pub type LineMatchRanges = Vec<(usize, usize)>;
/// Per-row matches for one input side.
pub type SideRowMatches = Vec<LineMatchRanges>;
/// Per-row matches for the merge output.
pub type OutputRowMatches = Vec<LineMatchRanges>;
/// Per-side highlight maps.
pub type SideMatches = [SideRowMatches; 3];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    /// Alignment row to select when jumping to this hit (for output hits the
    /// row is the start row of the owning merge group).
    pub input_row: usize,
    pub output_row: Option<usize>,
    pub target: SearchTarget,
    /// Character range (start, end) inside the target line/output row.
    pub char_range: (usize, usize),
}

/// Non-overlapping character ranges of `needle` inside `line`.
pub fn find_ranges(line: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() {
        return Vec::new();
    }
    let fold = |c: char| {
        if case_sensitive {
            c
        } else {
            c.to_lowercase().next().unwrap_or(c)
        }
    };
    let hay: Vec<char> = line.chars().collect();
    let want: Vec<char> = needle.chars().map(fold).collect();
    if want.is_empty() || want.len() > hay.len() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + want.len() <= hay.len() {
        let matched = hay[i..i + want.len()]
            .iter()
            .zip(want.iter())
            .all(|(h, w)| fold(*h) == *w);
        if matched {
            out.push((i, i + want.len()));
            i += want.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Collect all hits across present input sides and (optionally) the merge
/// output. Order is deterministic: input hits by aligned row then side, then
/// output hits, merged by aligned row.
pub fn find_all(
    pattern: &str,
    case_sensitive: bool,
    side_lines: &[Vec<String>; 3],
    side_count: usize,
    rows: &[AlignRow],
    output: Option<&OutputModel>,
) -> Vec<SearchHit> {
    if pattern.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for (row_idx, row) in rows.iter().enumerate() {
        for (side, lines) in side_lines.iter().enumerate().take(side_count.min(3)) {
            if let Some(line_idx) = row_line(row, side)
                && let Some(line) = lines.get(line_idx)
            {
                for char_range in find_ranges(line, pattern, case_sensitive) {
                    hits.push(SearchHit {
                        input_row: row_idx,
                        output_row: None,
                        target: SearchTarget::Input(side),
                        char_range,
                    });
                }
            }
        }
    }
    if let Some(model) = output {
        for (out_row, row_view) in model.rows.iter().enumerate() {
            // Skip unresolved conflict placeholders.
            if row_view.placeholder {
                continue;
            }
            let input_row = model
                .groups
                .get(row_view.group)
                .map(|group| group.rows.start)
                .unwrap_or(0);
            for char_range in find_ranges(&row_view.text, pattern, case_sensitive) {
                hits.push(SearchHit {
                    input_row,
                    output_row: Some(out_row),
                    target: SearchTarget::Output,
                    char_range,
                });
            }
        }
    }
    hits.sort_by_key(|hit| {
        let rank = match hit.target {
            SearchTarget::Input(side) => side,
            SearchTarget::Output => 3,
        };
        (
            hit.input_row,
            rank,
            hit.output_row.unwrap_or(0),
            hit.char_range.0,
            hit.char_range.1,
        )
    });
    hits
}

/// Build per-input-row and per-output-row char-range highlight maps.
pub fn collect_highlights(
    hits: &[SearchHit],
    input_rows: usize,
    output_rows: usize,
) -> (SideMatches, OutputRowMatches) {
    let mut sides: SideMatches = [
        vec![Vec::new(); input_rows],
        vec![Vec::new(); input_rows],
        vec![Vec::new(); input_rows],
    ];
    let mut output: OutputRowMatches = vec![Vec::new(); output_rows];
    for hit in hits {
        match hit.target {
            SearchTarget::Input(side) if side < 3 => {
                if let Some(row) = sides[side].get_mut(hit.input_row) {
                    row.push(hit.char_range);
                }
            }
            SearchTarget::Output => {
                if let Some(out_row) = hit.output_row
                    && let Some(row) = output.get_mut(out_row)
                {
                    row.push(hit.char_range);
                }
            }
            _ => {}
        }
    }
    (sides, output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_model::OutputModel;
    use rdiff_core::{DiffOptions, MergeDoc, align_rows};

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn find_ranges_respects_case_and_finds_non_overlapping_matches() {
        assert_eq!(
            find_ranges("Hello hello HELLO", "hello", true),
            vec![(6, 11)]
        );
        assert_eq!(
            find_ranges("Hello hello HELLO", "hello", false),
            vec![(0, 5), (6, 11), (12, 17)]
        );
        assert_eq!(find_ranges("aaaa", "aa", true), vec![(0, 2), (2, 4)]);
        assert_eq!(find_ranges("abc", "", true), Vec::new());
        assert_eq!(find_ranges("abc", "abcd", true), Vec::new());
        // Unicode: character indices, not byte offsets.
        assert_eq!(
            find_ranges("中文abc中文", "中文", true),
            vec![(0, 2), (5, 7)]
        );
        assert_eq!(find_ranges("ÄBC äbc", "äbc", false), vec![(0, 3), (4, 7)]);
    }

    #[test]
    fn find_all_searches_inputs_and_output_skipping_conflict_placeholders() {
        let a = lines(&["alpha keep", "base"]);
        let b = lines(&["alpha changed", "alpha local"]);
        let c = lines(&["alpha keep", "remote base"]);
        let rows = align_rows(&a, &b, Some(&c), &DiffOptions::default(), &[]).unwrap();
        let doc = MergeDoc::new(a.clone(), b.clone(), Some(c.clone()), rows.clone());
        let output = OutputModel::build(&doc);
        let side_lines = [a, b, c];

        // Merge conflict on row 1 -> output row is a placeholder and skipped.
        let hits = find_all("alpha", false, &side_lines, 3, &rows, Some(&output));
        let before_output: Vec<_> = hits
            .iter()
            .filter(|hit| hit.target == SearchTarget::Output)
            .collect();
        assert_eq!(before_output.len(), 1, "placeholder row 1 is skipped");
        assert_eq!(before_output[0].input_row, 0);
        let a_hits = hits
            .iter()
            .filter(|hit| hit.target == SearchTarget::Input(0))
            .count();
        let b_hits = hits
            .iter()
            .filter(|hit| hit.target == SearchTarget::Input(1))
            .count();
        assert_eq!(a_hits, 1);
        assert_eq!(b_hits, 2);
        assert_eq!(
            hits.len(),
            5,
            "4 input hits + output row 0; placeholder skipped"
        );

        // Resolve the conflict to B so both output rows carry text and are searched.
        let mut doc = doc;
        doc.choose(1, rdiff_core::Side::B);
        let output = OutputModel::build(&doc);
        let hits = find_all("alpha", false, &side_lines, 3, &rows, Some(&output));
        let output_hits: Vec<_> = hits
            .iter()
            .filter(|hit| hit.target == SearchTarget::Output)
            .collect();
        assert_eq!(output_hits.len(), 2);
        for hit in &output_hits {
            let out_row = hit.output_row.unwrap();
            assert!(output.rows[out_row].text.contains("alpha"));
            assert_eq!(
                hit.input_row,
                output.groups[hit_row_group(&output, out_row)].rows.start
            );
        }
        // Side count limits searched inputs (2 inputs -> no C hits).
        let two = find_all("alpha", false, &side_lines, 2, &rows, None);
        assert!(two.iter().all(|hit| match hit.target {
            SearchTarget::Input(side) => side < 2,
            SearchTarget::Output => false,
        }));

        let (side_hl, output_hl) = collect_highlights(&hits, rows.len(), output.rows.len());
        let total: usize = side_hl.iter().flatten().map(Vec::len).sum::<usize>()
            + output_hl.iter().map(Vec::len).sum::<usize>();
        assert_eq!(total, hits.len());
    }

    fn hit_row_group(output: &OutputModel, out_row: usize) -> usize {
        output.rows[out_row].group
    }
}
