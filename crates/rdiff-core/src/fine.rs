//! Intra-line (character-level) diff with KDiff3's usefulness heuristic.

use similar::{Algorithm, DiffOp, capture_diff_slices};

/// Minimum run of equal characters for a fine diff to be considered useful.
pub const MIN_USEFUL_EQUAL: usize = 4;
/// Lines longer than this are marked as fully changed instead of diffed.
pub const MAX_FINE_LINE_CHARS: usize = 20_000;

/// Character-level diff step: `equal` equal chars followed by `remove` chars
/// only in the left line and `add` chars only in the right line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FineStep {
    pub equal: usize,
    pub remove: usize,
    pub add: usize,
}

pub type FineDiff = Vec<FineStep>;

/// Changed character ranges `(start, end)` (exclusive end).
pub type CharRanges = Vec<(usize, usize)>;

/// Compute the fine diff of two differing lines. Returns `None` when the lines
/// are exactly equal.
pub fn fine_diff(a: &str, b: &str) -> Option<FineDiff> {
    if a == b {
        return None;
    }
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    Some(fine_diff_chars(&ca, &cb))
}

/// Word-level variant of [`fine_diff`]: identifiers/numbers form word tokens,
/// whitespace runs form tokens, and punctuation is compared per character.
/// The returned steps are still measured in characters.
pub fn fine_diff_words(a: &str, b: &str) -> Option<FineDiff> {
    if a == b {
        return None;
    }
    let ta = word_tokens(a);
    let tb = word_tokens(b);
    let ca: Vec<&str> = ta.iter().map(|(_, _, token)| *token).collect();
    let cb: Vec<&str> = tb.iter().map(|(_, _, token)| *token).collect();
    if ca.len() > MAX_FINE_LINE_CHARS || cb.len() > MAX_FINE_LINE_CHARS {
        return Some(vec![FineStep {
            equal: 0,
            remove: a.chars().count(),
            add: b.chars().count(),
        }]);
    }
    let ops = capture_diff_slices(Algorithm::Myers, &ca, &cb);
    let mut steps: Vec<FineStep> = Vec::new();
    let mut pending_equal = 0usize;
    let mut remove = 0usize;
    let mut add = 0usize;
    let char_sum = |tokens: &[(usize, usize, &str)], range: std::ops::Range<usize>| -> usize {
        tokens[range]
            .iter()
            .map(|(_, _, token)| token.chars().count())
            .sum()
    };
    for op in ops {
        match op {
            DiffOp::Equal { old_index, len, .. } => {
                if remove > 0 || add > 0 {
                    steps.push(FineStep {
                        equal: pending_equal,
                        remove,
                        add,
                    });
                    pending_equal = 0;
                    remove = 0;
                    add = 0;
                }
                pending_equal += char_sum(&ta, old_index..old_index + len);
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => remove += char_sum(&ta, old_index..old_index + old_len),
            DiffOp::Insert {
                new_index, new_len, ..
            } => add += char_sum(&tb, new_index..new_index + new_len),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
                ..
            } => {
                remove += char_sum(&ta, old_index..old_index + old_len);
                add += char_sum(&tb, new_index..new_index + new_len);
            }
        }
    }
    if remove > 0 || add > 0 {
        steps.push(FineStep {
            equal: pending_equal,
            remove,
            add,
        });
    } else if pending_equal > 0 {
        steps.push(FineStep {
            equal: pending_equal,
            remove: 0,
            add: 0,
        });
    }
    Some(finalize_fine_steps(
        steps,
        a.chars().count(),
        b.chars().count(),
    ))
}

fn word_tokens(text: &str) -> Vec<(usize, usize, &str)> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let word = ch.is_alphanumeric() || ch == '_';
        let space = ch.is_whitespace();
        let mut end = start + ch.len_utf8();
        if word || space {
            while let Some(&(next_idx, next)) = chars.peek() {
                let same = if word {
                    next.is_alphanumeric() || next == '_'
                } else {
                    next.is_whitespace()
                };
                if !same {
                    break;
                }
                chars.next();
                end = next_idx + next.len_utf8();
            }
        }
        tokens.push((start, end, &text[start..end]));
    }
    tokens
}

