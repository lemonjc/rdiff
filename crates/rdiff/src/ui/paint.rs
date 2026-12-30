//! Custom canvas painters for the aligned input panes, overview bar and merge
//! output pane.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Font, FontFeatures, FontStyle, FontWeight,
    Hsla, IndentAdjustment, IntoElement, LineFragment, LineWrapperHandle, Pixels, Point,
    SharedString, Styled as _, TextAlign, TextRun, UnderlineStyle, Window, canvas, px, quad, size,
    transparent_black,
};
use rdiff_core::{GroupKind, Side};

use crate::editor::{EditorPos, clamp_col};
use crate::row_metrics::{InputWrapStore, OutputWrapStore};
use crate::search::{OutputRowMatches, SideRowMatches};
use crate::settings::FineDiffMode;
use crate::syntax::{SyntaxKind, SyntaxSpan};
use crate::view_filter::RowViewState;
use crate::view_model::{
    InputModel, InputTextSelection, OutputModel, RowDiffKind, highlight_for, row_line,
};

pub use crate::row_metrics::ROW_HEIGHT;
const SCROLLBAR_THICKNESS: f32 = 8.0;
const MIN_SCROLLBAR_THUMB: f32 = 24.0;
const TEXT_PAD_RIGHT: f32 = 12.0;
pub const SUMMARY_WIDTH: f32 = 18.0;
pub const GUTTER_WIDTH: f32 = 46.0;
pub const TEXT_PAD: f32 = 8.0;
pub const OVERVIEW_WIDTH: f32 = 22.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffKindTint {
    pub accent: Hsla,
    pub bg: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffKindPalette {
    pub added: DiffKindTint,
    pub removed: DiffKindTint,
    pub modified: DiffKindTint,
    pub moved: DiffKindTint,
    pub whitespace: DiffKindTint,
}

/// High-contrast styling for the changed character spans inside a diff row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FineHighlight {
    pub bg: Hsla,
    pub underline: Hsla,
    pub fg: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FineHighlightPalette {
    pub added: FineHighlight,
    pub removed: FineHighlight,
    pub modified: FineHighlight,
    pub moved: FineHighlight,
    pub whitespace: FineHighlight,
    pub conflict: FineHighlight,
}

impl DiffKindPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                added: diff_tint(0x3fb950, 0.22),
                removed: diff_tint(0xf47067, 0.18),
                modified: diff_tint(0x58a6ff, 0.18),
                moved: diff_tint(0xbc8cff, 0.20),
                whitespace: diff_tint(0xd29922, 0.15),
            }
        } else {
            Self {
                added: diff_tint(0x1a7f37, 0.20),
                removed: diff_tint(0xcf222e, 0.16),
                modified: diff_tint(0x0969da, 0.15),
                moved: diff_tint(0x8250df, 0.18),
                whitespace: diff_tint(0x9a6700, 0.17),
            }
        }
    }

    pub fn tint(&self, kind: RowDiffKind) -> Option<DiffKindTint> {
        match kind {
            RowDiffKind::Added => Some(self.added),
            RowDiffKind::Removed => Some(self.removed),
            RowDiffKind::Modified => Some(self.modified),
            RowDiffKind::Moved => Some(self.moved),
            RowDiffKind::Whitespace => Some(self.whitespace),
            RowDiffKind::Unchanged => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub fg: Hsla,
    pub muted_fg: Hsla,
    pub border: Hsla,
    pub accent: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
    pub side_a: Hsla,
    pub side_b: Hsla,
    pub side_c: Hsla,
    pub gutter_fg: Hsla,
    pub selection_bg: Hsla,
    pub current_bg: Hsla,
    pub conflict_bg: Hsla,
    pub a_bg: Hsla,
    pub b_bg: Hsla,
    pub c_bg: Hsla,
    pub filler_bg: Hsla,
    pub output_bg: Hsla,
    pub edited_bg: Hsla,
    pub ws_delta_bg: Hsla,
    pub editor_selection: Hsla,
    pub caret: Hsla,
    pub find_bg: Hsla,
    pub syntax: SyntaxPalette,
    pub diff_kinds: DiffKindPalette,
    pub fine_highlights: FineHighlightPalette,
    /// Muted blue style for minor (whitespace / ignored-aspect) rows.
    pub minor_tint: DiffKindTint,
    pub minor_fine: FineHighlight,
    pub overview_bg: Hsla,
    pub overview_mark: Hsla,
    pub overview_conflict: Hsla,
    pub overview_link: Hsla,
    pub uniform_diff_bg: Option<Hsla>,
}

/// Theme-matched colors for semantic syntax tokens (light and dark palettes
/// are independent from user-supplied diff background overrides).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntaxPalette {
    pub comment: Hsla,
    pub keyword: Hsla,
    pub string: Hsla,
    pub number: Hsla,
    pub type_name: Hsla,
    pub function: Hsla,
    pub constant: Hsla,
    pub tag: Hsla,
    pub attribute: Hsla,
    pub operator: Hsla,
    pub invalid: Hsla,
}

fn syntax_color(hex: u32) -> Hsla {
    gpui_kit::rgb(hex).into()
}

impl SyntaxPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                comment: syntax_color(0x7f8c98),
                keyword: syntax_color(0xc792ea),
                string: syntax_color(0xa5d6a7),
                number: syntax_color(0xf78c6c),
                type_name: syntax_color(0x82aaff),
                function: syntax_color(0x7fdbca),
                constant: syntax_color(0xffcb6b),
                tag: syntax_color(0xf07178),
                attribute: syntax_color(0xffcb6b),
                operator: syntax_color(0x89ddff),
                invalid: syntax_color(0xff5370),
            }
        } else {
            Self {
                comment: syntax_color(0x6a737d),
                keyword: syntax_color(0xa626a4),
                string: syntax_color(0x22863a),
                number: syntax_color(0xb76e00),
                type_name: syntax_color(0x1a56db),
                function: syntax_color(0x005cc5),
                constant: syntax_color(0xb76e00),
                tag: syntax_color(0xd73a49),
                attribute: syntax_color(0x9a6700),
                operator: syntax_color(0x0550ae),
                invalid: syntax_color(0xcf222e),
            }
        }
    }

    pub fn color(&self, kind: SyntaxKind) -> Hsla {
        match kind {
            SyntaxKind::Comment => self.comment,
            SyntaxKind::Keyword => self.keyword,
            SyntaxKind::String => self.string,
            SyntaxKind::Number => self.number,
            SyntaxKind::Type => self.type_name,
            SyntaxKind::Function => self.function,
            SyntaxKind::Constant => self.constant,
            SyntaxKind::Tag => self.tag,
            SyntaxKind::Attribute => self.attribute,
            SyntaxKind::Operator => self.operator,
            SyntaxKind::Invalid => self.invalid,
        }
    }
}

fn tint(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
}

fn minor_tint(dark: bool) -> DiffKindTint {
    if dark {
        diff_tint(0x79c0ff, 0.12)
    } else {
        diff_tint(0x1f6feb, 0.10)
    }
}

fn minor_fine(dark: bool) -> FineHighlight {
    let fg = if dark {
        syntax_color(0xf5f7fa)
    } else {
        syntax_color(0x111827)
    };
    if dark {
        let accent: Hsla = gpui_kit::rgb(0x79c0ff).into();
        FineHighlight {
            bg: tint(accent, 0.36),
            underline: accent,
            fg,
        }
    } else {
        let accent: Hsla = gpui_kit::rgb(0x1f6feb).into();
        FineHighlight {
            bg: tint(accent, 0.22),
            underline: accent,
            fg,
        }
    }
}

fn diff_tint(hex: u32, alpha: f32) -> DiffKindTint {
    let mut accent: Hsla = gpui_kit::rgb(hex).into();
    accent.a = 1.0;
    DiffKindTint {
        accent,
        bg: tint(accent, alpha),
    }
}

fn fine_highlight(hex: u32, alpha: f32, fg: Hsla) -> FineHighlight {
    let mut accent: Hsla = gpui_kit::rgb(hex).into();
    accent.a = 1.0;
    FineHighlight {
        bg: tint(accent, alpha),
        underline: accent,
        fg,
    }
}

impl FineHighlightPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            let fg: Hsla = gpui_kit::rgb(0xffffff).into();
            Self {
                added: fine_highlight(0x56d364, 0.48, fg),
                removed: fine_highlight(0xff7b72, 0.48, fg),
                modified: fine_highlight(0xffd166, 0.45, fg),
                moved: fine_highlight(0xd2a8ff, 0.45, fg),
                whitespace: fine_highlight(0xf2cc60, 0.48, fg),
                conflict: fine_highlight(0xffe066, 0.50, fg),
            }
        } else {
            let fg: Hsla = gpui_kit::rgb(0x111827).into();
            Self {
                added: fine_highlight(0x1a7f37, 0.30, fg),
                removed: fine_highlight(0xcf222e, 0.28, fg),
                modified: fine_highlight(0xd97706, 0.30, fg),
                moved: fine_highlight(0x8250df, 0.28, fg),
                whitespace: fine_highlight(0xb45309, 0.28, fg),
                conflict: fine_highlight(0xb45309, 0.30, fg),
            }
        }
    }

    pub fn for_row(&self, kind: RowDiffKind, conflict: bool) -> FineHighlight {
        if conflict {
            return self.conflict;
        }
        match kind {
            RowDiffKind::Added => self.added,
            RowDiffKind::Removed => self.removed,
            RowDiffKind::Modified | RowDiffKind::Unchanged => self.modified,
            RowDiffKind::Moved => self.moved,
            RowDiffKind::Whitespace => self.whitespace,
        }
    }
}

