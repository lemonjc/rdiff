//! Custom canvas painters for the aligned input panes, overview bar and merge
//! output pane.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Font, FontFeatures, FontStyle, FontWeight,
    Hsla, IndentAdjustment, IntoElement, LineFragment, LineWrapperHandle, Pixels, Point,
    SharedString, Styled as _, TextAlign, TextRun, Window, canvas, px, quad, size,
    transparent_black,
};
use rdiff_core::{GroupKind, Side};

use crate::editor::{EditorPos, clamp_col};
use crate::row_metrics::{InputWrapStore, OutputWrapStore};
use crate::search::{OutputRowMatches, SideRowMatches};
use crate::view_model::{InputModel, InputTextSelection, OutputModel, highlight_ranges, row_line};

pub use crate::row_metrics::ROW_HEIGHT;
const SCROLLBAR_THICKNESS: f32 = 8.0;
const MIN_SCROLLBAR_THUMB: f32 = 24.0;
const TEXT_PAD_RIGHT: f32 = 12.0;
pub const SUMMARY_WIDTH: f32 = 18.0;
pub const GUTTER_WIDTH: f32 = 46.0;
pub const TEXT_PAD: f32 = 8.0;
pub const OVERVIEW_WIDTH: f32 = 22.0;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Hsla,
    pub fg: Hsla,
    pub muted_fg: Hsla,
    pub border: Hsla,
    pub surface: Hsla,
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
    pub fine_bg: Hsla,
    pub filler_bg: Hsla,
    pub output_bg: Hsla,
    pub edited_bg: Hsla,
    pub ws_marker: Hsla,
    pub ws_delta_bg: Hsla,
    pub editor_selection: Hsla,
    pub caret: Hsla,
    pub find_bg: Hsla,
}

fn tint(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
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
    }
}

