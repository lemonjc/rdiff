use std::ops::Range;

use crate::diff::{DiffStep, PairOp, diff_keys, pairwise_align};
use crate::fine::{FineDiff, fine_diff};
use crate::text::{DiffOptions, is_whitespace_only, line_keys};

/// One row of the aligned view.
#[derive(Clone, Debug, Default)]
pub struct AlignRow {
    pub a: Option<usize>,
    pub b: Option<usize>,
    pub c: Option<usize>,
    /// Equality flags under `DiffOptions` (whitespace / numbers / case /
    /// comments as configured).
    pub eq_ab: bool,
    pub eq_ac: bool,
    pub eq_bc: bool,
    pub white_a: bool,
    pub white_b: bool,
    pub white_c: bool,
    /// Character-level diffs between present, textually different lines.
    pub fine_ab: Option<FineDiff>,
    pub fine_bc: Option<FineDiff>,
    pub fine_ac: Option<FineDiff>,
}

/// Manual alignment anchor: the selected ranges start at the same row.
/// For two-file alignment `c` is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlignAnchor {
    pub a: Range<usize>,
    pub b: Range<usize>,
    pub c: Option<Range<usize>>,
}

/// Align two files.
pub fn align_two(a: &[String], b: &[String], opts: &DiffOptions) -> Vec<AlignRow> {
    let keys_a = line_keys(a, opts);
    let keys_b = line_keys(b, opts);
    let steps = diff_keys(&keys_a, &keys_b);
    let mut rows: Vec<AlignRow> =
        pairwise_align_similar(&steps, &keys_a, &keys_b, opts.smart_line_pairing)
            .into_iter()
            .map(|op| {
                let mut row = AlignRow::default();
                match op {
                    PairOp::Both(i, j) => {
                        row.a = Some(i);
                        row.b = Some(j);
                    }
                    PairOp::LeftOnly(i) => row.a = Some(i),
                    PairOp::RightOnly(j) => row.b = Some(j),
                }
                row
            })
            .collect();
    for row in &mut rows {
        finalize_row(row, a, b, None, &keys_a, &keys_b, None);
    }
    rows
}

/// Align three files.
pub fn align_three(a: &[String], b: &[String], c: &[String], opts: &DiffOptions) -> Vec<AlignRow> {
    align_rows(a, b, Some(c), opts, &[]).expect("no anchors cannot fail")
}

/// Align two or three files, applying manual alignment anchors.
pub fn align_rows(
    a: &[String],
    b: &[String],
    c: Option<&[String]>,
    opts: &DiffOptions,
    anchors: &[AlignAnchor],
) -> Result<Vec<AlignRow>, String> {
    validate_anchors(anchors, a.len(), b.len(), c.map(<[String]>::len))?;

    let keys_a = line_keys(a, opts);
    let keys_b = line_keys(b, opts);
    let keys_c = c.map(|lines| line_keys(lines, opts));

    let mut rows: Vec<AlignRow> = Vec::new();
    let (mut a0, mut b0, mut c0) = (0usize, 0usize, 0usize);
    for anchor in anchors {
        let sa = anchor.a.start;
        let sb = anchor.b.start;
        let sc = anchor.c.as_ref().map(|r| r.start).unwrap_or(0);
        let seg = build_segment(
            &keys_a[a0..sa],
            &keys_b[b0..sb],
            keys_c.as_ref().map(|keys| &keys[c0..sc]),
            opts.smart_line_pairing,
        );
        push_shifted(&mut rows, seg, a0, b0, c0);

        let len_a = anchor.a.len();
        let len_b = anchor.b.len();
        let len_c = anchor.c.as_ref().map(|r| r.len()).unwrap_or(0);
        let count = len_a.max(len_b).max(len_c);
        for k in 0..count {
            let mut row = AlignRow::default();
            if k < len_a {
                row.a = Some(anchor.a.start + k);
            }
            if k < len_b {
                row.b = Some(anchor.b.start + k);
            }
            if k < len_c {
                row.c = Some(anchor.c.as_ref().expect("validated").start + k);
            }
            rows.push(row);
        }

        a0 = anchor.a.end;
        b0 = anchor.b.end;
        c0 = anchor.c.as_ref().map(|r| r.end).unwrap_or(c0);
    }

    let tail = build_segment(
        &keys_a[a0..],
        &keys_b[b0..],
        keys_c.as_ref().map(|keys| &keys[c0..]),
        opts.smart_line_pairing,
    );
    push_shifted(&mut rows, tail, a0, b0, c0);

    for row in &mut rows {
        finalize_row(row, a, b, c, &keys_a, &keys_b, keys_c.as_deref());
    }
    Ok(rows)
}