fn fine_diff_chars(a: &[char], b: &[char]) -> FineDiff {
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    if a.len() > MAX_FINE_LINE_CHARS || b.len() > MAX_FINE_LINE_CHARS {
        return vec![FineStep {
            equal: 0,
            remove: a.len(),
            add: b.len(),
        }];
    }
    let ops = capture_diff_slices(Algorithm::Myers, a, b);
    let mut steps: Vec<FineStep> = Vec::new();
    let mut pending_equal = 0usize;
    let mut remove = 0usize;
    let mut add = 0usize;
    for op in ops {
        match op {
            DiffOp::Equal { len, .. } => {
                if remove > 0 || add > 0 {
                    steps.push(FineStep {
                        equal: pending_equal,
                        remove,
                        add,
                    });
                    pending_equal = 0;
                    remove = 0;
                    add = 0;
                }
                pending_equal += len;
            }
            DiffOp::Delete { old_len, .. } => remove += old_len,
            DiffOp::Insert { new_len, .. } => add += new_len,
            DiffOp::Replace {
                old_len, new_len, ..
            } => {
                remove += old_len;
                add += new_len;
            }
        }
    }
    if remove > 0 || add > 0 {
        steps.push(FineStep {
            equal: pending_equal,
            remove,
            add,
        });
    } else if pending_equal > 0 {
        steps.push(FineStep {
            equal: pending_equal,
            remove: 0,
            add: 0,
        });
    }

    finalize_fine_steps(steps, a.len(), b.len())
}

fn finalize_fine_steps(steps: Vec<FineStep>, total_a: usize, total_b: usize) -> FineDiff {
    let useful = steps.iter().any(|s| s.equal >= MIN_USEFUL_EQUAL);
    if !useful {
        return vec![FineStep {
            equal: 0,
            remove: total_a,
            add: total_b,
        }];
    }

    // Absorb short equal runs into the surrounding change (keep a leading
    // equal run, like KDiff3's optimization).
    let mut out = Vec::with_capacity(steps.len());
    for (idx, mut step) in steps.into_iter().enumerate() {
        if idx > 0
            && step.equal > 0
            && step.equal < MIN_USEFUL_EQUAL
            && (step.remove > 0 || step.add > 0)
        {
            step.remove += step.equal;
            step.add += step.equal;
            step.equal = 0;
        }
        out.push(step);
    }
    out
}

/// Convert a fine diff into changed character ranges (start, end) for the
/// left and right line.
pub fn changed_ranges(steps: &FineDiff) -> (CharRanges, CharRanges) {
    let mut pos_a = 0usize;
    let mut pos_b = 0usize;
    let mut ranges_a = Vec::new();
    let mut ranges_b = Vec::new();
    for step in steps {
        pos_a += step.equal;
        pos_b += step.equal;
        if step.remove > 0 {
            ranges_a.push((pos_a, pos_a + step.remove));
            pos_a += step.remove;
        }
        if step.add > 0 {
            ranges_b.push((pos_b, pos_b + step.add));
            pos_b += step.add;
        }
    }
    (ranges_a, ranges_b)
}