pub fn palette(cx: &App, custom: &BTreeMap<String, String>) -> Palette {
    let theme = cx.theme();
    let side_a = theme.muted_foreground;
    let side_b = theme.primary;
    let side_c = theme.success;
    let mut palette = Palette {
        bg: theme.background,
        fg: theme.foreground,
        muted_fg: theme.muted_foreground,
        border: theme.border,
        surface: theme.muted,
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
        fine_bg: tint(theme.warning, 0.38),
        filler_bg: tint(theme.muted_foreground, 0.07),
        output_bg: theme.background,
        edited_bg: tint(theme.warning, 0.12),
        ws_marker: tint(theme.warning, 0.95),
        ws_delta_bg: tint(theme.warning, 0.15),
        editor_selection: tint(theme.primary, 0.35),
        caret: theme.foreground,
        find_bg: tint(theme.warning, 0.55),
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
    TextRun {
        len,
        font: font.clone(),
        color,
        background_color: background,
        underline: None,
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

fn build_runs(
    display: &str,
    ranges: &[(usize, usize)],
    font: &Font,
    fg: Hsla,
    highlight: Hsla,
) -> Vec<TextRun> {
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for &(start, end) in ranges {
        if end <= start {
            continue;
        }
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    if merged.is_empty() {
        return vec![run(display.len(), font, fg, None)];
    }
    let mut offsets: Vec<usize> = display.char_indices().map(|(idx, _)| idx).collect();
    offsets.push(display.len());
    let char_count = offsets.len() - 1;
    let mut runs = Vec::new();
    let mut cursor = 0usize;
    for (start, end) in merged {
        let start = start.min(char_count);
        let end = end.min(char_count);
        if start > cursor {
            let len = offsets[start] - offsets[cursor];
            if len > 0 {
                runs.push(run(len, font, fg, None));
            }
            cursor = start;
        }
        if end > cursor {
            let len = offsets[end] - offsets[cursor];
            if len > 0 {
                runs.push(run(len, font, fg, Some(highlight)));
            }
            cursor = end;
        }
    }
    if cursor < char_count {
        let len = offsets[char_count] - offsets[cursor];
        if len > 0 {
            runs.push(run(len, font, fg, None));
        }
    }
    if runs.is_empty() {
        runs.push(run(display.len(), font, fg, None));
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
        let changed = store.recompute_combined(rows);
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
    pub lines: Rc<[Vec<String>; 3]>,
    pub side: usize,
    pub scroll_y: f32,
    pub h_offset: f32,
    pub current_row: Option<usize>,
    pub selection: Option<(usize, usize)>,
    pub text_selection: Option<InputTextSelection>,
    pub show_whitespace: bool,
    pub highlight_whitespace_delta: bool,
    pub show_line_numbers: bool,
    pub wrap: bool,
    pub wrap_store: Rc<RefCell<InputWrapStore>>,
    pub find_matches: Rc<SideRowMatches>,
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
        for row in visible {
            let y = bounds.origin.y + px(metrics.row_top(row) - pane.scroll_y);
            let row_height = px(metrics.row_height(row));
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
            let mut bg = pane.palette.bg;
            if pane.model.conflict[row] {
                bg = pane.palette.conflict_bg;
            } else if pane.model.changed[row] {
                if pane.highlight_whitespace_delta && pane.model.whitespace_only[row] {
                    bg = pane.palette.ws_delta_bg;
                } else {
                    bg = pane.palette.side_bg(pane.side);
                }
            }
            if in_selection {
                bg = pane.palette.selection_bg;
            }
            if pane.current_row == Some(row) {
                bg = pane.palette.current_bg;
            }
            window.paint_quad(quad(
                row_bounds,
                px(0.),
                bg,
                px(0.),
                transparent_black(),
                BorderStyle::default(),
            ));

            let Some(line_idx) = row_line(&pane.model.rows[row], pane.side) else {
                window.paint_quad(quad(
                    row_bounds,
                    px(0.),
                    pane.palette.filler_bg,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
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
            } else if pane.highlight_whitespace_delta && pane.model.whitespace_only[row] {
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
                    pane.palette.ws_marker,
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
                    pane.palette.ws_marker,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            } else if pane.model.changed[row] {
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
                    pane.palette.side_color(pane.side),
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
                continue;
            }
            let ranges = highlight_ranges(&pane.model.rows[row], pane.side);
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
                    let runs = build_runs(
                        &display,
                        &seg_ranges,
                        &font,
                        pane.palette.fg,
                        pane.palette.fine_bg,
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
                let runs = build_runs(
                    &display,
                    &ranges,
                    &font,
                    pane.palette.fg,
                    pane.palette.fine_bg,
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
        overview.palette.surface,
        px(0.),
        transparent_black(),
        BorderStyle::default(),
    ));

    // Changed/conflict ticks (sampled down for very large files).
    let mark_count = overview.marks.len();
    let step = (mark_count / 2000).max(1);
    for (row, kind) in overview.marks.iter().step_by(step) {
        let y = top + px((overview.metrics.row_top(*row) / total) * height.as_f32());
        let color = if *kind == 2 {
            overview.palette.danger
        } else {
            overview.palette.accent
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
                let text_run = run(display.len(), &font, color, None);
                let shaped = window.text_system().shape_line(
                    SharedString::from(display),
                    px(output.font_size),
                    &[text_run],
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
            surface: c,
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
            fine_bg: c,
            filler_bg: c,
            output_bg: c,
            edited_bg: c,
            ws_marker: c,
            ws_delta_bg: c,
            editor_selection: c,
            caret: c,
            find_bg: c,
        }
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
        let mut palette = solid_palette();
        apply_color_overrides(&mut palette, &custom);
        assert_eq!(palette.side_b, parse_hex_color("#ff0000").unwrap());
        // diff_bg overrides all changed-row backgrounds, including B's tint.
        assert_eq!(palette.a_bg, parse_hex_color("#00ff00").unwrap());
        assert_eq!(palette.b_bg, parse_hex_color("#00ff00").unwrap());
        assert_eq!(palette.c_bg, parse_hex_color("#00ff00").unwrap());
        assert_eq!(palette.conflict_bg, parse_hex_color("#0000ffcc").unwrap());
        assert_eq!(palette.current_bg, parse_hex_color("#112233").unwrap());
        assert_eq!(palette.ws_delta_bg, parse_hex_color("#445566").unwrap());
        // Invalid values leave the palette untouched.
        let mut invalid = BTreeMap::new();
        invalid.insert("side_a".to_owned(), "not-a-color".to_owned());
        apply_color_overrides(&mut palette, &invalid);
        assert_eq!(palette.side_a, parse_hex_color("#010203").unwrap());
    }
}