type RawRow = (Option<usize>, Option<usize>, Option<usize>);

fn pairwise_align_similar(
    steps: &[DiffStep],
    keys_a: &[String],
    keys_b: &[String],
    smart: bool,
) -> Vec<PairOp> {
    if !smart {
        return pairwise_align(steps);
    }
    let mut out = Vec::new();
    let (mut left, mut right) = (0usize, 0usize);
    for step in steps {
        for _ in 0..step.equal {
            out.push(PairOp::Both(left, right));
            left += 1;
            right += 1;
        }
        let removes = step.remove;
        let adds = step.add;
        if removes == 0 || adds == 0 || removes.saturating_mul(adds) > 4096 {
            let paired = removes.min(adds);
            for _ in 0..paired {
                out.push(PairOp::Both(left, right));
                left += 1;
                right += 1;
            }
            for _ in 0..(removes - paired) {
                out.push(PairOp::LeftOnly(left));
                left += 1;
            }
            for _ in 0..(adds - paired) {
                out.push(PairOp::RightOnly(right));
                right += 1;
            }
            continue;
        }
        // Order-preserving similarity alignment (maximum weight monotonic matching).
        let mut dp = vec![0u32; (removes + 1) * (adds + 1)];
        let idx = |i: usize, j: usize| i * (adds + 1) + j;
        for i in 1..=removes {
            for j in 1..=adds {
                let score = line_similarity(&keys_a[left + i - 1], &keys_b[right + j - 1]);
                let diag = dp[idx(i - 1, j - 1)] + score + 1;
                let up = dp[idx(i - 1, j)];
                let left_score = dp[idx(i, j - 1)];
                dp[idx(i, j)] = diag.max(up).max(left_score);
            }
        }
        let mut rev = Vec::new();
        let (mut i, mut j) = (removes, adds);
        while i > 0 || j > 0 {
            if i > 0 && j > 0 {
                let score = line_similarity(&keys_a[left + i - 1], &keys_b[right + j - 1]);
                if dp[idx(i, j)] == dp[idx(i - 1, j - 1)] + score + 1 {
                    rev.push(PairOp::Both(left + i - 1, right + j - 1));
                    i -= 1;
                    j -= 1;
                    continue;
                }
            }
            if i > 0 && (j == 0 || dp[idx(i, j)] == dp[idx(i - 1, j)]) {
                rev.push(PairOp::LeftOnly(left + i - 1));
                i -= 1;
            } else {
                rev.push(PairOp::RightOnly(right + j - 1));
                j -= 1;
            }
        }
        rev.reverse();
        out.extend(rev);
        left += removes;
        right += adds;
    }
    out
}

fn line_similarity(a: &str, b: &str) -> u32 {
    let a: Vec<char> = a.chars().filter(|c| !c.is_whitespace()).collect();
    let b: Vec<char> = b.chars().filter(|c| !c.is_whitespace()).collect();
    if a.is_empty() && b.is_empty() {
        return 100;
    }
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    if a.len() < 2 || b.len() < 2 {
        return if a == b { 100 } else { 0 };
    }
    let mut counts = std::collections::HashMap::new();
    for pair in b.windows(2) {
        *counts.entry((pair[0], pair[1])).or_insert(0usize) += 1;
    }
    let mut overlap = 0usize;
    for pair in a.windows(2) {
        if let Some(count) = counts.get_mut(&(pair[0], pair[1]))
            && *count > 0
        {
            *count -= 1;
            overlap += 1;
        }
    }
    ((200 * overlap) / (a.len() + b.len() - 2)) as u32
}

