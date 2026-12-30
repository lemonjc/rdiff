//! Pure-Rust diff, three-way alignment and merge engine for rdiff.
//!
//! The engine is UI-agnostic: it loads text with encoding/line-ending
//! detection, computes pairwise line diffs, aligns two or three files, performs
//! intra-line character diffs, classifies every aligned row for three-way
//! merging and keeps the editable merge document.

pub mod align;
pub mod diff;
pub mod fine;
pub mod merge;
pub mod text;

pub use align::{AlignAnchor, AlignRow, align_rows, align_three, align_two, validate_anchors};
pub use diff::{DiffStep, PairOp, diff_keys, diff_lines, pairwise_align};
pub use fine::{
    FineDiff, FineStep, changed_boundaries, changed_ranges, fine_diff, fine_diff_words,
};
pub use merge::{
    GlobalScope, GroupKind, MergeClass, MergeDoc, MergeGroup, MergeLine, RowDecision, Side,
    classify_row, validate_regex,
};
pub use text::{
    DiffOptions, LineEnding, OutputSettings, SourceText, TextEncoding, default_output_settings,
    encode_text, line_keys, lines_equal, serialize_lines, strip_c_comments,
};
