//! Custom canvas painters for the aligned input panes, overview bar and merge
//! output pane.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, Font, FontFeatures, FontStyle, FontWeight,
    Hsla, IntoElement, Pixels, Point, SharedString, Styled as _, TextAlign, TextRun, Window,
    canvas, px, quad, size, transparent_black,
};
use rdiff_core::{GroupKind, Side};

use crate::editor::{EditorPos, clamp_col};
use crate::view_model::{InputModel, OutputModel, highlight_ranges, row_line};

pub const ROW_HEIGHT: f32 = 22.0;
pub const FONT_SIZE: f32 = 13.0;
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
}

fn tint(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
}

pub fn palette(cx: &App) -> Palette {
    let theme = cx.theme();
    let side_a = theme.muted_foreground;
    let side_b = theme.primary;
    let side_c = theme.success;
    Palette {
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
    }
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

pub struct InputPaint {
    pub model: Rc<InputModel>,
    pub lines: Rc<[Vec<String>; 3]>,
    pub side: usize,
    pub first_row: usize,
    pub h_offset: f32,
    pub current_row: Option<usize>,
    pub selection: Option<(usize, usize)>,
    pub show_whitespace: bool,
    pub highlight_whitespace_delta: bool,
    pub font_family: SharedString,
    pub palette: Palette,
    pub bounds_cell: Rc<RefCell<[Option<Bounds<Pixels>>; 3]>>,
    pub visible_cell: Rc<Cell<usize>>,
}

pub fn render_input_pane(pane: InputPaint) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| paint_input(&pane, bounds, window, cx),
    )
    .size_full()
    .into_any_element()
}