fn build_segment(
    keys_a: &[String],
    keys_b: &[String],
    keys_c: Option<&[String]>,
    smart_pairing: bool,
) -> Vec<RawRow> {
    if let Some(keys_c) = keys_c {
        core_three(keys_a, keys_b, keys_c)
    } else {
        let steps = diff_keys(keys_a, keys_b);
        pairwise_align_similar(&steps, keys_a, keys_b, smart_pairing)
            .into_iter()
            .map(|op| match op {
                PairOp::Both(i, j) => (Some(i), Some(j), None),
                PairOp::LeftOnly(i) => (Some(i), None, None),
                PairOp::RightOnly(j) => (None, Some(j), None),
            })
            .collect()
    }
}

fn core_three(keys_a: &[String], keys_b: &[String], keys_c: &[String]) -> Vec<RawRow> {
    let ab = pairwise_align(&diff_keys(keys_a, keys_b));
    let ac = pairwise_align(&diff_keys(keys_a, keys_c));

    let mut out: Vec<RawRow> = Vec::new();
    let (mut ib, mut ic) = (0usize, 0usize);
    loop {
        let mut b_gap = Vec::new();
        while ib < ab.len() {
            if let PairOp::RightOnly(j) = ab[ib] {
                b_gap.push(j);
                ib += 1;
            } else {
                break;
            }
        }
        let mut c_gap = Vec::new();
        while ic < ac.len() {
            if let PairOp::RightOnly(k) = ac[ic] {
                c_gap.push(k);
                ic += 1;
            } else {
                break;
            }
        }
        push_gap_rows(&mut out, &b_gap, &c_gap, keys_b, keys_c);

        if ib >= ab.len() || ic >= ac.len() {
            break;
        }
        let (line_a, line_b) = match ab[ib] {
            PairOp::Both(i, j) => (i, Some(j)),
            PairOp::LeftOnly(i) => (i, None),
            PairOp::RightOnly(_) => unreachable!("gap loop stopped at non-insertion"),
        };
        let (line_a2, line_c) = match ac[ic] {
            PairOp::Both(i, k) => (i, Some(k)),
            PairOp::LeftOnly(i) => (i, None),
            PairOp::RightOnly(_) => unreachable!("gap loop stopped at non-insertion"),
        };
        debug_assert_eq!(line_a, line_a2);
        out.push((Some(line_a), line_b, line_c));
        ib += 1;
        ic += 1;
    }
    debug_assert!(ib >= ab.len() && ic >= ac.len());
    out
}

fn push_gap_rows(
    out: &mut Vec<RawRow>,
    b_gap: &[usize],
    c_gap: &[usize],
    keys_b: &[String],
    keys_c: &[String],
) {
    if b_gap.is_empty() && c_gap.is_empty() {
        return;
    }
    let b_lines: Vec<String> = b_gap.iter().map(|&i| keys_b[i].clone()).collect();
    let c_lines: Vec<String> = c_gap.iter().map(|&j| keys_c[j].clone()).collect();
    let steps = diff_keys(&b_lines, &c_lines);
    for op in pairwise_align(&steps) {
        match op {
            PairOp::Both(i, j) => out.push((None, Some(b_gap[i]), Some(c_gap[j]))),
            PairOp::LeftOnly(i) => out.push((None, Some(b_gap[i]), None)),
            PairOp::RightOnly(j) => out.push((None, None, Some(c_gap[j]))),
        }
    }
}

fn push_shifted(
    rows: &mut Vec<AlignRow>,
    raw: Vec<RawRow>,
    off_a: usize,
    off_b: usize,
    off_c: usize,
) {
    for (a, b, c) in raw {
        rows.push(AlignRow {
            a: a.map(|i| i + off_a),
            b: b.map(|i| i + off_b),
            c: c.map(|i| i + off_c),
            ..AlignRow::default()
        });
    }
}