/// Parse `#RRGGBB` or `#RRGGBBAA` into an HSLA color.
pub fn parse_hex_color(value: &str) -> Option<Hsla> {
    let hex = value.trim().strip_prefix('#')?;
    let parse = |slice: &str| u8::from_str_radix(slice, 16).ok();
    match hex.len() {
        6 => {
            let r = parse(&hex[0..2])?;
            let g = parse(&hex[2..4])?;
            let b = parse(&hex[4..6])?;
            Some(gpui_kit::rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)).into())
        }
        8 => {
            let r = parse(&hex[0..2])?;
            let g = parse(&hex[2..4])?;
            let b = parse(&hex[4..6])?;
            let a = parse(&hex[6..8])?;
            Some(
                gpui_kit::rgba(
                    (u32::from(r) << 24)
                        | (u32::from(g) << 16)
                        | (u32::from(b) << 8)
                        | u32::from(a),
                )
                .into(),
            )
        }
        _ => None,
    }
}

fn apply_color_overrides(palette: &mut Palette, custom: &BTreeMap<String, String>) {
    if let Some(color) = custom
        .get("side_a")
        .and_then(|value| parse_hex_color(value))
    {
        palette.side_a = color;
        palette.a_bg = tint(color, 0.12);
    }
    if let Some(color) = custom
        .get("side_b")
        .and_then(|value| parse_hex_color(value))
    {
        palette.side_b = color;
        palette.b_bg = tint(color, 0.12);
    }
    if let Some(color) = custom
        .get("side_c")
        .and_then(|value| parse_hex_color(value))
    {
        palette.side_c = color;
        palette.c_bg = tint(color, 0.12);
    }
    if let Some(color) = custom
        .get("diff_bg")
        .and_then(|value| parse_hex_color(value))
    {
        palette.a_bg = color;
        palette.b_bg = color;
        palette.c_bg = color;
        palette.uniform_diff_bg = Some(color);
    }
    if let Some(color) = custom
        .get("conflict_bg")
        .and_then(|value| parse_hex_color(value))
    {
        palette.conflict_bg = color;
    }
    if let Some(color) = custom
        .get("current_bg")
        .and_then(|value| parse_hex_color(value))
    {
        palette.current_bg = color;
    }
    if let Some(color) = custom
        .get("ws_delta_bg")
        .and_then(|value| parse_hex_color(value))
    {
        palette.ws_delta_bg = color;
        palette.diff_kinds.whitespace.bg = color;
    }
    let color_of = |key: &str| custom.get(key).and_then(|value| parse_hex_color(value));
    let apply_kind = |tint_slot: &mut DiffKindTint, fine_slot: &mut FineHighlight, color: Hsla| {
        *tint_slot = DiffKindTint {
            accent: color,
            bg: tint(color, 0.16),
        };
        let fg = fine_slot.fg;
        *fine_slot = FineHighlight {
            bg: tint(color, 0.42),
            underline: color,
            fg,
        };
    };
    let apply_fine = |fine_slot: &mut FineHighlight, color: Hsla| {
        let fg = fine_slot.fg;
        *fine_slot = FineHighlight {
            bg: tint(color, 0.42),
            underline: color,
            fg,
        };
    };
    if let Some(color) = color_of("kind_added") {
        apply_kind(
            &mut palette.diff_kinds.added,
            &mut palette.fine_highlights.added,
            color,
        );
    }
    if let Some(color) = color_of("kind_removed") {
        apply_kind(
            &mut palette.diff_kinds.removed,
            &mut palette.fine_highlights.removed,
            color,
        );
    }
    if let Some(color) = color_of("kind_modified") {
        apply_kind(
            &mut palette.diff_kinds.modified,
            &mut palette.fine_highlights.modified,
            color,
        );
    }
    if let Some(color) = color_of("kind_moved") {
        apply_kind(
            &mut palette.diff_kinds.moved,
            &mut palette.fine_highlights.moved,
            color,
        );
    }
    if let Some(color) = color_of("kind_whitespace") {
        apply_kind(
            &mut palette.diff_kinds.whitespace,
            &mut palette.fine_highlights.whitespace,
            color,
        );
    }
    for (key, slot) in [
        ("fine_added", &mut palette.fine_highlights.added),
        ("fine_removed", &mut palette.fine_highlights.removed),
        ("fine_modified", &mut palette.fine_highlights.modified),
        ("fine_moved", &mut palette.fine_highlights.moved),
        ("fine_whitespace", &mut palette.fine_highlights.whitespace),
        ("fine_conflict", &mut palette.fine_highlights.conflict),
    ] {
        if let Some(color) = color_of(key) {
            apply_fine(slot, color);
        }
    }
    if let Some(color) = color_of("overview_mark") {
        palette.overview_mark = color;
    }
    if let Some(color) = color_of("overview_conflict") {
        palette.overview_conflict = color;
    }
    if let Some(color) = color_of("overview_link") {
        palette.overview_link = color;
    }
}

pub fn palette(cx: &App, custom: &BTreeMap<String, String>) -> Palette {
    let theme = cx.theme();
    let side_a = theme.muted_foreground;
    let side_b = theme.primary;
    let side_c = theme.success;
    let diff_kinds = DiffKindPalette::for_mode(theme.mode.is_dark());
    let fine_highlights = FineHighlightPalette::for_mode(theme.mode.is_dark());
    let overview_link = tint(diff_kinds.moved.accent, 0.5);
    let mut palette = Palette {
        bg: theme.background,
        fg: theme.foreground,
        muted_fg: theme.muted_foreground,
        border: theme.border,
        accent: theme.primary,
        danger: theme.danger,
        warning: theme.warning,
        side_a,
        side_b,
        side_c,
        gutter_fg: tint(theme.muted_foreground, 0.85),
        selection_bg: tint(theme.primary, 0.16),
        current_bg: tint(theme.primary, 0.25),
        conflict_bg: tint(theme.danger, 0.16),
        a_bg: tint(side_a, 0.12),
        b_bg: tint(side_b, 0.12),
        c_bg: tint(side_c, 0.12),
        filler_bg: tint(theme.muted_foreground, 0.07),
        output_bg: theme.background,
        edited_bg: tint(theme.warning, 0.12),
        ws_delta_bg: diff_kinds.whitespace.bg,
        editor_selection: tint(theme.primary, 0.35),
        caret: theme.foreground,
        find_bg: tint(theme.warning, 0.55),
        syntax: SyntaxPalette::for_mode(theme.mode.is_dark()),
        diff_kinds,
        fine_highlights,
        minor_tint: minor_tint(theme.mode.is_dark()),
        minor_fine: minor_fine(theme.mode.is_dark()),
        overview_bg: theme.muted,
        overview_mark: theme.primary,
        overview_conflict: theme.danger,
        overview_link,
        uniform_diff_bg: None,
    };
    apply_color_overrides(&mut palette, custom);
    palette
}

impl Palette {
    pub fn side_color(&self, side: usize) -> Hsla {
        match side {
            0 => self.side_a,
            1 => self.side_b,
            _ => self.side_c,
        }
    }

    pub fn diff_kind_tint(&self, kind: RowDiffKind) -> Option<DiffKindTint> {
        self.diff_kinds.tint(kind)
    }

    pub fn fine_highlight(&self, kind: RowDiffKind, conflict: bool) -> FineHighlight {
        self.fine_highlights.for_row(kind, conflict)
    }

    pub fn side_bg(&self, side: usize) -> Hsla {
        match side {
            0 => self.a_bg,
            1 => self.b_bg,
            _ => self.c_bg,
        }
    }
}

fn mono_font(family: &SharedString) -> Font {
    Font {
        family: family.clone(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight: FontWeight::NORMAL,
        style: FontStyle::Normal,
    }
}

fn run(len: usize, font: &Font, color: Hsla, background: Option<Hsla>) -> TextRun {
    run_styled(len, font, color, background, None)
}

fn run_styled(
    len: usize,
    font: &Font,
    color: Hsla,
    background: Option<Hsla>,
    underline: Option<UnderlineStyle>,
) -> TextRun {
    TextRun {
        len,
        font: font.clone(),
        color,
        background_color: background,
        underline,
        strikethrough: None,
    }
}

/// Replace spaces and tabs with visible markers (1:1 character mapping).
pub fn whitespace_display(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            ' ' => '·',
            '\t' => '→',
            other => other,
        })
        .collect()
}