fn paint_input(pane: &InputPaint, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    pane.bounds_cell.borrow_mut()[pane.side] = Some(bounds);
    let row_h = px(ROW_HEIGHT);
    let visible = ((bounds.size.height / row_h).floor() as usize).max(1) + 1;
    pane.visible_cell.set(visible);

    let font = mono_font(&pane.font_family);
    let text_x =
        bounds.origin.x + px(SUMMARY_WIDTH) + px(GUTTER_WIDTH) + px(TEXT_PAD) - px(pane.h_offset);
    let total_rows = pane.model.rows.len();
    let end_row = (pane.first_row + visible).min(total_rows);

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(quad(
            bounds,
            px(0.),
            pane.palette.bg,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
        for row in pane.first_row..end_row {
            let y = bounds.origin.y + px((row - pane.first_row) as f32 * ROW_HEIGHT);
            let row_bounds = Bounds {
                origin: Point {
                    x: bounds.origin.x,
                    y,
                },
                size: size(bounds.size.width, row_h),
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
                    size: size(summary_w, row_h - px(6.)),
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
                    size: size(px(3.), row_h - px(8.)),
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
            let number = SharedString::from(format!("{:>5}", line_idx + 1));
            let number_run = run(number.len(), &font, pane.palette.gutter_fg, None);
            let shaped =
                window
                    .text_system()
                    .shape_line(number, px(FONT_SIZE), &[number_run], None);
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

            let Some(line) = pane.lines[pane.side].get(line_idx) else {
                continue;
            };
            if line.is_empty() {
                continue;
            }
            let display = if pane.show_whitespace {
                whitespace_display(line)
            } else {
                line.clone()
            };
            let ranges = highlight_ranges(&pane.model.rows[row], pane.side);
            let runs = build_runs(
                &display,
                &ranges,
                &font,
                pane.palette.fg,
                pane.palette.fine_bg,
            );
            let shaped = window.text_system().shape_line(
                SharedString::from(display),
                px(FONT_SIZE),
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
    });
}

pub struct OverviewPaint {
    pub marks: Vec<(usize, u8)>,
    pub row_count: usize,
    pub first_row: usize,
    pub visible_rows: usize,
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
    let total = overview.row_count.max(1) as f32;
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
        let y = top + px(*row as f32 / total * height.as_f32());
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

    // Viewport indicator.
    let view_top = top + px(overview.first_row as f32 / total * height.as_f32());
    let view_height = px((overview.visible_rows as f32 / total * height.as_f32()).max(6.));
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

pub struct OutputPaint {
    pub model: Rc<OutputModel>,
    pub first_row: usize,
    pub h_offset: f32,
    pub current_group: Option<usize>,
    pub current_output_row: Option<usize>,
    pub show_whitespace: bool,
    pub editor_focused: bool,
    pub selection: Option<(EditorPos, EditorPos)>,
    pub cursor: EditorPos,
    pub font_family: SharedString,
    pub palette: Palette,
    pub bounds_cell: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub visible_cell: Rc<Cell<usize>>,
}

/// Horizontal advance of `text[..col]` in the output monospace font.
fn prefix_width(window: &mut Window, font: &Font, text: &str, col: usize) -> Pixels {
    if col == 0 || text.is_empty() {
        return px(0.);
    }
    let col = clamp_col(text, col);
    if col == 0 {
        return px(0.);
    }
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(FONT_SIZE),
        &[run(text.len(), font, transparent_black(), None)],
        None,
    );
    shaped.split_at(col).0.width()
}

/// Byte column nearest to `rel_x` (relative to the output text origin).
pub fn col_for_x(family: &SharedString, text: &str, rel_x: Pixels, window: &mut Window) -> usize {
    if text.is_empty() || rel_x <= px(0.) {
        return 0;
    }
    let font = mono_font(family);
    let shaped = window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        px(FONT_SIZE),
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

pub fn render_output_pane(output: OutputPaint) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| paint_output(&output, bounds, window, cx),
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

fn paint_output(output: &OutputPaint, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    output.bounds_cell.borrow_mut().replace(bounds);
    let row_h = px(ROW_HEIGHT);
    let visible = ((bounds.size.height / row_h).floor() as usize).max(1) + 1;
    output.visible_cell.set(visible);

    let font = mono_font(&output.font_family);
    let total_rows = output.model.rows.len();
    let end_row = (output.first_row + visible).min(total_rows);
    let text_x = bounds.origin.x + px(30.) - px(output.h_offset);
    let palette = &output.palette;

    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        window.paint_quad(quad(
            bounds,
            px(0.),
            palette.output_bg,
            px(0.),
            transparent_black(),
            BorderStyle::default(),
        ));
        for row_idx in output.first_row..end_row {
            let row = &output.model.rows[row_idx];
            let y = bounds.origin.y + px((row_idx - output.first_row) as f32 * ROW_HEIGHT);
            let row_bounds = Bounds {
                origin: Point {
                    x: bounds.origin.x,
                    y,
                },
                size: size(bounds.size.width, row_h),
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
                size: size(px(4.), row_h),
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
                    px(FONT_SIZE),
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

            // Selection highlight for this row.
            if let Some((sel_start, sel_end)) = output.selection
                && row_idx >= sel_start.row
                && row_idx <= sel_end.row
            {
                let start_col = if row_idx == sel_start.row {
                    sel_start.col
                } else {
                    0
                };
                let end_col = if row_idx == sel_end.row {
                    sel_end.col
                } else {
                    row.text.len()
                };
                let start_col = clamp_col(&row.text, start_col);
                let end_col = clamp_col(&row.text, end_col).max(start_col);
                let start_x = prefix_width(window, &font, &row.text, start_col);
                let end_x = prefix_width(window, &font, &row.text, end_col);
                let width = (end_x - start_x).max(px(2.));
                let sel = Bounds {
                    origin: Point {
                        x: text_x + start_x,
                        y: y + px(2.),
                    },
                    size: size(width, row_h - px(4.)),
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

            let display = if output.show_whitespace && !row.placeholder {
                whitespace_display(&row.text)
            } else {
                row.text.clone()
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
                px(FONT_SIZE),
                &[text_run],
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
        // Caret on its own after text so it stays visible over glyphs.
        if output.editor_focused
            && output.cursor.row >= output.first_row
            && output.cursor.row < end_row
        {
            let row_idx = output.cursor.row;
            let row = &output.model.rows[row_idx];
            let y = bounds.origin.y + px((row_idx - output.first_row) as f32 * ROW_HEIGHT);
            let caret_x = text_x + prefix_width(window, &font, &row.text, output.cursor.col);
            let caret = Bounds {
                origin: Point {
                    x: caret_x,
                    y: y + px(2.),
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
    });
}