fn finalize_row(
    row: &mut AlignRow,
    a: &[String],
    b: &[String],
    c: Option<&[String]>,
    keys_a: &[String],
    keys_b: &[String],
    keys_c: Option<&[String]>,
) {
    row.eq_ab = match (row.a, row.b) {
        (Some(i), Some(j)) => keys_a[i] == keys_b[j],
        _ => false,
    };
    row.eq_ac = match (row.a, row.c, keys_c) {
        (Some(i), Some(k), Some(keys_c)) => keys_a[i] == keys_c[k],
        _ => false,
    };
    row.eq_bc = match (row.b, row.c, keys_c) {
        (Some(j), Some(k), Some(keys_c)) => keys_b[j] == keys_c[k],
        _ => false,
    };
    row.white_a = row.a.map(|i| is_whitespace_only(&a[i])).unwrap_or(false);
    row.white_b = row.b.map(|j| is_whitespace_only(&b[j])).unwrap_or(false);
    row.white_c = match (row.c, c) {
        (Some(k), Some(c)) => is_whitespace_only(&c[k]),
        _ => false,
    };
    row.fine_ab = match (row.a, row.b) {
        (Some(i), Some(j)) => fine_diff(&a[i], &b[j]),
        _ => None,
    };
    row.fine_bc = match (row.b, row.c, c) {
        (Some(j), Some(k), Some(c)) => fine_diff(&b[j], &c[k]),
        _ => None,
    };
    row.fine_ac = match (row.a, row.c, c) {
        (Some(i), Some(k), Some(c)) => fine_diff(&a[i], &c[k]),
        _ => None,
    };
}