fn merged_ranges(ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut sorted: Vec<(usize, usize)> = ranges
        .iter()
        .copied()
        .filter(|(start, end)| end > start)
        .collect();
    sorted.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (start, end) in sorted {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Clip document-level syntax spans to a wrapped display segment.
pub fn slice_syntax_spans(
    spans: &[SyntaxSpan],
    base_char: usize,
    seg_chars: usize,
) -> Vec<SyntaxSpan> {
    if spans.is_empty() || seg_chars == 0 {
        return Vec::new();
    }
    let seg_end = base_char + seg_chars;
    spans
        .iter()
        .filter_map(|span| {
            if span.end <= base_char || span.start >= seg_end || span.end <= span.start {
                return None;
            }
            Some(SyntaxSpan {
                start: span.start.saturating_sub(base_char).min(seg_chars),
                end: span.end.saturating_sub(base_char).min(seg_chars),
                kind: span.kind,
            })
        })
        .filter(|span| span.end > span.start)
        .collect()
}

/// Build shaped runs from three layers: syntax foreground colors, fine-diff
/// background ranges, and the base foreground. All inputs are character ranges
/// while `TextRun.len` is a UTF-8 byte length.
fn build_styled_runs(
    display: &str,
    syntax_spans: &[SyntaxSpan],
    fine_ranges: &[(usize, usize)],
    font: &Font,
    base_fg: Hsla,
    syntax: &SyntaxPalette,
    fine: FineHighlight,
) -> Vec<TextRun> {
    let mut offsets: Vec<usize> = display.char_indices().map(|(idx, _)| idx).collect();
    offsets.push(display.len());
    let char_count = offsets.len() - 1;
    if char_count == 0 {
        return vec![run(display.len(), font, base_fg, None)];
    }

    let syntax_spans: Vec<SyntaxSpan> = syntax_spans
        .iter()
        .filter(|span| span.end > span.start)
        .filter_map(|span| {
            let start = span.start.min(char_count);
            let end = span.end.min(char_count);
            (end > start).then_some(SyntaxSpan {
                start,
                end,
                kind: span.kind,
            })
        })
        .collect();
    let fine_ranges: Vec<(usize, usize)> = merged_ranges(fine_ranges)
        .into_iter()
        .filter_map(|(start, end)| {
            let start = start.min(char_count);
            let end = end.min(char_count);
            (end > start).then_some((start, end))
        })
        .collect();

    let mut boundaries = Vec::with_capacity(2 + syntax_spans.len() * 2 + fine_ranges.len() * 2);
    boundaries.push(0);
    boundaries.push(char_count);
    for span in &syntax_spans {
        boundaries.push(span.start);
        boundaries.push(span.end);
    }
    for &(start, end) in &fine_ranges {
        boundaries.push(start);
        boundaries.push(end);
    }
    boundaries.sort_unstable();
    boundaries.dedup();

    let mut runs: Vec<TextRun> = Vec::new();
    let mut syntax_idx = 0usize;
    let mut fine_idx = 0usize;
    for pair in boundaries.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if end <= start {
            continue;
        }
        while syntax_idx < syntax_spans.len() && syntax_spans[syntax_idx].end <= start {
            syntax_idx += 1;
        }
        while fine_idx < fine_ranges.len() && fine_ranges[fine_idx].1 <= start {
            fine_idx += 1;
        }
        let is_fine = fine_ranges
            .get(fine_idx)
            .is_some_and(|&(range_start, range_end)| range_start <= start && end <= range_end);
        let fg = if is_fine {
            fine.fg
        } else {
            syntax_spans
                .get(syntax_idx)
                .filter(|span| span.start <= start && end <= span.end)
                .map(|span| syntax.color(span.kind))
                .unwrap_or(base_fg)
        };
        let bg = is_fine.then_some(fine.bg);
        let underline = is_fine.then_some(UnderlineStyle {
            thickness: px(2.),
            color: Some(fine.underline),
            wavy: false,
        });
        let len = offsets[end] - offsets[start];
        if len == 0 {
            continue;
        }
        if let Some(last) = runs.last_mut()
            && last.color == fg
            && last.background_color == bg
            && last.underline == underline
        {
            last.len += len;
        } else {
            runs.push(run_styled(len, font, fg, bg, underline));
        }
    }
    if runs.is_empty() {
        runs.push(run(display.len(), font, base_fg, None));
    }
    runs
}

/// Left offset of input text (summary column + optional line-number gutter + pad).
pub fn input_text_offset(show_line_numbers: bool) -> f32 {
    SUMMARY_WIDTH + if show_line_numbers { GUTTER_WIDTH } else { 0.0 } + TEXT_PAD
}

pub fn input_wrap_width(bounds_width: f32, show_line_numbers: bool) -> f32 {
    (bounds_width - input_text_offset(show_line_numbers) - TEXT_PAD_RIGHT).max(24.0)
}

pub fn output_wrap_width(bounds_width: f32) -> f32 {
    (bounds_width - 30.0 - TEXT_PAD_RIGHT).max(24.0)
}

fn font_key(family: &SharedString, font_size: f32) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    family.as_ref().hash(&mut hasher);
    font_size.to_bits().hash(&mut hasher);
    hasher.finish()
}

fn make_wrapper(window: &Window, family: &SharedString, font_size: f32) -> LineWrapperHandle {
    let font = mono_font(family);
    let system: &std::sync::Arc<gpui_kit::TextSystem> = window.text_system();
    system.line_wrapper(font, px(font_size))
}

fn measure_char_width(window: &Window, family: &SharedString, font_size: f32) -> f32 {
    let font = mono_font(family);
    let shaped = window.text_system().shape_line(
        SharedString::from("M"),
        px(font_size),
        &[run(1, &font, transparent_black(), None)],
        None,
    );
    shaped.width().as_f32().max(1.0)
}

fn wrap_count(wrapper: &mut LineWrapperHandle, text: &str, width: Pixels) -> u16 {
    if text.is_empty() {
        return 1;
    }
    let fragments = [LineFragment::text(text)];
    let count = wrapper
        .wrap_line(&fragments, width, IndentAdjustment::NoIndent)
        .count()
        + 1;
    count.min(u16::MAX as usize) as u16
}

fn single_segment(len: usize) -> Vec<Range<usize>> {
    std::iter::once(0..len).collect()
}

/// Byte ranges of `text` laid out as wrapped visual segments.
pub fn wrapped_segments(
    wrapper: &mut LineWrapperHandle,
    text: &str,
    width: Pixels,
) -> Vec<Range<usize>> {
    if text.is_empty() {
        return single_segment(0);
    }
    let fragments = [LineFragment::text(text)];
    let mut segments = Vec::new();
    let mut prev = 0usize;
    for boundary in wrapper.wrap_line(&fragments, width, IndentAdjustment::NoIndent) {
        let ix = boundary.ix.min(text.len());
        if ix > prev && text.is_char_boundary(ix) {
            segments.push(prev..ix);
            prev = ix;
        }
    }
    if prev < text.len() || segments.is_empty() {
        segments.push(prev..text.len());
    }
    segments
}

/// Scrollbar track/thumb geometry shared by painting and pointer hit-testing.
#[derive(Clone, Copy, Debug)]
pub struct ScrollbarGeom {
    pub track: Bounds<Pixels>,
    pub thumb: Bounds<Pixels>,
    pub max_scroll: f32,
}

