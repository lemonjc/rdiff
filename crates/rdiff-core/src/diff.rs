//! Pairwise line diff and pairwise alignment.

use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::text::{DiffOptions, line_keys};

/// One entry of a pairwise diff list: `equal` matching lines followed by
/// `remove` lines only in the left file and `add` lines only in the right file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiffStep {
    pub equal: usize,
    pub remove: usize,
    pub add: usize,
}

/// Alignment element of two sequences: paired lines or one-sided lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairOp {
    Both(usize, usize),
    LeftOnly(usize),
    RightOnly(usize),
}

/// Compute a pairwise line diff list using Myers' algorithm on
/// precomputed comparison keys.
pub fn diff_keys(a: &[String], b: &[String]) -> Vec<DiffStep> {
    let ops = capture_diff_slices(Algorithm::Myers, a, b);

    let mut steps: Vec<DiffStep> = Vec::new();
    let mut pending_equal = 0usize;
    let mut remove = 0usize;
    let mut add = 0usize;
    let flush = |steps: &mut Vec<DiffStep>,
                 pending_equal: &mut usize,
                 remove: &mut usize,
                 add: &mut usize| {
        if *remove > 0 || *add > 0 {
            steps.push(DiffStep {
                equal: *pending_equal,
                remove: *remove,
                add: *add,
            });
            *pending_equal = 0;
            *remove = 0;
            *add = 0;
        }
    };

    for op in ops {
        match op {
            DiffOp::Equal { len, .. } => {
                flush(&mut steps, &mut pending_equal, &mut remove, &mut add);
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
        steps.push(DiffStep {
            equal: pending_equal,
            remove,
            add,
        });
    } else if pending_equal > 0 {
        steps.push(DiffStep {
            equal: pending_equal,
            remove: 0,
            add: 0,
        });
    }
    steps
}

/// Compute a pairwise line diff list using Myers' algorithm on normalized
/// line keys (stateful comment stripping per file).
pub fn diff_lines<T: AsRef<str>, U: AsRef<str>>(
    a: &[T],
    b: &[U],
    opts: &DiffOptions,
) -> Vec<DiffStep> {
    let keys_a = line_keys(a, opts);
    let keys_b = line_keys(b, opts);
    diff_keys(&keys_a, &keys_b)
}

/// Convert a diff list into pairwise alignment elements. Differing lines in
/// the same change block are paired index-wise (leftover lines stay on their
/// own side), mirroring KDiff3's pairwise alignment.
pub fn pairwise_align(steps: &[DiffStep]) -> Vec<PairOp> {
    let mut out = Vec::new();
    let (mut left, mut right) = (0usize, 0usize);
    for step in steps {
        for _ in 0..step.equal {
            out.push(PairOp::Both(left, right));
            left += 1;
            right += 1;
        }
        let paired = step.remove.min(step.add);
        for _ in 0..paired {
            out.push(PairOp::Both(left, right));
            left += 1;
            right += 1;
        }
        for _ in 0..(step.remove - paired) {
            out.push(PairOp::LeftOnly(left));
            left += 1;
        }
        for _ in 0..(step.add - paired) {
            out.push(PairOp::RightOnly(right));
            right += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn diff_identical_lines() {
        let a = lines(&["a", "b", "c"]);
        let steps = diff_lines(&a, &a, &DiffOptions::default());
        assert_eq!(
            steps,
            vec![DiffStep {
                equal: 3,
                remove: 0,
                add: 0
            }]
        );
    }

    #[test]
    fn diff_replacement_and_insertion() {
        let a = lines(&["a", "b", "c"]);
        let b = lines(&["a", "x", "y", "c"]);
        let steps = diff_lines(&a, &b, &DiffOptions::default());
        // Equal a, replace b -> x,y, equal c
        assert_eq!(
            steps,
            vec![
                DiffStep {
                    equal: 1,
                    remove: 1,
                    add: 2
                },
                DiffStep {
                    equal: 1,
                    remove: 0,
                    add: 0
                }
            ]
        );
        let pairs = pairwise_align(&steps);
        assert_eq!(
            pairs,
            vec![
                PairOp::Both(0, 0),
                PairOp::Both(1, 1),
                PairOp::RightOnly(2),
                PairOp::Both(2, 3),
            ]
        );
    }

    #[test]
    fn diff_leading_and_trailing_changes() {
        let a = lines(&["b"]);
        let b = lines(&["a", "b", "c"]);
        let steps = diff_lines(&a, &b, &DiffOptions::default());
        assert_eq!(
            steps,
            vec![
                DiffStep {
                    equal: 0,
                    remove: 0,
                    add: 1
                },
                DiffStep {
                    equal: 1,
                    remove: 0,
                    add: 1
                },
            ]
        );
    }

    #[test]
    fn diff_respects_whitespace_option() {
        let a = lines(&["a b"]);
        let b = lines(&["ab"]);
        let loose = diff_lines(&a, &b, &DiffOptions::default());
        assert_eq!(
            loose,
            vec![DiffStep {
                equal: 1,
                remove: 0,
                add: 0
            }]
        );
        let strict = diff_lines(&a, &b, &DiffOptions::strict());
        assert_eq!(
            strict,
            vec![DiffStep {
                equal: 0,
                remove: 1,
                add: 1
            }]
        );
    }

    #[test]
    fn diff_empty_inputs() {
        let empty: Vec<String> = Vec::new();
        let one = lines(&["a"]);
        assert_eq!(diff_lines(&empty, &empty, &DiffOptions::default()), vec![]);
        assert_eq!(
            diff_lines(&empty, &one, &DiffOptions::default()),
            vec![DiffStep {
                equal: 0,
                remove: 0,
                add: 1
            }]
        );
        assert_eq!(
            diff_lines(&one, &empty, &DiffOptions::default()),
            vec![DiffStep {
                equal: 0,
                remove: 1,
                add: 0
            }]
        );
    }

    #[test]
    fn steps_cover_both_inputs() {
        let a = lines(&["one", "two", "three", "four", "five"]);
        let b = lines(&["zero", "one", "three", "three-x", "five", "six"]);
        let steps = diff_lines(&a, &b, &DiffOptions::default());
        let (mut la, mut lb) = (0usize, 0usize);
        for s in &steps {
            la += s.equal + s.remove;
            lb += s.equal + s.add;
        }
        assert_eq!((la, lb), (a.len(), b.len()));
    }
}