/// Validate anchors: non-empty, in range, ascending and non-overlapping.
pub fn validate_anchors(
    anchors: &[AlignAnchor],
    len_a: usize,
    len_b: usize,
    len_c: Option<usize>,
) -> Result<(), String> {
    let (mut prev_a, mut prev_b, mut prev_c) = (0usize, 0usize, 0usize);
    for (idx, anchor) in anchors.iter().enumerate() {
        let number = idx + 1;
        if anchor.a.is_empty() || anchor.b.is_empty() {
            return Err(format!("手动对齐区间 {number} 的 A/B 范围不能为空"));
        }
        if anchor.a.end > len_a || anchor.b.end > len_b {
            return Err(format!("手动对齐区间 {number} 超出文件行数"));
        }
        if anchor.a.start < prev_a || anchor.b.start < prev_b {
            return Err(format!("手动对齐区间 {number} 必须按行号递增且不重叠"));
        }
        match (len_c, &anchor.c) {
            (Some(n), Some(range)) => {
                if range.is_empty() {
                    return Err(format!("手动对齐区间 {number} 的 C 范围不能为空"));
                }
                if range.end > n {
                    return Err(format!("手动对齐区间 {number} 超出文件行数"));
                }
                if range.start < prev_c {
                    return Err(format!("手动对齐区间 {number} 必须按行号递增且不重叠"));
                }
                prev_c = range.end;
            }
            (Some(_), None) => {
                return Err(format!("三路对齐的手动对齐区间 {number} 需要 C 范围"));
            }
            (None, Some(_)) => {
                return Err(format!("两路对齐的手动对齐区间 {number} 不接受 C 范围"));
            }
            (None, None) => {}
        }
        prev_a = anchor.a.end;
        prev_b = anchor.b.end;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::{Side, classify_row};

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    /// Assert every line of every input appears exactly once and in order.
    fn assert_invariants(rows: &[AlignRow], na: usize, nb: usize, nc: Option<usize>) {
        let mut ia = 0usize;
        let mut ib = 0usize;
        let mut ic = 0usize;
        for row in rows {
            if let Some(a) = row.a {
                assert_eq!(a, ia, "A lines out of order");
                ia += 1;
            }
            if let Some(b) = row.b {
                assert_eq!(b, ib, "B lines out of order");
                ib += 1;
            }
            if let Some(c) = row.c {
                assert_eq!(c, ic, "C lines out of order");
                ic += 1;
            }
        }
        assert_eq!(ia, na);
        assert_eq!(ib, nb);
        if let Some(nc) = nc {
            assert_eq!(ic, nc);
        }
    }

    #[test]
    fn two_file_alignment_pairs_equal_lines() {
        let a = lines(&["same", "old", "tail"]);
        let b = lines(&["same", "new1", "new2", "tail"]);
        let rows = align_two(&a, &b, &DiffOptions::default());
        assert_invariants(&rows, 3, 4, None);
        assert_eq!(
            (rows[0].a, rows[0].b, rows[0].eq_ab),
            (Some(0), Some(0), true)
        );
        assert_eq!((rows[1].a, rows[1].b), (Some(1), Some(1)));
        assert_eq!((rows[2].a, rows[2].b), (None, Some(2)));
        assert_eq!(
            (rows[3].a, rows[3].b, rows[3].eq_ab),
            (Some(2), Some(3), true)
        );
        assert!(rows[1].fine_ab.is_some());
        assert!(rows[2].fine_ab.is_none());
    }

    #[test]
    fn three_file_alignment_aligns_bc_insertions() {
        // Mirrors the shape of KDiff3's simpletest: base has three trailing
        // equal lines, B and C both inserted lines that partially match.
        let a = lines(&["base up", "", ""]);
        let b = lines(&[
            "shared one",
            "only b",
            "shared two",
            "shared  two",
            "base up",
            "",
            "",
        ]);
        let c = lines(&[
            "shared one",
            "shared two",
            "shared   two",
            "base up",
            "",
            "",
        ]);
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        assert_invariants(&rows, 3, 7, Some(6));

        let shape: Vec<(Option<usize>, Option<usize>, Option<usize>)> =
            rows.iter().map(|r| (r.a, r.b, r.c)).collect();
        assert_eq!(
            shape,
            vec![
                (None, Some(0), Some(0)),
                (None, Some(1), None),
                (None, Some(2), Some(1)),
                (None, Some(3), Some(2)),
                (Some(0), Some(4), Some(3)),
                (Some(1), Some(5), Some(4)),
                (Some(2), Some(6), Some(5)),
            ]
        );
        assert!(rows[0].eq_bc);
        assert!(!rows[1].eq_bc);
        assert!(rows[2].eq_bc);
        // Whitespace-only difference is still aligned and flagged equal.
        assert!(rows[3].eq_bc);
        assert!(rows[3].fine_bc.is_some());
    }

    #[test]
    fn three_file_alignment_pairs_changed_lines_across_all_sides() {
        let a = lines(&["foo", "keep"]);
        let b = lines(&["foo2", "keep"]);
        let c = lines(&["bar", "keep"]);
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        assert_invariants(&rows, 2, 2, Some(2));
        assert_eq!(
            (rows[0].a, rows[0].b, rows[0].c),
            (Some(0), Some(0), Some(0))
        );
        assert!(
            rows[0].fine_ab.is_some() && rows[0].fine_bc.is_some() && rows[0].fine_ac.is_some()
        );
        let decision = classify_row(&rows[0], true);
        assert_eq!(decision.class, crate::merge::MergeClass::BCChangedConflict);
        assert!(decision.conflict);
    }

    #[test]
    fn three_file_both_sides_same_replacement() {
        let a = lines(&["old", "anchor"]);
        let b = lines(&["new1", "new2", "anchor"]);
        let c = lines(&["new1", "new2", "anchor"]);
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        assert_invariants(&rows, 2, 3, Some(3));
        assert_eq!(
            (rows[0].a, rows[0].b, rows[0].c),
            (Some(0), Some(0), Some(0))
        );
        assert_eq!((rows[1].a, rows[1].b, rows[1].c), (None, Some(1), Some(1)));
        assert!(rows[1].eq_bc);
        assert_eq!(
            classify_row(&rows[0], true).class,
            crate::merge::MergeClass::BCChangedEqual
        );
        let second = classify_row(&rows[1], true);
        assert_eq!(second.class, crate::merge::MergeClass::BCAddedEqual);
        assert_eq!(second.src, Some(Side::C));
    }

    #[test]
    fn delete_vs_modify_conflict() {
        let a = lines(&["line", "keep"]);
        let b = lines(&["keep"]);
        let c = lines(&["changed", "keep"]);
        let rows = align_three(&a, &b, &c, &DiffOptions::default());
        assert_invariants(&rows, 2, 1, Some(2));
        // Row 0: A and C present, B missing, C changed -> conflict.
        let d0 = classify_row(&rows[0], true);
        assert_eq!(d0.class, crate::merge::MergeClass::CChangedBDeleted);
        assert!(d0.conflict);
        assert_eq!(rows[0].a, Some(0));
        assert_eq!(rows[0].b, None);
        assert_eq!(rows[0].c, Some(0));
    }

    #[test]
    fn manual_anchor_reorders_alignment() {
        // Without anchors, A's "x" pairs with B's "y" and A's "z" pairs with
        // B's "x" in the first change block (index-wise pairing).
        let a = lines(&["a", "x", "z", "tail"]);
        let b = lines(&["a", "y", "x", "tail"]);
        let natural = align_two(&a, &b, &DiffOptions::default());
        assert_invariants(&natural, 4, 4, None);

        // Anchor A[2..3] ("z") to B[1..2] ("y") and A[1..2] ("x") to
        // B[2..3] ("x") is impossible (order); instead anchor A[1..3] (x,z)
        // with B[2..3] (x) plus B[1..2] (y) -> zip x<->x, z<->y, and y before.
        let anchors = vec![AlignAnchor {
            a: 1..3,
            b: 1..3,
            c: None,
        }];
        let anchored = align_rows(&a, &b, None, &DiffOptions::default(), &anchors).unwrap();
        assert_invariants(&anchored, 4, 4, None);
        // The anchored rows force x<->y, z<->x pairing in order.
        let pairs: Vec<(Option<usize>, Option<usize>)> =
            anchored.iter().map(|r| (r.a, r.b)).collect();
        assert!(pairs.contains(&(Some(1), Some(1))));
        assert!(pairs.contains(&(Some(2), Some(2))));
    }

    #[test]
    fn anchor_validation_rejects_overlap_and_bad_ranges() {
        let anchors = vec![
            AlignAnchor {
                a: 0..2,
                b: 0..2,
                c: None,
            },
            AlignAnchor {
                a: 1..3,
                b: 2..4,
                c: None,
            },
        ];
        assert!(validate_anchors(&anchors, 5, 5, None).is_err());
        let empty_anchor = vec![AlignAnchor {
            a: 2..2,
            b: 0..1,
            c: None,
        }];
        assert!(validate_anchors(&empty_anchor, 5, 5, None).is_err());
        let missing_c = vec![AlignAnchor {
            a: 0..1,
            b: 0..1,
            c: None,
        }];
        assert!(validate_anchors(&missing_c, 5, 5, Some(5)).is_err());
    }

    #[test]
    fn smart_pairing_aligns_shifted_similar_lines() {
        let a = vec![
            "let alpha_one = 1;".to_owned(),
            "let alpha_two = 2;".to_owned(),
        ];
        let b = vec![
            "let alpha_one = 10;".to_owned(),
            "let intro = 0;".to_owned(),
            "let alpha_two = 20;".to_owned(),
        ];
        let plain = align_two(&a, &b, &DiffOptions::default());
        assert_eq!(plain[1].a, Some(1));
        assert_eq!(plain[1].b, Some(1));
        let smart = align_two(
            &a,
            &b,
            &DiffOptions {
                smart_line_pairing: true,
                ..Default::default()
            },
        );
        let pairs: Vec<(Option<usize>, Option<usize>)> =
            smart.iter().map(|row| (row.a, row.b)).collect();
        assert_eq!(
            pairs,
            vec![(Some(0), Some(0)), (None, Some(1)), (Some(1), Some(2))]
        );
    }

    #[test]
    fn three_file_alignment_holds_invariants_on_random_inputs() {
        let mut seed = 0x1234_5678_9ABC_DEF0u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let vocab = ["alpha", "beta", "gamma", "delta", "", "  alpha", "beta "];
        let opts = DiffOptions::default();
        for _ in 0..200 {
            let na = next() % 12;
            let nb = next() % 12;
            let nc = next() % 12;
            let mk = |n: usize, next: &mut dyn FnMut() -> usize| -> Vec<String> {
                (0..n)
                    .map(|_| vocab[next() % vocab.len()].to_owned())
                    .collect()
            };
            let a = mk(na, &mut next);
            let b = mk(nb, &mut next);
            let c = mk(nc, &mut next);
            let rows = align_three(&a, &b, &c, &opts);
            assert_invariants(&rows, na, nb, Some(nc));
        }
    }
}