/// Zero-width insertion/deletion boundaries for each side: on the left line
/// pure insertions are marked at the insertion column; on the right line pure
/// deletions are marked at the deletion column.
pub fn changed_boundaries(steps: &FineDiff) -> (Vec<usize>, Vec<usize>) {
    let mut pos_a = 0usize;
    let mut pos_b = 0usize;
    let mut markers_a = Vec::new();
    let mut markers_b = Vec::new();
    for step in steps {
        pos_a += step.equal;
        pos_b += step.equal;
        if step.remove > 0 && step.add == 0 {
            markers_b.push(pos_b);
        }
        if step.add > 0 && step.remove == 0 {
            markers_a.push(pos_a);
        }
        pos_a += step.remove;
        pos_b += step.add;
    }
    (markers_a, markers_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_lines_have_no_fine_diff() {
        assert_eq!(fine_diff("abc", "abc"), None);
    }

    #[test]
    fn word_mode_highlights_whole_tokens_and_boundaries() {
        let replace = fine_diff_words("let alpha = 1;", "let beta = 1;").unwrap();
        let (ra, rb) = changed_ranges(&replace);
        assert_eq!(ra, vec![(4, 9)]);
        assert_eq!(rb, vec![(4, 8)]);
        let insert = fine_diff_words("let x = 1;", "let brave x = 1;").unwrap();
        let (ra, rb) = changed_ranges(&insert);
        let (ma, mb) = changed_boundaries(&insert);
        assert!(ra.is_empty());
        assert_eq!(rb, vec![(4, 10)]);
        assert_eq!(ma, vec![4]);
        assert!(mb.is_empty());
    }

    #[test]
    fn pure_insert_and_delete_report_zero_width_boundaries() {
        let insert = fine_diff("hello world", "hello brave world").unwrap();
        let (ma, mb) = changed_boundaries(&insert);
        assert_eq!(ma, vec![6]);
        assert!(mb.is_empty());

        let delete = fine_diff("hello brave world", "hello world").unwrap();
        let (ma, mb) = changed_boundaries(&delete);
        assert!(ma.is_empty());
        assert_eq!(mb, vec![6]);

        let replace = fine_diff("prefix old suffix", "prefix new suffix").unwrap();
        let (ma, mb) = changed_boundaries(&replace);
        assert!(ma.is_empty());
        assert!(mb.is_empty());
    }

    #[test]
    fn finds_useful_equal_run() {
        let diff = fine_diff("hello world", "hello brave world").unwrap();
        let (ra, rb) = changed_ranges(&diff);
        // "hello " stays equal, then insert "brave ", then "world" equal.
        assert_eq!(ra, Vec::<(usize, usize)>::new());
        assert_eq!(rb, vec![(6, 12)]);
    }

    #[test]
    fn short_equal_runs_degrade_to_whole_line() {
        let diff = fine_diff("abc", "abd").unwrap();
        assert_eq!(
            diff,
            vec![FineStep {
                equal: 0,
                remove: 3,
                add: 3
            }]
        );
        let (ra, rb) = changed_ranges(&diff);
        assert_eq!(ra, vec![(0, 3)]);
        assert_eq!(rb, vec![(0, 3)]);
    }

    #[test]
    fn absorbs_short_inner_equal_runs() {
        // "prefix common suffix" vs "prefix COMMON suffix": equal runs are
        // "prefix " (7 >= 4), " suffi" etc. Inside "common" vs "COMMON", the
        // case difference splits into short runs that get absorbed.
        let diff = fine_diff("prefix common suffix", "prefix COMMON suffix").unwrap();
        let (ra, rb) = changed_ranges(&diff);
        assert_eq!(ra, vec![(7, 13)]);
        assert_eq!(rb, vec![(7, 13)]);
    }

    #[test]
    fn changed_ranges_reconstruct_lengths() {
        let diff = fine_diff("alpha beta gamma", "alpha BETA gamma!").unwrap();
        let (ra, rb) = changed_ranges(&diff);
        let a_changed: usize = ra.iter().map(|(s, e)| e - s).sum();
        let b_changed: usize = rb.iter().map(|(s, e)| e - s).sum();
        assert!(a_changed > 0);
        assert_eq!(a_changed, "alpha beta gamma".len() - "alpha  gamma".len());
        assert_eq!(b_changed, "alpha BETA gamma!".len() - "alpha  gamma".len());
    }

    #[test]
    fn long_lines_degrade_safely() {
        let a = "a".repeat(MAX_FINE_LINE_CHARS + 1);
        let b = "b".repeat(MAX_FINE_LINE_CHARS + 1);
        let diff = fine_diff(&a, &b).unwrap();
        assert_eq!(diff.len(), 1);
        assert_eq!(diff[0].remove, MAX_FINE_LINE_CHARS + 1);
    }
}