pub fn vertical_scrollbar(
    bounds: Bounds<Pixels>,
    content_h: f32,
    scroll_y: f32,
) -> Option<ScrollbarGeom> {
    let viewport = bounds.size.height.as_f32();
    if viewport <= 1.0 || content_h <= viewport + 0.5 {
        return None;
    }
    let track_size = px(SCROLLBAR_THICKNESS);
    let track = Bounds {
        origin: Point {
            x: bounds.origin.x + bounds.size.width - track_size,
            y: bounds.origin.y,
        },
        size: size(track_size, bounds.size.height),
    };
    let thumb_h = (viewport / content_h * viewport)
        .max(MIN_SCROLLBAR_THUMB)
        .min(viewport);
    let max_scroll = (content_h - viewport).max(0.0);
    let frac = if max_scroll > 0.0 {
        (scroll_y / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb = Bounds {
        origin: Point {
            x: track.origin.x + px(1.),
            y: bounds.origin.y + px(frac * (viewport - thumb_h)),
        },
        size: size(track_size - px(2.), px(thumb_h)),
    };
    Some(ScrollbarGeom {
        track,
        thumb,
        max_scroll,
    })
}

pub fn horizontal_scrollbar(
    bounds: Bounds<Pixels>,
    content_w: f32,
    scroll_x: f32,
) -> Option<ScrollbarGeom> {
    let viewport = bounds.size.width.as_f32();
    if viewport <= 1.0 || content_w <= viewport + 0.5 {
        return None;
    }
    let track_size = px(SCROLLBAR_THICKNESS);
    let track = Bounds {
        origin: Point {
            x: bounds.origin.x,
            y: bounds.origin.y + bounds.size.height - track_size,
        },
        size: size(bounds.size.width, track_size),
    };
    let thumb_w = (viewport / content_w * viewport)
        .max(MIN_SCROLLBAR_THUMB)
        .min(viewport);
    let max_scroll = (content_w - viewport).max(0.0);
    let frac = if max_scroll > 0.0 {
        (scroll_x / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb = Bounds {
        origin: Point {
            x: bounds.origin.x + px(frac * (viewport - thumb_w)),
            y: track.origin.y + px(1.),
        },
        size: size(px(thumb_w), track_size - px(2.)),
    };
    Some(ScrollbarGeom {
        track,
        thumb,
        max_scroll,
    })
}

fn paint_scrollbar(geom: &ScrollbarGeom, vertical: bool, palette: &Palette, window: &mut Window) {
    let _ = vertical;
    window.paint_quad(quad(
        geom.track,
        px(2.),
        tint(palette.muted_fg, 0.10),
        px(0.),
        transparent_black(),
        BorderStyle::default(),
    ));
    window.paint_quad(quad(
        geom.thumb,
        px(2.),
        tint(palette.muted_fg, 0.55),
        px(0.),
        transparent_black(),
        BorderStyle::default(),
    ));
}

fn prepaint_input(
    pane: &InputPaint,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> crate::row_metrics::RowMetrics {
    let rows = pane.model.rows.len();
    let width_px = input_wrap_width(bounds.size.width.as_f32(), pane.show_line_numbers);
    let width = px(width_px);
    let side = pane.side.min(2);
    let needs_refresh;
    let metrics = {
        let mut store = pane.wrap_store.borrow_mut();
        let layout_changed =
            store.wrap != pane.wrap || store.show_line_numbers != pane.show_line_numbers;
        if layout_changed {
            store.wrap = pane.wrap;
            store.show_line_numbers = pane.show_line_numbers;
            store.invalidate_widths();
        }
        let width_key = if pane.wrap { width_px } else { 0.0 };
        let current_font_key = font_key(&pane.font_family, pane.font_size);
        let need_counts = store.side_versions[side] != store.data_version
            || store.side_widths[side] != width_key
            || store.side_font_keys[side] != current_font_key
            || store.side_counts[side].len() != rows;
        if need_counts {
            let mut wrapper = pane
                .wrap
                .then(|| make_wrapper(window, &pane.font_family, pane.font_size));
            let mut counts = Vec::with_capacity(rows);
            let mut max_chars = 0usize;
            for row in 0..rows {
                let text = row_line(&pane.model.rows[row], side)
                    .and_then(|line_idx| pane.lines[side].get(line_idx))
                    .map(String::as_str)
                    .unwrap_or("");
                max_chars = max_chars.max(text.chars().count());
                counts.push(match wrapper.as_mut() {
                    Some(wrapper) => wrap_count(wrapper, text, width),
                    None => 1,
                });
            }
            let char_w = measure_char_width(window, &pane.font_family, pane.font_size);
            store.side_counts[side] = counts;
            store.side_widths[side] = width_key;
            store.side_font_keys[side] = current_font_key;
            store.side_versions[side] = store.data_version;
            store.side_content_widths[side] = input_text_offset(pane.show_line_numbers)
                + max_chars as f32 * char_w
                + TEXT_PAD_RIGHT;
        }
        let changed = store.recompute_combined(rows, &pane.view.visible_rows);
        needs_refresh = changed || layout_changed;
        store.metrics.clone()
    };
    if needs_refresh {
        window.defer(cx, |window, _| window.refresh());
    }
    metrics
}

fn prepaint_output(
    output: &OutputPaint,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> crate::row_metrics::RowMetrics {
    let rows = output.model.rows.len();
    let width_px = output_wrap_width(bounds.size.width.as_f32());
    let width = px(width_px);
    let mut needs_refresh = false;
    let metrics = {
        let mut store = output.wrap_store.borrow_mut();
        let wrap_changed = store.wrap != output.wrap;
        if wrap_changed {
            store.wrap = output.wrap;
            store.invalidate();
        }
        let width_key = if output.wrap { width_px } else { 0.0 };
        let current_font_key = font_key(&output.font_family, output.font_size);
        let need = wrap_changed
            || store.width != width_key
            || store.font_key != current_font_key
            || store.version != store.data_version
            || store.counts.len() != rows;
        if need {
            let mut wrapper = output
                .wrap
                .then(|| make_wrapper(window, &output.font_family, output.font_size));
            let mut counts = Vec::with_capacity(rows);
            let mut max_chars = 0usize;
            for row in &output.model.rows {
                max_chars = max_chars.max(row.text.chars().count());
                counts.push(match wrapper.as_mut() {
                    Some(wrapper) => wrap_count(wrapper, &row.text, width),
                    None => 1,
                });
            }
            let char_w = measure_char_width(window, &output.font_family, output.font_size);
            store.counts = counts;
            store.content_width = 30.0 + max_chars as f32 * char_w + TEXT_PAD_RIGHT;
            store.version = store.data_version;
            store.width = width_key;
            store.font_key = current_font_key;
            needs_refresh = store.recompute_combined(rows) || wrap_changed;
        }
        store.metrics.clone()
    };
    if needs_refresh {
        window.defer(cx, |window, _| window.refresh());
    }
    metrics
}

#[derive(Clone)]
pub struct InputPaint {
    pub model: Rc<InputModel>,
    pub fine_mode: FineDiffMode,
    pub minor_blue: bool,
    pub view: Rc<RowViewState>,
    pub lines: Rc<[Vec<String>; 3]>,
    pub side: usize,
    pub scroll_y: f32,
    pub h_offset: f32,
    pub current_row: Option<usize>,
    /// Visible counterpart row of a moved block, highlighted to show pairing.
    pub moved_partner_row: Option<usize>,
    pub selection: Option<(usize, usize)>,
    pub text_selection: Option<InputTextSelection>,
    pub show_whitespace: bool,
    pub highlight_whitespace_delta: bool,
    pub ignore_minor: bool,
    pub show_line_numbers: bool,
    pub wrap: bool,
    pub wrap_store: Rc<RefCell<InputWrapStore>>,
    pub find_matches: Rc<SideRowMatches>,
    pub syntax_lines: Option<Arc<Vec<Vec<SyntaxSpan>>>>,
    pub font_family: SharedString,
    pub font_size: f32,
    pub palette: Palette,
    pub bounds_cell: Rc<RefCell<[Option<Bounds<Pixels>>; 3]>>,
    pub visible_cell: Rc<Cell<usize>>,
}

pub fn render_input_pane(pane: InputPaint) -> AnyElement {
    let prepaint_pane = pane.clone();
    canvas(
        move |bounds, window, cx| prepaint_input(&prepaint_pane, bounds, window, cx),
        move |bounds, metrics, window, cx| paint_input(&pane, &metrics, bounds, window, cx),
    )
    .size_full()
    .into_any_element()
}

fn paint_input(
    pane: &InputPaint,
    metrics: &crate::row_metrics::RowMetrics,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    pane.bounds_cell.borrow_mut()[pane.side] = Some(bounds);
    let row_h = px(ROW_HEIGHT);
    let visible = metrics.visible_rows(pane.scroll_y, bounds.size.height.as_f32());
    pane.visible_cell.set(visible.len().max(1));

    let font = mono_font(&pane.font_family);
    let text_offset = input_text_offset(pane.show_line_numbers);
    let wrap_width = px(input_wrap_width(
        bounds.size.width.as_f32(),
        pane.show_line_numbers,
    ));
    let text_x =
        bounds.origin.x + px(text_offset) - px(if pane.wrap { 0.0 } else { pane.h_offset });
    let mut wrapper = pane
        .wrap
        .then(|| make_wrapper(window, &pane.font_family, pane.font_size));

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(quad(
            bounds,
            px(0.),
            pane.palette.bg,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
        for display_row in visible {
            let Some(row) = pane.view.model_row(display_row) else {
                continue;
            };
            let y = bounds.origin.y + px(metrics.row_top(display_row) - pane.scroll_y);
            let row_height = px(metrics.row_height(display_row));
            let row_bounds = Bounds {
                origin: Point {
                    x: bounds.origin.x,
                    y,
                },
                size: size(bounds.size.width, row_height),
            };
            let in_selection = pane
                .selection
                .is_some_and(|(start, end)| row >= start && row < end);
            let row_kind = pane
                .model
                .row_kinds
                .get(row)
                .copied()
                .unwrap_or(RowDiffKind::Unchanged);
            let effective_kind =
                if pane.model.whitespace_only[row] && !pane.highlight_whitespace_delta {
                    RowDiffKind::Modified
                } else {
                    row_kind
                };
            let minor_ignored =
                pane.ignore_minor && pane.model.whitespace_only[row] && !pane.model.conflict[row];
            let shows_minor_blue = pane.minor_blue
                && !minor_ignored
                && pane.model.whitespace_only[row]
                && !pane.model.conflict[row];
            let kind_tint = if minor_ignored {
                None
            } else if shows_minor_blue {
                Some(pane.palette.minor_tint)
            } else {
                pane.palette.diff_kind_tint(effective_kind)
            };
            let mut bg = pane.palette.bg;
            if pane.model.conflict[row] {
                bg = pane.palette.conflict_bg;
            } else if pane.model.changed[row] && !minor_ignored {
                if let Some(uniform) = pane.palette.uniform_diff_bg {
                    bg = uniform;
                } else if let Some(tint) = kind_tint {
                    bg = tint.bg;
                } else {
                    bg = pane.palette.side_bg(pane.side);
                }
            }
            window.paint_quad(quad(
                row_bounds,
                px(0.),
                bg,
                px(0.),
                transparent_black(),
                BorderStyle::default(),
            ));

            let line_idx = row_line(&pane.model.rows[row], pane.side);
            if line_idx.is_none() {
                window.paint_quad(quad(
                    row_bounds,
                    px(0.),
                    pane.palette.filler_bg,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            }
            if in_selection {
                window.paint_quad(quad(
                    row_bounds,
                    px(0.),
                    pane.palette.selection_bg,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            }
            if pane.current_row == Some(row) {
                window.paint_quad(quad(
                    row_bounds,
                    px(0.),
                    pane.palette.current_bg,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            } else if pane.moved_partner_row == Some(row) {
                let accent = pane.palette.diff_kinds.moved.accent;
                window.paint_quad(quad(
                    row_bounds,
                    px(0.),
                    tint(accent, 0.18),
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
                for top in [
                    row_bounds.origin.y,
                    row_bounds.origin.y + row_bounds.size.height - px(2.),
                ] {
                    window.paint_quad(quad(
                        Bounds {
                            origin: Point {
                                x: row_bounds.origin.x,
                                y: top,
                            },
                            size: size(row_bounds.size.width, px(2.)),
                        },
                        px(0.),
                        accent,
                        px(0.),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                }
            }
            let Some(line_idx) = line_idx else {
                continue;
            };

            // Summary column mark (changes / conflicts / whitespace-only).
            let summary_x = bounds.origin.x + px(4.);
            let summary_w = px(SUMMARY_WIDTH - 8.);
            if pane.model.conflict[row] {
                let mark = Bounds {
                    origin: Point {
                        x: summary_x,
                        y: y + px(3.),
                    },
                    size: size(summary_w, (row_height - px(6.)).max(px(6.))),
                };
                window.paint_quad(quad(
                    mark,
                    px(1.),
                    pane.palette.danger,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            } else if shows_minor_blue && pane.model.whitespace_only[row] {
                let mark = Bounds {
                    origin: Point {
                        x: summary_x,
                        y: y + px(4.),
                    },
                    size: size(px(3.), (row_height - px(8.)).max(px(4.))),
                };
                window.paint_quad(quad(
                    mark,
                    px(1.),
                    pane.palette.minor_tint.accent,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            } else if pane.highlight_whitespace_delta
                && !minor_ignored
                && pane.model.whitespace_only[row]
            {
                let top = y + px(4.);
                let first = Bounds {
                    origin: Point {
                        x: summary_x,
                        y: top,
                    },
                    size: size(summary_w, px(5.)),
                };
                window.paint_quad(quad(
                    first,
                    px(0.),
                    pane.palette.diff_kinds.whitespace.accent,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
                let second = Bounds {
                    origin: Point {
                        x: summary_x + px(4.),
                        y: top + px(9.),
                    },
                    size: size(summary_w - px(4.), px(5.)),
                };
                window.paint_quad(quad(
                    second,
                    px(0.),
                    pane.palette.diff_kinds.whitespace.accent,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            } else if pane.model.changed[row] && !minor_ignored {
                let mark = Bounds {
                    origin: Point {
                        x: summary_x,
                        y: y + px(4.),
                    },
                    size: size(px(3.), (row_height - px(8.)).max(px(4.))),
                };
                let accent = kind_tint
                    .map(|tint| tint.accent)
                    .unwrap_or_else(|| pane.palette.side_color(pane.side));
                window.paint_quad(quad(
                    mark,
                    px(1.),
                    accent,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            }

            // Gutter line number (1-based).
            if pane.show_line_numbers {
                let number = SharedString::from(format!("{:>5}", line_idx + 1));
                let number_run = run(number.len(), &font, pane.palette.gutter_fg, None);
                let shaped = window.text_system().shape_line(
                    number,
                    px(pane.font_size),
                    &[number_run],
                    None,
                );
                let _ = shaped.paint(
                    Point {
                        x: bounds.origin.x + px(SUMMARY_WIDTH) + px(2.),
                        y,
                    },
                    row_h,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }

            let Some(line) = pane.lines[pane.side].get(line_idx) else {
                continue;
            };
            let selection_bounds = pane
                .text_selection
                .filter(|selection| selection.side == pane.side)
                .map(|selection| selection.bounds());
            let line_chars = line.chars().count();
            let selection_range = selection_bounds.and_then(|(start, end)| {
                (row >= start.row && row <= end.row).then(|| {
                    let start_col = if row == start.row {
                        start.col.min(line_chars)
                    } else {
                        0
                    };
                    let end_col = if row == end.row {
                        end.col.min(line_chars)
                    } else {
                        line_chars
                    };
                    (start_col, end_col)
                })
            });
            let conflict = pane.model.conflict[row];
            let row_kind = pane
                .model
                .row_kinds
                .get(row)
                .copied()
                .unwrap_or(RowDiffKind::Unchanged);
            let minor_ignored = pane.ignore_minor && pane.model.whitespace_only[row] && !conflict;
            let effective_kind =
                if row_kind == RowDiffKind::Whitespace && !pane.highlight_whitespace_delta {
                    RowDiffKind::Modified
                } else {
                    row_kind
                };
            let shows_minor_blue =
                pane.minor_blue && !minor_ignored && pane.model.whitespace_only[row] && !conflict;
            let fine = if shows_minor_blue {
                pane.palette.minor_fine
            } else {
                pane.palette.fine_highlight(effective_kind, conflict)
            };
            let line_refs = [
                pane.lines[0].as_slice(),
                pane.lines[1].as_slice(),
                pane.lines[2].as_slice(),
            ];
            let (ranges, markers) = if minor_ignored {
                (Vec::new(), Vec::new())
            } else {
                highlight_for(
                    &pane.model.rows[row],
                    pane.side,
                    pane.fine_mode,
                    Some(&line_refs),
                )
            };
            if line.is_empty() {
                if selection_bounds.is_some_and(|(start, end)| row >= start.row && row <= end.row) {
                    window.paint_quad(quad(
                        Bounds {
                            origin: Point {
                                x: text_x,
                                y: y + px(2.),
                            },
                            size: size(px(2.), row_h - px(4.)),
                        },
                        px(1.),
                        pane.palette.editor_selection,
                        px(0.),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                }
                paint_fine_markers(
                    window,
                    FineMarkers {
                        font: &font,
                        font_size: pane.font_size,
                        text: line,
                        markers: &markers,
                        base_char: 0,
                        seg_chars: 0,
                        line_chars: 0,
                        is_last_segment: true,
                        x: text_x,
                        y,
                        height: ROW_HEIGHT,
                        color: fine.underline,
                    },
                );
                continue;
            }
            let row_syntax: &[SyntaxSpan] = pane
                .syntax_lines
                .as_deref()
                .and_then(|lines| lines.get(line_idx))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let find_ranges: &[(usize, usize)] =
                pane.find_matches.get(row).map(Vec::as_slice).unwrap_or(&[]);
            if let Some(wrapper) = wrapper.as_mut() {
                let segments = wrapped_segments(wrapper, line, wrap_width);
                for (seg_idx, seg) in segments.iter().enumerate() {
                    let seg_text = &line[seg.clone()];
                    let display = if pane.show_whitespace {
                        whitespace_display(seg_text)
                    } else {
                        seg_text.to_owned()
                    };
                    if display.is_empty() {
                        continue;
                    }
                    let base_chars = line[..seg.start].chars().count();
                    let seg_chars = seg_text.chars().count();
                    let seg_y = y + px(seg_idx as f32 * ROW_HEIGHT);
                    if let Some((sel_start, sel_end)) = selection_range {
                        let sel_ranges = [(sel_start, sel_end)];
                        paint_char_highlights(
                            window,
                            CharHighlights {
                                font: &font,
                                font_size: pane.font_size,
                                text: seg_text,
                                ranges: &sel_ranges,
                                base_char: base_chars,
                                x: text_x,
                                y: seg_y,
                                height: ROW_HEIGHT,
                                color: pane.palette.editor_selection,
                            },
                        );
                    }
                    let seg_ranges: Vec<(usize, usize)> = ranges
                        .iter()
                        .filter_map(|&(start, end)| {
                            if end <= base_chars || start >= base_chars + seg_chars {
                                return None;
                            }
                            Some((
                                start.saturating_sub(base_chars),
                                (end - base_chars).min(seg_chars),
                            ))
                        })
                        .collect();
                    paint_char_highlights(
                        window,
                        CharHighlights {
                            font: &font,
                            font_size: pane.font_size,
                            text: seg_text,
                            ranges: find_ranges,
                            base_char: base_chars,
                            x: text_x,
                            y: seg_y,
                            height: ROW_HEIGHT,
                            color: pane.palette.find_bg,
                        },
                    );
                    let seg_syntax = slice_syntax_spans(row_syntax, base_chars, seg_chars);
                    let runs = build_styled_runs(
                        &display,
                        &seg_syntax,
                        &seg_ranges,
                        &font,
                        pane.palette.fg,
                        &pane.palette.syntax,
                        fine,
                    );
                    let shaped = window.text_system().shape_line(
                        SharedString::from(display),
                        px(pane.font_size),
                        &runs,
                        None,
                    );
                    let _ = shaped.paint(
                        Point {
                            x: text_x,
                            y: seg_y,
                        },
                        row_h,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                    paint_fine_markers(
                        window,
                        FineMarkers {
                            font: &font,
                            font_size: pane.font_size,
                            text: seg_text,
                            markers: &markers,
                            base_char: base_chars,
                            seg_chars,
                            line_chars,
                            is_last_segment: seg_idx + 1 == segments.len(),
                            x: text_x,
                            y: seg_y,
                            height: ROW_HEIGHT,
                            color: fine.underline,
                        },
                    );
                }
            } else {
                if let Some((sel_start, sel_end)) = selection_range {
                    let sel_ranges = [(sel_start, sel_end)];
                    paint_char_highlights(
                        window,
                        CharHighlights {
                            font: &font,
                            font_size: pane.font_size,
                            text: line,
                            ranges: &sel_ranges,
                            base_char: 0,
                            x: text_x,
                            y,
                            height: ROW_HEIGHT,
                            color: pane.palette.editor_selection,
                        },
                    );
                }
                paint_char_highlights(
                    window,
                    CharHighlights {
                        font: &font,
                        font_size: pane.font_size,
                        text: line,
                        ranges: find_ranges,
                        base_char: 0,
                        x: text_x,
                        y,
                        height: ROW_HEIGHT,
                        color: pane.palette.find_bg,
                    },
                );
                let display = if pane.show_whitespace {
                    whitespace_display(line)
                } else {
                    line.clone()
                };
                let runs = build_styled_runs(
                    &display,
                    row_syntax,
                    &ranges,
                    &font,
                    pane.palette.fg,
                    &pane.palette.syntax,
                    fine,
                );
                let shaped = window.text_system().shape_line(
                    SharedString::from(display),
                    px(pane.font_size),
                    &runs,
                    None,
                );
                let _ = shaped.paint(
                    Point { x: text_x, y },
                    row_h,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                paint_fine_markers(
                    window,
                    FineMarkers {
                        font: &font,
                        font_size: pane.font_size,
                        text: line,
                        markers: &markers,
                        base_char: 0,
                        seg_chars: line_chars,
                        line_chars,
                        is_last_segment: true,
                        x: text_x,
                        y,
                        height: ROW_HEIGHT,
                        color: fine.underline,
                    },
                );
            }
        }

        if let Some(geom) = vertical_scrollbar(bounds, metrics.total_height(), pane.scroll_y) {
            paint_scrollbar(&geom, true, &pane.palette, window);
        }
        if !pane.wrap {
            let content_w = pane.wrap_store.borrow().side_content_widths[pane.side.min(2)];
            if let Some(geom) = horizontal_scrollbar(bounds, content_w, pane.h_offset) {
                paint_scrollbar(&geom, false, &pane.palette, window);
            }
        }
    });
}

pub struct OverviewPaint {
    pub marks: Vec<(usize, u8)>,
    /// Visible moved block pairs (display row indexes) connected in the overview.
    pub links: Vec<(usize, usize)>,
    pub metrics: crate::row_metrics::RowMetrics,
    pub scroll_y: f32,
    pub viewport_height: f32,
    pub bounds_cell: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub palette: Palette,
}

pub fn render_overview(overview: OverviewPaint) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| paint_overview(&overview, bounds, window),
    )
    .size_full()
    .into_any_element()
}

fn paint_overview(overview: &OverviewPaint, bounds: Bounds<Pixels>, window: &mut Window) {
    overview.bounds_cell.borrow_mut().replace(bounds);
    let total = overview.metrics.total_height().max(1.0);
    let top = bounds.origin.y;
    let height = bounds.size.height.max(px(1.));
    window.paint_quad(quad(
        bounds,
        px(0.),
        overview.palette.overview_bg,
        px(0.),
        transparent_black(),
        BorderStyle::default(),
    ));

    // Moved block pairing links across the overview gutter.
    let link_color = overview.palette.overview_link;
    for (source, dest) in &overview.links {
        let y1 = top + px((overview.metrics.row_top(*source) / total) * height.as_f32());
        let y2 = top + px((overview.metrics.row_top(*dest) / total) * height.as_f32());
        let link_top = y1.min(y2);
        let link_height = (y1.max(y2) - link_top).max(px(2.));
        let link = Bounds {
            origin: Point {
                x: bounds.origin.x + bounds.size.width * 0.5 - px(1.),
                y: link_top,
            },
            size: size(px(2.), link_height),
        };
        window.paint_quad(quad(
            link,
            px(1.),
            link_color,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }

    // Changed/conflict ticks (sampled down for very large files).
    let mark_count = overview.marks.len();
    let step = (mark_count / 2000).max(1);
    for (row, kind) in overview.marks.iter().step_by(step) {
        let y = top + px((overview.metrics.row_top(*row) / total) * height.as_f32());
        let color = if *kind == 2 {
            overview.palette.overview_conflict
        } else {
            overview.palette.overview_mark
        };
        let tick = Bounds {
            origin: Point {
                x: bounds.origin.x + px(3.),
                y,
            },
            size: size(bounds.size.width - px(6.), px(2.)),
        };
        window.paint_quad(quad(
            tick,
            px(1.),
            color,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }

    // Viewport indicator (variable row heights make the scroll offset the
    // only accurate source for the top and height of the visible slice).
    let view_top = top + px((overview.scroll_y.clamp(0.0, total) / total) * height.as_f32());
    let view_height =
        px(((overview.viewport_height / total) * height.as_f32()).clamp(6.0, height.as_f32()));
    let view = Bounds {
        origin: Point {
            x: bounds.origin.x + px(1.),
            y: view_top,
        },
        size: size(bounds.size.width - px(2.), view_height),
    };
    window.paint_quad(quad(
        view,
        px(2.),
        tint(overview.palette.fg, 0.10),
        px(1.),
        overview.palette.border,
        BorderStyle::default(),
    ));
}

#[derive(Clone)]
pub struct OutputPaint {
    pub model: Rc<OutputModel>,
    pub scroll_y: f32,
    pub h_offset: f32,
    pub current_group: Option<usize>,
    pub current_output_row: Option<usize>,
    pub show_whitespace: bool,
    pub wrap: bool,
    pub wrap_store: Rc<RefCell<OutputWrapStore>>,
    pub find_matches: Rc<OutputRowMatches>,
    pub syntax_lines: Option<Arc<Vec<Vec<SyntaxSpan>>>>,
    pub editor_focused: bool,
    pub selection: Option<(EditorPos, EditorPos)>,
    pub cursor: EditorPos,
    pub font_family: SharedString,
    pub font_size: f32,
    pub palette: Palette,
    pub bounds_cell: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub visible_cell: Rc<Cell<usize>>,
}

/// Horizontal advance of `text[..col]` in the output monospace font.
fn prefix_width(
    window: &mut Window,
    font: &Font,
    font_size: f32,
    text: &str,
    col: usize,
) -> Pixels {
    if col == 0 || text.is_empty() {
        return px(0.);
    }
    let col = clamp_col(text, col);
    if col == 0 {
        return px(0.);
    }
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(font_size),
        &[run(text.len(), font, transparent_black(), None)],
        None,
    );
    shaped.split_at(col).0.width()
}

struct CharHighlights<'a> {
    font: &'a Font,
    font_size: f32,
    text: &'a str,
    ranges: &'a [(usize, usize)],
    base_char: usize,
    x: Pixels,
    y: Pixels,
    height: f32,
    color: Hsla,
}

fn paint_char_highlights(window: &mut Window, highlight: CharHighlights<'_>) {
    let CharHighlights {
        font,
        font_size,
        text,
        ranges,
        base_char,
        x,
        y,
        height,
        color,
    } = highlight;
    if ranges.is_empty() || text.is_empty() {
        return;
    }
    let seg_chars = text.chars().count();
    let mut offsets: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
    offsets.push(text.len());
    for &(start, end) in ranges {
        if end <= base_char || start >= base_char + seg_chars {
            continue;
        }
        let local_start = start.saturating_sub(base_char).min(seg_chars);
        let local_end = end.saturating_sub(base_char).min(seg_chars);
        if local_start >= local_end {
            continue;
        }
        let byte_start = offsets[local_start];
        let byte_end = offsets[local_end];
        let x0 = prefix_width(window, font, font_size, text, byte_start);
        let x1 = prefix_width(window, font, font_size, text, byte_end);
        window.paint_quad(quad(
            Bounds {
                origin: Point {
                    x: x + x0,
                    y: y + px(2.),
                },
                size: size((x1 - x0).max(px(2.)), px((height - 4.).max(2.))),
            },
            px(1.),
            color,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
}

struct FineMarkers<'a> {
    font: &'a Font,
    font_size: f32,
    text: &'a str,
    markers: &'a [usize],
    base_char: usize,
    seg_chars: usize,
    line_chars: usize,
    is_last_segment: bool,
    x: Pixels,
    y: Pixels,
    height: f32,
    color: Hsla,
}

fn marker_in_segment(
    marker: usize,
    base_char: usize,
    seg_chars: usize,
    line_chars: usize,
    is_last_segment: bool,
) -> bool {
    let seg_end = base_char + seg_chars;
    marker >= base_char
        && marker <= seg_end
        && (marker < seg_end || (is_last_segment && marker == line_chars))
}

fn paint_fine_markers(window: &mut Window, markers: FineMarkers<'_>) {
    let FineMarkers {
        font,
        font_size,
        text,
        markers,
        base_char,
        seg_chars,
        line_chars,
        is_last_segment,
        x,
        y,
        height,
        color,
    } = markers;
    if markers.is_empty() {
        return;
    }
    let offsets: Vec<usize> = text
        .char_indices()
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .collect();
    for &marker in markers {
        if !marker_in_segment(marker, base_char, seg_chars, line_chars, is_last_segment) {
            continue;
        }
        let local = marker - base_char;
        let byte = offsets.get(local).copied().unwrap_or(text.len());
        let x0 = prefix_width(window, font, font_size, text, byte);
        window.paint_quad(quad(
            Bounds {
                origin: Point {
                    x: x + x0 - px(1.),
                    y: y + px(3.),
                },
                size: size(px(2.), px((height - 6.).max(2.))),
            },
            px(1.),
            color,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
    }
}

/// Byte column nearest to `rel_x` (relative to the output text origin).
pub fn col_for_x(
    family: &SharedString,
    font_size: f32,
    text: &str,
    rel_x: Pixels,
    window: &mut Window,
) -> usize {
    if text.is_empty() || rel_x <= px(0.) {
        return 0;
    }
    let font = mono_font(family);
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(font_size),
        &[run(text.len(), &font, transparent_black(), None)],
        None,
    );
    if rel_x >= shaped.width() {
        return text.len();
    }
    let x = rel_x.as_f32();
    let mut best_col = 0usize;
    let mut best_dist = x.abs();
    for (idx, _) in text
        .char_indices()
        .chain(std::iter::once((text.len(), '\0')))
    {
        if idx == 0 {
            continue;
        }
        let width = shaped.split_at(idx).0.width().as_f32();
        let dist = (width - x).abs();
        if dist < best_dist {
            best_dist = dist;
            best_col = idx;
        }
    }
    best_col
}

/// Byte column for a point inside a wrapped output row (`rel_y` relative to
/// the row's top, `rel_x` relative to the text origin).
pub fn wrapped_col_for_point(
    family: &SharedString,
    font_size: f32,
    text: &str,
    wrap_width: Pixels,
    rel_y: f32,
    rel_x: Pixels,
    window: &mut Window,
) -> usize {
    let mut wrapper = make_wrapper(window, family, font_size);
    let segments = wrapped_segments(&mut wrapper, text, wrap_width);
    let seg_idx = ((rel_y.max(0.0) / ROW_HEIGHT).floor() as usize).min(segments.len() - 1);
    let seg = segments[seg_idx].clone();
    let seg_text = &text[seg.clone()];
    seg.start + col_for_x(family, font_size, seg_text, rel_x, window)
}

pub fn render_output_pane(output: OutputPaint) -> AnyElement {
    let prepaint_output_paint = output.clone();
    canvas(
        move |bounds, window, cx| prepaint_output(&prepaint_output_paint, bounds, window, cx),
        move |bounds, metrics, window, cx| paint_output(&output, &metrics, bounds, window, cx),
    )
    .size_full()
    .into_any_element()
}

fn source_marker(
    group: &crate::view_model::GroupMeta,
    row_source: Option<Side>,
    conflict: bool,
    edited: bool,
) -> Option<(&'static str, bool)> {
    // Returns (marker text, danger-colored placeholder).
    if conflict {
        return Some(("?", true));
    }
    if edited {
        return Some(("m", false));
    }
    if group.kind == GroupKind::Stable {
        return None;
    }
    let side = group.chosen.first().copied().or(row_source)?;
    Some((side.label(), false))
}

fn paint_output(
    output: &OutputPaint,
    metrics: &crate::row_metrics::RowMetrics,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    output.bounds_cell.borrow_mut().replace(bounds);
    let row_h = px(ROW_HEIGHT);
    let visible = metrics.visible_rows(output.scroll_y, bounds.size.height.as_f32());
    output.visible_cell.set(visible.len().max(1));

    let font = mono_font(&output.font_family);
    let text_x = bounds.origin.x + px(30.) - px(if output.wrap { 0.0 } else { output.h_offset });
    let wrap_width = px(output_wrap_width(bounds.size.width.as_f32()));
    let palette = &output.palette;
    let selection_range = output.selection;

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(quad(
            bounds,
            px(0.),
            palette.output_bg,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
        let mut wrapper = output
            .wrap
            .then(|| make_wrapper(window, &output.font_family, output.font_size));
        for row_idx in visible.clone() {
            let row = &output.model.rows[row_idx];
            let y = bounds.origin.y + px(metrics.row_top(row_idx) - output.scroll_y);
            let row_height = px(metrics.row_height(row_idx));
            let row_bounds = Bounds {
                origin: Point {
                    x: bounds.origin.x,
                    y,
                },
                size: size(bounds.size.width, row_height),
            };
            let group = &output.model.groups[row.group];
            let mut bg = palette.output_bg;
            if row.placeholder && row.conflict {
                bg = palette.conflict_bg;
            } else if row.edited {
                bg = palette.edited_bg;
            }
            if output.current_group == Some(row.group) {
                bg = palette.selection_bg;
            }
            if output.current_output_row == Some(row_idx) {
                bg = palette.current_bg;
            }
            window.paint_quad(quad(
                row_bounds,
                px(0.),
                bg,
                px(0.),
                transparent_black(),
                BorderStyle::default(),
            ));

            // Source bar on the left of the row.
            let bar_color = if row.conflict {
                palette.danger
            } else if row.edited {
                palette.warning
            } else {
                match row.source {
                    Some(Side::A) => palette.side_a,
                    Some(Side::B) => palette.side_b,
                    Some(Side::C) => palette.side_c,
                    None => palette.muted_fg,
                }
            };
            let bar = Bounds {
                origin: Point {
                    x: bounds.origin.x,
                    y,
                },
                size: size(px(4.), row_height),
            };
            window.paint_quad(quad(
                bar,
                px(0.),
                bar_color,
                px(0.),
                transparent_black(),
                BorderStyle::default(),
            ));

            // Group separator at the first row of non-stable groups.
            if output.model.group_first_row(row.group) == row_idx && group.kind != GroupKind::Stable
            {
                let sep = Bounds {
                    origin: Point {
                        x: bounds.origin.x + px(4.),
                        y,
                    },
                    size: size(bounds.size.width - px(4.), px(1.)),
                };
                window.paint_quad(quad(
                    sep,
                    px(0.),
                    palette.border,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            }

            // Marker column (A/B/C, m, ?).
            if let Some((marker, is_conflict)) =
                source_marker(group, row.source, row.conflict, row.edited)
            {
                let marker_text = SharedString::from(marker);
                let color = if is_conflict {
                    palette.danger
                } else if row.edited {
                    palette.warning
                } else {
                    palette.accent
                };
                let marker_run = run(marker_text.len(), &font, color, None);
                let shaped = window.text_system().shape_line(
                    marker_text,
                    px(output.font_size),
                    &[marker_run],
                    None,
                );
                let _ = shaped.paint(
                    Point {
                        x: bounds.origin.x + px(8.),
                        y,
                    },
                    row_h,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }

            let segments: Vec<Range<usize>> = match wrapper.as_mut() {
                Some(wrapper) => wrapped_segments(wrapper, &row.text, wrap_width),
                None => single_segment(row.text.len()),
            };

            // Selection highlight for this row (per wrapped segment).
            if let Some((sel_start, sel_end)) = selection_range
                && row_idx >= sel_start.row
                && row_idx <= sel_end.row
            {
                let start_col = if row_idx == sel_start.row {
                    clamp_col(&row.text, sel_start.col)
                } else {
                    0
                };
                let end_col = if row_idx == sel_end.row {
                    clamp_col(&row.text, sel_end.col)
                } else {
                    row.text.len()
                };
                if row.text.is_empty() {
                    window.paint_quad(quad(
                        Bounds {
                            origin: Point {
                                x: text_x,
                                y: y + px(2.),
                            },
                            size: size(px(2.), row_h - px(4.)),
                        },
                        px(1.),
                        palette.editor_selection,
                        px(0.),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                }
                for (seg_idx, seg) in segments.iter().enumerate() {
                    if row.text.is_empty() {
                        break;
                    }
                    let inter_start = start_col.max(seg.start);
                    let inter_end = end_col.min(seg.end);
                    if inter_start >= inter_end {
                        continue;
                    }
                    let seg_text = &row.text[seg.clone()];
                    let local_start = inter_start - seg.start;
                    let local_end = inter_end - seg.start;
                    let start_x =
                        prefix_width(window, &font, output.font_size, seg_text, local_start);
                    let end_x = prefix_width(window, &font, output.font_size, seg_text, local_end);
                    let sel = Bounds {
                        origin: Point {
                            x: text_x + start_x,
                            y: y + px(seg_idx as f32 * ROW_HEIGHT + 2.),
                        },
                        size: size((end_x - start_x).max(px(2.)), row_h - px(4.)),
                    };
                    window.paint_quad(quad(
                        sel,
                        px(1.),
                        palette.editor_selection,
                        px(0.),
                        transparent_black(),
                        BorderStyle::default(),
                    ));
                }
            }

            // Text (possibly wrapped into multiple visual segments).
            let find_ranges: &[(usize, usize)] = output
                .find_matches
                .get(row_idx)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let row_syntax: &[SyntaxSpan] = if row.placeholder || row.conflict {
                &[]
            } else {
                output
                    .syntax_lines
                    .as_deref()
                    .and_then(|lines| lines.get(row_idx))
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
            };
            for (seg_idx, seg) in segments.iter().enumerate() {
                let seg_text = &row.text[seg.clone()];
                if seg_text.is_empty() {
                    continue;
                }
                let seg_base_char = row.text[..seg.start].chars().count();
                let seg_y = y + px(seg_idx as f32 * ROW_HEIGHT);
                paint_char_highlights(
                    window,
                    CharHighlights {
                        font: &font,
                        font_size: output.font_size,
                        text: seg_text,
                        ranges: find_ranges,
                        base_char: seg_base_char,
                        x: text_x,
                        y: seg_y,
                        height: ROW_HEIGHT,
                        color: palette.find_bg,
                    },
                );
                let display = if output.show_whitespace && !row.placeholder {
                    whitespace_display(seg_text)
                } else {
                    seg_text.to_owned()
                };
                if display.is_empty() {
                    continue;
                }
                let color = if row.conflict {
                    palette.danger
                } else if row.placeholder {
                    palette.muted_fg
                } else {
                    palette.fg
                };
                let seg_chars = seg_text.chars().count();
                let seg_syntax = slice_syntax_spans(row_syntax, seg_base_char, seg_chars);
                let runs = build_styled_runs(
                    &display,
                    &seg_syntax,
                    &[],
                    &font,
                    color,
                    &palette.syntax,
                    palette.fine_highlight(RowDiffKind::Modified, row.conflict),
                );
                let shaped = window.text_system().shape_line(
                    SharedString::from(display),
                    px(output.font_size),
                    &runs,
                    None,
                );
                let _ = shaped.paint(
                    Point {
                        x: text_x,
                        y: seg_y,
                    },
                    row_h,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
        }

        // Caret on its own after text so it stays visible over glyphs.
        if output.editor_focused
            && output.cursor.row >= visible.start
            && output.cursor.row < visible.end
            && let Some(row) = output.model.rows.get(output.cursor.row)
        {
            let row_idx = output.cursor.row;
            let y = bounds.origin.y + px(metrics.row_top(row_idx) - output.scroll_y);
            let segments: Vec<Range<usize>> = match wrapper.as_mut() {
                Some(wrapper) => wrapped_segments(wrapper, &row.text, wrap_width),
                None => single_segment(row.text.len()),
            };
            let col = clamp_col(&row.text, output.cursor.col);
            let mut seg_idx = 0usize;
            let mut local_col = 0usize;
            for (idx, seg) in segments.iter().enumerate() {
                seg_idx = idx;
                let is_last = idx + 1 == segments.len();
                if col < seg.end || is_last || seg.is_empty() {
                    local_col = col.saturating_sub(seg.start).min(seg.len());
                    break;
                }
            }
            let seg = &segments[seg_idx];
            let seg_text = &row.text[seg.clone()];
            let caret_x =
                text_x + prefix_width(window, &font, output.font_size, seg_text, local_col);
            let caret = Bounds {
                origin: Point {
                    x: caret_x,
                    y: y + px(seg_idx as f32 * ROW_HEIGHT + 2.),
                },
                size: size(px(2.), row_h - px(4.)),
            };
            window.paint_quad(quad(
                caret,
                px(0.),
                palette.caret,
                px(0.),
                transparent_black(),
                BorderStyle::default(),
            ));
        }

        if let Some(geom) = vertical_scrollbar(bounds, metrics.total_height(), output.scroll_y) {
            paint_scrollbar(&geom, true, palette, window);
        }
        if !output.wrap {
            let content_w = output.wrap_store.borrow().content_width;
            if let Some(geom) = horizontal_scrollbar(bounds, content_w, output.h_offset) {
                paint_scrollbar(&geom, false, palette, window);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_palette() -> Palette {
        let c = parse_hex_color("#010203").expect("valid color");
        Palette {
            bg: c,
            fg: c,
            muted_fg: c,
            border: c,
            accent: c,
            danger: c,
            warning: c,
            side_a: c,
            side_b: c,
            side_c: c,
            gutter_fg: c,
            selection_bg: c,
            current_bg: c,
            conflict_bg: c,
            a_bg: c,
            b_bg: c,
            c_bg: c,
            filler_bg: c,
            output_bg: c,
            edited_bg: c,
            ws_delta_bg: c,
            editor_selection: c,
            caret: c,
            find_bg: c,
            syntax: SyntaxPalette::for_mode(true),
            diff_kinds: DiffKindPalette::for_mode(true),
            fine_highlights: FineHighlightPalette::for_mode(true),
            minor_tint: minor_tint(true),
            minor_fine: minor_fine(true),
            overview_bg: c,
            overview_mark: c,
            overview_conflict: c,
            overview_link: c,
            uniform_diff_bg: None,
        }
    }

    #[test]
    fn styled_runs_compose_syntax_fine_diff_and_unicode_bytes() {
        let palette = solid_palette();
        let font = mono_font(&SharedString::from("monospace"));
        let base_fg = parse_hex_color("#111111").unwrap();
        let fine = FineHighlight {
            bg: parse_hex_color("#222222").unwrap(),
            underline: parse_hex_color("#333333").unwrap(),
            fg: parse_hex_color("#444444").unwrap(),
        };
        let text = "let 变量 = \"值\";";
        let syntax = vec![
            SyntaxSpan {
                start: 0,
                end: 3,
                kind: SyntaxKind::Keyword,
            },
            SyntaxSpan {
                start: 4,
                end: 6,
                kind: SyntaxKind::Type,
            },
            SyntaxSpan {
                start: 9,
                end: 12,
                kind: SyntaxKind::String,
            },
        ];
        let runs = build_styled_runs(
            text,
            &syntax,
            &[(1, 5)],
            &font,
            base_fg,
            &palette.syntax,
            fine,
        );
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), text.len());
        let expected_underline = UnderlineStyle {
            thickness: px(2.),
            color: Some(fine.underline),
            wavy: false,
        };
        assert!(runs.iter().any(|run| {
            run.color == palette.syntax.keyword
                && run.background_color.is_none()
                && run.underline.is_none()
        }));
        assert!(runs.iter().any(|run| {
            run.color == fine.fg
                && run.background_color == Some(fine.bg)
                && run.underline == Some(expected_underline)
                && run.len == "et 变".len()
        }));
        assert!(runs.iter().any(|run| {
            run.color == palette.syntax.type_name
                && run.background_color.is_none()
                && run.len == "量".len()
        }));
        assert!(
            runs.iter().any(|run| {
                run.color == palette.syntax.string && run.background_color.is_none()
            })
        );
        assert!(runs.iter().all(|run| {
            run.background_color != Some(fine.bg)
                || (run.color == fine.fg && run.underline == Some(expected_underline))
        }));
    }

    #[test]
    fn styled_runs_follow_whitespace_display_and_wrapped_slices() {
        let palette = solid_palette();
        let font = mono_font(&SharedString::from("monospace"));
        let spans = vec![
            SyntaxSpan {
                start: 2,
                end: 5,
                kind: SyntaxKind::Keyword,
            },
            SyntaxSpan {
                start: 6,
                end: 9,
                kind: SyntaxKind::String,
            },
        ];
        let sliced = slice_syntax_spans(&spans, 3, 4);
        assert_eq!(
            sliced,
            vec![
                SyntaxSpan {
                    start: 0,
                    end: 2,
                    kind: SyntaxKind::Keyword
                },
                SyntaxSpan {
                    start: 3,
                    end: 4,
                    kind: SyntaxKind::String
                }
            ]
        );
        let display = whitespace_display("a\tb c");
        assert_eq!(display.chars().count(), "a\tb c".chars().count());
        let runs = build_styled_runs(
            &display,
            &[SyntaxSpan {
                start: 2,
                end: 3,
                kind: SyntaxKind::Keyword,
            }],
            &[],
            &font,
            palette.fg,
            &palette.syntax,
            palette.fine_highlight(RowDiffKind::Modified, false),
        );
        assert_eq!(runs.iter().map(|run| run.len).sum::<usize>(), display.len());
        assert!(runs.iter().any(|run| run.color == palette.syntax.keyword));
    }

    #[test]
    fn fine_highlight_palette_is_strong_and_maps_row_kinds() {
        for dark in [false, true] {
            let p = FineHighlightPalette::for_mode(dark);
            let all = [
                p.added,
                p.removed,
                p.modified,
                p.moved,
                p.whitespace,
                p.conflict,
            ];
            for item in all {
                assert!(item.bg.a >= 0.25 && item.bg.a <= 0.60);
                assert_eq!(item.underline.a, 1.0);
                assert_eq!(item.fg.a, 1.0);
            }
            assert_ne!(p.added.bg, p.removed.bg);
            assert_ne!(p.added.bg, p.modified.bg);
            assert_ne!(p.modified.bg, p.moved.bg);
            assert_ne!(p.modified.bg, p.conflict.bg);
            assert_eq!(p.for_row(RowDiffKind::Added, false), p.added);
            assert_eq!(p.for_row(RowDiffKind::Removed, false), p.removed);
            assert_eq!(p.for_row(RowDiffKind::Modified, false), p.modified);
            assert_eq!(p.for_row(RowDiffKind::Moved, false), p.moved);
            assert_eq!(p.for_row(RowDiffKind::Whitespace, false), p.whitespace);
            assert_eq!(p.for_row(RowDiffKind::Modified, true), p.conflict);
        }
    }

    #[test]
    fn fine_marker_segments_assign_boundaries_once() {
        assert!(marker_in_segment(0, 0, 4, 8, false));
        assert!(!marker_in_segment(4, 0, 4, 8, false));
        assert!(marker_in_segment(4, 4, 4, 8, false));
        assert!(marker_in_segment(8, 4, 4, 8, true));
        assert!(!marker_in_segment(8, 4, 4, 8, false));
        assert!(!marker_in_segment(9, 4, 4, 8, true));
    }

    #[test]
    fn parses_hex_colors_and_applies_overrides() {
        let rgb_color = parse_hex_color("#ff0080").unwrap();
        assert!((rgb_color.a - 1.0).abs() < 1e-6);
        let rgba_color = parse_hex_color("#11223380").unwrap();
        assert!((rgba_color.a - 128.0 / 255.0).abs() < 1e-4);
        assert!(parse_hex_color("ff0080").is_none());
        assert!(parse_hex_color("#gg0000").is_none());

        let mut custom = BTreeMap::new();
        custom.insert("side_b".to_owned(), "#ff0000".to_owned());
        custom.insert("diff_bg".to_owned(), "#00ff00".to_owned());
        custom.insert("conflict_bg".to_owned(), "#0000ffcc".to_owned());
        custom.insert("current_bg".to_owned(), "#112233".to_owned());
        custom.insert("ws_delta_bg".to_owned(), "#445566".to_owned());
        custom.insert("kind_added".to_owned(), "#102030".to_owned());
        custom.insert("fine_modified".to_owned(), "#405060".to_owned());
        custom.insert("overview_mark".to_owned(), "#aabbcc".to_owned());
        custom.insert("overview_conflict".to_owned(), "#bbccdd".to_owned());
        custom.insert("overview_link".to_owned(), "#ccddee".to_owned());
        let mut palette = solid_palette();
        apply_color_overrides(&mut palette, &custom);
        assert_eq!(palette.side_b, parse_hex_color("#ff0000").unwrap());
        // diff_bg overrides all changed-row backgrounds, including B's tint.
        assert_eq!(palette.a_bg, parse_hex_color("#00ff00").unwrap());
        assert_eq!(palette.b_bg, parse_hex_color("#00ff00").unwrap());
        assert_eq!(palette.c_bg, parse_hex_color("#00ff00").unwrap());
        assert_eq!(
            palette.uniform_diff_bg,
            Some(parse_hex_color("#00ff00").unwrap())
        );
        assert_eq!(palette.conflict_bg, parse_hex_color("#0000ffcc").unwrap());
        assert_eq!(palette.current_bg, parse_hex_color("#112233").unwrap());
        assert_eq!(palette.ws_delta_bg, parse_hex_color("#445566").unwrap());
        assert_eq!(
            palette.diff_kinds.whitespace.bg,
            parse_hex_color("#445566").unwrap()
        );
        assert_eq!(
            palette.diff_kinds.added.accent,
            parse_hex_color("#102030").unwrap()
        );
        assert_eq!(
            palette.fine_highlights.added.underline,
            parse_hex_color("#102030").unwrap()
        );
        assert_eq!(
            palette.fine_highlights.modified.underline,
            parse_hex_color("#405060").unwrap()
        );
        assert_eq!(palette.overview_mark, parse_hex_color("#aabbcc").unwrap());
        assert_eq!(
            palette.overview_conflict,
            parse_hex_color("#bbccdd").unwrap()
        );
        assert_eq!(palette.overview_link, parse_hex_color("#ccddee").unwrap());
        // Invalid values leave the palette untouched.
        let mut invalid = BTreeMap::new();
        invalid.insert("side_a".to_owned(), "not-a-color".to_owned());
        apply_color_overrides(&mut palette, &invalid);
        assert_eq!(palette.side_a, parse_hex_color("#010203").unwrap());
    }

    #[test]
    fn diff_kind_palette_has_distinct_light_and_dark_tints() {
        for dark in [false, true] {
            let palette = DiffKindPalette::for_mode(dark);
            let tints = [
                palette.added,
                palette.removed,
                palette.modified,
                palette.moved,
                palette.whitespace,
            ];
            for (idx, tint) in tints.iter().enumerate() {
                assert!(tint.bg.a > 0.05 && tint.bg.a < 0.35);
                for other in tints.iter().skip(idx + 1) {
                    assert_ne!(tint.accent, other.accent);
                }
            }
        }
        let palette = solid_palette();
        assert_eq!(
            palette.diff_kind_tint(RowDiffKind::Added),
            Some(palette.diff_kinds.added)
        );
        assert!(palette.diff_kind_tint(RowDiffKind::Unchanged).is_none());
    }
}
