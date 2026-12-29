//! Root application view: command bar, aligned input panes, overview bar,
//! merge output pane and merge/conflict actions.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    status_bar::StatusBar,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Bounds, ClipboardItem, Context, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Render, ScrollEvent, SharedString, Styled as _, Subscription,
    Window, div, px,
};
use rdiff_core::{
    AlignAnchor, GlobalScope, GroupKind, MergeDoc, Side, align_rows, validate_anchors,
};

use crate::engine::{BinarySession, Prepared, TextSession};
use crate::settings::{Settings, ThemePref};
use crate::ui::paint::{self, Palette, ROW_HEIGHT};
use crate::view_model::{InputModel, OutputModel, row_line};

mod actions {
    gpui_kit::actions!(
        rdiff,
        [
            Save,
            SaveAs,
            NextDelta,
            PrevDelta,
            NextConflict,
            PrevConflict,
            NextUnsolved,
            PrevUnsolved,
            ChooseA,
            ChooseB,
            ChooseC,
            EditLine,
            CopyLine,
            AutoSolve,
            DeltasToConflicts,
            ToggleWhitespace,
            ToggleTheme,
            Cancel
        ]
    );
}
use actions::*;

struct EditState {
    group: usize,
    line: usize,
    input: Entity<TextareaState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modal {
    GlobalMenu,
    CloseConfirm,
}

pub struct RdiffApp {
    focus: FocusHandle,
    text: Option<TextSession>,
    binary: Option<BinarySession>,
    settings: Settings,
    lines: Rc<[Vec<String>; 3]>,
    model: Rc<InputModel>,
    output_model: Option<Rc<OutputModel>>,
    input_visible: Rc<Cell<usize>>,
    output_visible: Rc<Cell<usize>>,
    input_bounds: Rc<RefCell<[Option<Bounds<Pixels>>; 3]>>,
    output_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    overview_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    first_row: usize,
    h_offset: f32,
    output_first_row: usize,
    output_h_offset: f32,
    current_row: usize,
    current_group: Option<usize>,
    current_output_row: Option<usize>,
    selection: Option<(usize, usize)>,
    selection_anchor: Option<usize>,
    manual_anchors: Vec<AlignAnchor>,
    show_whitespace: bool,
    auto_advance: bool,
    regex_input: Entity<InputState>,
    edit: Option<EditState>,
    edit_subscription: Option<Subscription>,
    modal: Option<Modal>,
    toast: Option<String>,
    saved_ok: Rc<Cell<bool>>,
}

impl RdiffApp {
    pub fn new(
        prepared: Prepared,
        settings: Settings,
        saved_ok: Rc<Cell<bool>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        crate::ui::apply_theme(settings.theme, window, cx);
        window.set_window_title("rdiff");
        cx.bind_keys([
            KeyBinding::new("ctrl-s", Save, None),
            KeyBinding::new("ctrl-shift-s", SaveAs, None),
            KeyBinding::new("f8", NextDelta, None),
            KeyBinding::new("shift-f8", PrevDelta, None),
            KeyBinding::new("f6", NextConflict, None),
            KeyBinding::new("shift-f6", PrevConflict, None),
            KeyBinding::new("f7", NextUnsolved, None),
            KeyBinding::new("shift-f7", PrevUnsolved, None),
            KeyBinding::new("alt-1", ChooseA, None),
            KeyBinding::new("alt-2", ChooseB, None),
            KeyBinding::new("alt-3", ChooseC, None),
            KeyBinding::new("f2", EditLine, None),
            KeyBinding::new("ctrl-shift-c", CopyLine, None),
            KeyBinding::new("ctrl-m", AutoSolve, None),
            KeyBinding::new("escape", Cancel, None),
        ]);

        let (text, binary): (Option<TextSession>, Option<BinarySession>) = match prepared {
            Prepared::Text(session) => (Some(session), None),
            Prepared::Binary(session) => (None, Some(session)),
        };

        let show_whitespace = settings.show_whitespace;
        let auto_advance = settings.auto_advance;

        let mut lines: [Vec<String>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        if let Some(session) = &text {
            for (idx, source) in session.sources.iter().take(3).enumerate() {
                lines[idx] = source.lines.clone();
            }
        }
        let lines = Rc::new(lines);

        let model = match &text {
            Some(session) => Rc::new(InputModel::build(
                &session.rows,
                session.three_way,
                session.merge,
                session.doc.as_ref(),
            )),
            None => Rc::new(InputModel::build(&[], false, false, None)),
        };
        let output_model = text
            .as_ref()
            .and_then(|session| session.doc.as_ref())
            .map(|doc| Rc::new(OutputModel::build(doc)));

        let regex_value = settings.regex_auto_merge.clone();
        let regex_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("正则自动合并（整行匹配）")
                .default_value(regex_value)
        });

        let mut app = Self {
            focus,
            text,
            binary,
            settings,
            lines,
            model,
            output_model,
            input_visible: Rc::new(Cell::new(20)),
            output_visible: Rc::new(Cell::new(10)),
            input_bounds: Rc::new(RefCell::new([None, None, None])),
            output_bounds: Rc::new(RefCell::new(None)),
            overview_bounds: Rc::new(RefCell::new(None)),
            first_row: 0,
            h_offset: 0.0,
            output_first_row: 0,
            output_h_offset: 0.0,
            current_row: 0,
            current_group: None,
            current_output_row: None,
            selection: None,
            selection_anchor: None,
            manual_anchors: Vec::new(),
            show_whitespace,
            auto_advance,
            regex_input,
            edit: None,
            edit_subscription: None,
            modal: None,
            toast: None,
            saved_ok,
        };
        app.sync_models(cx);
        let is_merge = app.text.as_ref().is_some_and(|session| session.merge);
        app.saved_ok.set(!is_merge);
        if is_merge
            && let Some(model) = &app.output_model
            && !model.groups.is_empty()
        {
            let first_conflict = model
                .groups
                .iter()
                .position(|group| group.is_unresolved_conflict());
            let group = first_conflict.unwrap_or(0);
            app.current_group = Some(group);
            app.current_row = model.groups[group]
                .rows
                .start
                .min(app.model.rows.len().saturating_sub(1));
            app.current_output_row = Some(model.group_first_row(group));
        }

        let entity = cx.entity();
        window.on_window_should_close(cx, move |window, cx| {
            entity.update(cx, |this, cx| this.should_close(window, cx))
        });
        app
    }

    fn is_merge(&self) -> bool {
        self.text.as_ref().is_some_and(|session| session.merge)
    }

    fn is_three_way(&self) -> bool {
        self.text.as_ref().is_some_and(|session| session.three_way)
    }

    fn mark_unsaved(&mut self) {
        if self.is_merge() {
            self.saved_ok.set(false);
        }
    }

    fn sync_models(&mut self, _cx: &mut Context<Self>) {
        if let Some(session) = &self.text {
            self.model = Rc::new(InputModel::build(
                &session.rows,
                session.three_way,
                session.merge,
                session.doc.as_ref(),
            ));
            self.output_model = session
                .doc
                .as_ref()
                .map(|doc| Rc::new(OutputModel::build(doc)));
        }
        let rows = self.model.rows.len();
        if rows == 0 {
            self.current_row = 0;
            self.first_row = 0;
        } else {
            if self.current_row >= rows {
                self.current_row = rows - 1;
            }
            if self.first_row >= rows {
                self.first_row = rows - 1;
            }
        }
        if let Some(model) = &self.output_model {
            let count = model.groups.len();
            if self.current_group.is_none_or(|group| group >= count) {
                self.current_group = if count == 0 { None } else { Some(0) };
            }
            let out_rows = model.rows.len();
            if out_rows == 0 {
                self.output_first_row = 0;
                self.current_output_row = None;
            } else {
                if self.output_first_row >= out_rows {
                    self.output_first_row = out_rows - 1;
                }
                if self.current_output_row.is_none_or(|row| row >= out_rows) {
                    self.current_output_row = self.current_group.map(|g| model.group_first_row(g));
                }
            }
        } else {
            self.current_group = None;
            self.current_output_row = None;
        }
    }

    // ---- scrolling & hit testing ----

    fn input_visible_rows(&self) -> usize {
        self.input_visible.get().max(1)
    }

    fn output_visible_rows(&self) -> usize {
        self.output_visible.get().max(1)
    }

    fn scroll_to_row(&mut self, row: usize) {
        let total = self.model.rows.len();
        if total == 0 {
            return;
        }
        let row = row.min(total - 1);
        let visible = self.input_visible_rows();
        if row < self.first_row {
            self.first_row = row;
        } else if row >= self.first_row + visible.saturating_sub(1) {
            self.first_row = row.saturating_sub(visible.saturating_sub(1) / 2);
        }
        self.first_row = self.first_row.min(total.saturating_sub(1));
    }

    fn scroll_output_to_group(&mut self, group: usize) {
        let Some(model) = &self.output_model else {
            return;
        };
        let total = model.rows.len();
        if total == 0 {
            return;
        }
        let first = model.group_first_row(group);
        let last = model.group_last_row(group);
        let visible = self.output_visible_rows();
        if first < self.output_first_row {
            self.output_first_row = first;
        } else if last >= self.output_first_row + visible.saturating_sub(1) {
            self.output_first_row = first.saturating_sub(1);
        }
        self.output_first_row = self.output_first_row.min(total.saturating_sub(1));
    }

    fn scroll_output_to_row(&mut self, row: usize) {
        let Some(model) = &self.output_model else {
            return;
        };
        let total = model.rows.len();
        if total == 0 {
            return;
        }
        let row = row.min(total - 1);
        let visible = self.output_visible_rows();
        if row < self.output_first_row {
            self.output_first_row = row;
        } else if row >= self.output_first_row + visible.saturating_sub(1) {
            self.output_first_row = row.saturating_sub(visible.saturating_sub(1) / 2);
        }
        self.output_first_row = self.output_first_row.min(total.saturating_sub(1));
    }

    fn on_input_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(ROW_HEIGHT));
        let dy = delta.y / px(ROW_HEIGHT);
        let dx = delta.x / px(ROW_HEIGHT);
        if event.modifiers.shift {
            self.h_offset = (self.h_offset - dy * ROW_HEIGHT).max(0.0);
        } else {
            if dx != 0.0 {
                self.h_offset = (self.h_offset - dx * ROW_HEIGHT).max(0.0);
            }
            let total = self.model.rows.len();
            if total > 0 {
                let visible = self.input_visible_rows();
                let max_first = total.saturating_sub(visible.saturating_sub(1));
                let next = self.first_row as i64 - dy.round() as i64;
                self.first_row = next.clamp(0, max_first as i64) as usize;
            }
        }
        cx.notify();
    }

    fn on_output_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(ROW_HEIGHT));
        let dy = delta.y / px(ROW_HEIGHT);
        let dx = delta.x / px(ROW_HEIGHT);
        if event.modifiers.shift {
            self.output_h_offset = (self.output_h_offset - dy * ROW_HEIGHT).max(0.0);
        } else {
            if dx != 0.0 {
                self.output_h_offset = (self.output_h_offset - dx * ROW_HEIGHT).max(0.0);
            }
            if let Some(model) = &self.output_model {
                let total = model.rows.len();
                if total > 0 {
                    let visible = self.output_visible_rows();
                    let max_first = total.saturating_sub(visible.saturating_sub(1));
                    let next = self.output_first_row as i64 - dy.round() as i64;
                    self.output_first_row = next.clamp(0, max_first as i64) as usize;
                }
            }
        }
        cx.notify();
    }

    fn select_row(&mut self, row: usize, shift: bool, cx: &mut Context<Self>) {
        if self.model.rows.is_empty() {
            return;
        }
        self.toast = None;
        let row = row.min(self.model.rows.len() - 1);
        if shift {
            if let Some(anchor) = self.selection_anchor {
                let (start, end) = if anchor <= row {
                    (anchor, row + 1)
                } else {
                    (row, anchor + 1)
                };
                self.selection = Some((start, end));
            } else {
                self.selection_anchor = Some(row);
                self.selection = Some((row, row + 1));
            }
        } else {
            self.selection_anchor = Some(row);
            self.selection = Some((row, row + 1));
        }
        self.current_row = row;
        if self.model.merge
            && let Some(group) = self.model.group_of_row(row)
        {
            self.current_group = Some(group);
            if let Some(model) = &self.output_model {
                let first = model.group_first_row(group);
                self.current_output_row = Some(first);
            }
            self.scroll_output_to_group(group);
        }
        let _ = cx;
    }

    fn select_group(&mut self, group: usize, cx: &mut Context<Self>) {
        let info = self.output_model.as_ref().and_then(|model| {
            let meta = model.groups.get(group)?;
            Some((meta.rows.start, model.group_first_row(group)))
        });
        let Some((row, out_row)) = info else {
            return;
        };
        self.toast = None;
        self.current_group = Some(group);
        self.current_row = row.min(self.model.rows.len().saturating_sub(1));
        self.current_output_row = Some(out_row);
        self.scroll_to_row(self.current_row);
        self.scroll_output_to_group(group);
        let _ = cx;
    }

    fn on_input_click(&mut self, side: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(bounds) = self.input_bounds.borrow()[side] else {
            return;
        };
        if self.model.rows.is_empty() {
            return;
        }
        let offset = (event.position.y - bounds.origin.y) / px(ROW_HEIGHT);
        if offset < 0.0 {
            return;
        }
        let row = self.first_row + offset.floor() as usize;
        let row = row.min(self.model.rows.len() - 1);
        self.select_row(row, event.modifiers.shift, cx);
        cx.notify();
    }

    fn on_output_click(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(bounds) = *self.output_bounds.borrow() else {
            return;
        };
        let row = {
            let Some(model) = &self.output_model else {
                return;
            };
            if model.rows.is_empty() {
                return;
            }
            let offset = (event.position.y - bounds.origin.y) / px(ROW_HEIGHT);
            if offset < 0.0 {
                return;
            }
            let row = (self.output_first_row + offset.floor() as usize).min(model.rows.len() - 1);
            (row, model.rows[row].group)
        };
        let (row, group) = row;
        self.select_group(group, cx);
        self.current_output_row = Some(row);
        self.scroll_output_to_row(row);
        cx.notify();
    }

    fn on_overview_click(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(bounds) = *self.overview_bounds.borrow() else {
            return;
        };
        let total = self.model.rows.len();
        if total == 0 {
            return;
        }
        let ratio = ((event.position.y - bounds.origin.y) / bounds.size.height).clamp(0.0, 1.0);
        let row = ((ratio * total as f32).floor() as usize).min(total - 1);
        self.select_row(row, false, cx);
        self.scroll_to_row(row);
        cx.notify();
    }

    // ---- navigation ----

    fn nav_delta(&mut self, direction: i32, cx: &mut Context<Self>) {
        self.toast = None;
        let len = self.model.rows.len();
        if len == 0 {
            return;
        }
        let mut cursor = self.current_row as i64 + direction as i64;
        while cursor >= 0 && (cursor as usize) < len {
            let row = cursor as usize;
            if self.model.changed[row] {
                self.select_row(row, false, cx);
                self.scroll_to_row(row);
                cx.notify();
                return;
            }
            cursor += direction as i64;
        }
        self.toast = Some(if direction > 0 {
            "已到最后一个差异".to_owned()
        } else {
            "已到第一个差异".to_owned()
        });
        cx.notify();
    }

    fn nav_group(&mut self, direction: i32, unsolved_only: bool, cx: &mut Context<Self>) {
        self.toast = None;
        let target = {
            let Some(model) = &self.output_model else {
                return;
            };
            let count = model.groups.len();
            if count == 0 {
                return;
            }
            let start = match self.current_group {
                Some(group) => group as i64 + direction as i64,
                None => {
                    if direction > 0 {
                        0
                    } else {
                        count as i64 - 1
                    }
                }
            };
            let mut cursor = start;
            let mut found = None;
            while cursor >= 0 && (cursor as usize) < count {
                let meta = &model.groups[cursor as usize];
                let hit = if unsolved_only {
                    meta.is_unresolved_conflict()
                } else {
                    meta.kind == GroupKind::Conflict
                };
                if hit {
                    found = Some(cursor as usize);
                    break;
                }
                cursor += direction as i64;
            }
            found
        };
        if let Some(group) = target {
            self.select_group(group, cx);
        } else {
            self.toast = Some("没有更多冲突".to_owned());
        }
        cx.notify();
    }

    fn advance_to_next_unsolved(&mut self, from: usize, cx: &mut Context<Self>) {
        let target = {
            let Some(model) = &self.output_model else {
                return;
            };
            let count = model.groups.len();
            if count == 0 {
                return;
            }
            (1..=count)
                .map(|step| (from + step) % count)
                .find(|&idx| model.groups[idx].is_unresolved_conflict())
        };
        if let Some(group) = target {
            self.select_group(group, cx);
        }
    }

    // ---- merge choices ----

    fn choose_current(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal.is_some() {
            return;
        }
        self.toast = None;
        let Some(group) = self.current_group else {
            return;
        };
        let outcome = {
            let Some(session) = self.text.as_mut() else {
                return;
            };
            let Some(doc) = session.doc.as_mut() else {
                return;
            };
            if group >= doc.groups.len() || doc.groups[group].kind == GroupKind::Stable {
                None
            } else {
                doc.choose(group, side);
                Some(doc.groups[group].resolved() && doc.groups[group].kind == GroupKind::Conflict)
            }
        };
        match outcome {
            None => self.toast = Some("当前组没有可选择的差异".to_owned()),
            Some(resolved) => {
                self.mark_unsaved();
                self.sync_models(cx);
                if resolved && self.auto_advance {
                    self.advance_to_next_unsolved(group, cx);
                }
            }
        }
        cx.notify();
    }

    fn apply_global(&mut self, side: Side, scope: GlobalScope, cx: &mut Context<Self>) {
        if let Some(session) = self.text.as_mut()
            && let Some(doc) = session.doc.as_mut()
        {
            doc.choose_global(side, scope);
        }
        self.mark_unsaved();
        self.modal = None;
        self.sync_models(cx);
        cx.notify();
    }

    fn reset_auto(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self.text.as_mut()
            && let Some(doc) = session.doc.as_mut()
        {
            doc.reset_auto();
        }
        self.mark_unsaved();
        self.sync_models(cx);
        self.toast = Some("已自动解决所有简单冲突".to_owned());
        cx.notify();
    }

    fn deltas_to_conflicts(&mut self, cx: &mut Context<Self>) {
        if let Some(session) = self.text.as_mut()
            && let Some(doc) = session.doc.as_mut()
        {
            doc.set_deltas_to_conflicts();
        }
        self.mark_unsaved();
        self.sync_models(cx);
        self.toast = Some("所有差异已设为冲突".to_owned());
        cx.notify();
    }

    fn apply_regex(&mut self, cx: &mut Context<Self>) {
        let pattern = self.regex_input.read(cx).value().to_string();
        if pattern.trim().is_empty() {
            self.toast = Some("请输入正则表达式".to_owned());
            cx.notify();
            return;
        }
        let result = match self.text.as_mut().and_then(|s| s.doc.as_mut()) {
            Some(doc) => doc.apply_regex_auto_merge(&pattern),
            None => return,
        };
        match result {
            Ok(count) => {
                self.settings.regex_auto_merge = pattern;
                self.settings.save();
                self.mark_unsaved();
                self.sync_models(cx);
                self.toast = Some(format!("正则自动合并：已解决 {count} 个冲突组"));
            }
            Err(err) => self.toast = Some(format!("正则无效：{err}")),
        }
        cx.notify();
    }

    // ---- manual alignment ----

    fn add_manual_anchor(&mut self, cx: &mut Context<Self>) {
        let Some((start, end)) = self.selection else {
            self.toast = Some("请先在输入窗格选择行范围（Shift+点击扩展）".to_owned());
            cx.notify();
            return;
        };
        let three_way = self.is_three_way();
        let sides = if three_way { 3 } else { 2 };
        let mut ranges: [Option<(usize, usize)>; 3] = [None, None, None];
        for (side, slot) in ranges.iter_mut().enumerate().take(sides) {
            let mut min = usize::MAX;
            let mut max = 0usize;
            let mut found = false;
            for row in &self.model.rows[start..end.min(self.model.rows.len())] {
                if let Some(idx) = row_line(row, side) {
                    found = true;
                    min = min.min(idx);
                    max = max.max(idx);
                }
            }
            if !found {
                let label = match side {
                    0 => "A",
                    1 => "B",
                    _ => "C",
                };
                self.toast = Some(format!(
                    "所选范围不包含 {label} 的行，请选择覆盖全部输入行的连续范围"
                ));
                cx.notify();
                return;
            }
            *slot = Some((min, max + 1));
        }
        let (Some((a1, a2)), Some((b1, b2))) = (ranges[0], ranges[1]) else {
            return;
        };
        let anchor = AlignAnchor {
            a: a1..a2,
            b: b1..b2,
            c: if three_way {
                ranges[2].map(|(s, e)| s..e)
            } else {
                None
            },
        };
        let mut anchors = self.manual_anchors.clone();
        anchors.push(anchor);
        let len_a = self.lines[0].len();
        let len_b = self.lines[1].len();
        let len_c = three_way.then(|| self.lines[2].len());
        if let Err(err) = validate_anchors(&anchors, len_a, len_b, len_c) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        self.manual_anchors = anchors;
        self.selection = None;
        self.selection_anchor = None;
        let count = self.manual_anchors.len();
        self.recompute_alignment(cx);
        self.toast = Some(format!("已添加手动对齐（共 {count} 个）并重新计算"));
        cx.notify();
    }

    fn clear_manual_anchors(&mut self, cx: &mut Context<Self>) {
        if self.manual_anchors.is_empty() {
            return;
        }
        self.manual_anchors.clear();
        self.recompute_alignment(cx);
        self.toast = Some("已清除手动对齐并重新计算".to_owned());
        cx.notify();
    }

    fn recompute_alignment(&mut self, cx: &mut Context<Self>) {
        let three_way = self.is_three_way();
        let merge = self.is_merge();
        let a = self.lines[0].clone();
        let b = self.lines[1].clone();
        let c = if three_way {
            Some(self.lines[2].clone())
        } else {
            None
        };
        let result = {
            let Some(session) = self.text.as_mut() else {
                return;
            };
            match align_rows(&a, &b, c.as_deref(), &session.options, &self.manual_anchors) {
                Ok(rows) => {
                    if merge {
                        let doc = MergeDoc::new(a, b, c, rows);
                        session.rows = doc.rows.clone();
                        session.doc = Some(doc);
                    } else {
                        session.rows = rows;
                    }
                    Ok(())
                }
                Err(err) => Err(err),
            }
        };
        if let Err(err) = result {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        if merge {
            self.mark_unsaved();
        }
        self.current_group = None;
        self.current_output_row = None;
        self.sync_models(cx);
        if merge
            && let Some(model) = &self.output_model
            && !model.groups.is_empty()
        {
            self.current_group = Some(0);
            self.current_output_row = Some(model.group_first_row(0));
        }
    }

    // ---- output editing ----

    fn begin_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() {
            return;
        }
        let info = {
            let Some(model) = &self.output_model else {
                return;
            };
            let Some(row_idx) = self.current_output_row else {
                self.toast = Some("请先在输出窗格选择一行".to_owned());
                cx.notify();
                return;
            };
            let Some(row) = model.rows.get(row_idx) else {
                return;
            };
            let Some(line) = row.line else {
                self.toast = Some("占位行不能直接编辑，请先采用 A/B/C".to_owned());
                cx.notify();
                return;
            };
            (row.group, line, row.text.clone())
        };
        let (group, line, text) = info;
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .default_value(text)
                .auto_grow(3, 10)
        });
        input.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(
            &input,
            window,
            move |this, _, event: &InputEvent, window, cx| {
                if matches!(
                    event,
                    InputEvent::PressEnter {
                        secondary: true,
                        ..
                    }
                ) {
                    this.commit_edit(window, cx);
                }
            },
        );
        self.edit = Some(EditState { group, line, input });
        self.edit_subscription = Some(subscription);
        self.modal = None;
        cx.notify();
    }

    fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        self.edit_subscription = None;
        let value = edit.input.read(cx).value().to_string();
        let edited = match self.text.as_mut().and_then(|session| session.doc.as_mut()) {
            Some(doc) => doc.edit_line(edit.group, edit.line, &value),
            None => false,
        };
        if edited {
            self.mark_unsaved();
            self.sync_models(cx);
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        self.edit_subscription = None;
        self.modal = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn on_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() {
            self.cancel_edit(window, cx);
        } else if self.modal.is_some() {
            self.modal = None;
            cx.notify();
        }
    }

    fn copy_current_line(&mut self, cx: &mut Context<Self>) {
        let text = {
            let Some(model) = &self.output_model else {
                return;
            };
            let Some(row_idx) = self.current_output_row else {
                self.toast = Some("请先在输出窗格选择一行".to_owned());
                cx.notify();
                return;
            };
            model.rows.get(row_idx).map(|row| row.text.clone())
        };
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.toast = Some("已复制当前输出行".to_owned());
            cx.notify();
        }
    }

    // ---- saving & closing ----

    fn write_output_to(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let result = match self.text.as_ref() {
            Some(session) => crate::engine::write_output(path, session),
            None => Err("没有合并会话".to_owned()),
        };
        match result {
            Ok(()) => {
                if let Some(session) = self.text.as_mut() {
                    session.output = Some(path.to_path_buf());
                }
                self.saved_ok.set(true);
                self.toast = Some(format!("已保存到 {}", path.display()));
                cx.notify();
                true
            }
            Err(message) => {
                self.toast = Some(message);
                cx.notify();
                false
            }
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if !self.is_merge() {
            return;
        }
        let output = self
            .text
            .as_ref()
            .and_then(|session| session.output.clone());
        match output {
            Some(path) => {
                self.write_output_to(&path, cx);
            }
            None => self.save_as(cx),
        }
    }

    fn save_as(&mut self, cx: &mut Context<Self>) {
        if !self.is_merge() {
            return;
        }
        let existing = self
            .text
            .as_ref()
            .and_then(|session| session.output.clone());
        let default_name = existing
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "merged.txt".to_owned());
        let mut dialog = rfd::FileDialog::new().set_file_name(&default_name);
        if let Some(dir) = existing.as_ref().and_then(|path| path.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.save_file() {
            self.write_output_to(&path, cx);
        }
    }

    fn should_close(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.is_merge() && !self.saved_ok.get() {
            self.modal = Some(Modal::CloseConfirm);
            cx.notify();
            return false;
        }
        true
    }

    fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let next = match self.settings.theme {
            ThemePref::System => ThemePref::Dark,
            ThemePref::Dark => ThemePref::Light,
            ThemePref::Light => ThemePref::System,
        };
        self.settings.theme = next;
        self.settings.save();
        crate::ui::apply_theme(next, window, cx);
        cx.notify();
    }

    fn toggle_whitespace(&mut self, cx: &mut Context<Self>) {
        self.show_whitespace = !self.show_whitespace;
        self.settings.show_whitespace = self.show_whitespace;
        self.settings.save();
        cx.notify();
    }

    fn toggle_auto_advance(&mut self, cx: &mut Context<Self>) {
        self.auto_advance = !self.auto_advance;
        self.settings.auto_advance = self.auto_advance;
        self.settings.save();
        cx.notify();
    }

    // ---- rendering ----

    fn side_role_label(&self, side: usize) -> &'static str {
        let merge = self.is_merge();
        let three = self.is_three_way();
        match (merge, three, side) {
            (true, true, 0) => "Base · A",
            (true, true, 1) => "Local · B",
            (true, true, 2) => "Remote · C",
            (true, false, 0) => "Local · A",
            (true, false, 1) => "Remote · B",
            (false, _, 0) => "A",
            (false, _, 1) => "B",
            _ => "C",
        }
    }

    fn theme_label(&self) -> &'static str {
        match self.settings.theme {
            ThemePref::System => "主题: 系统",
            ThemePref::Light => "主题: 亮",
            ThemePref::Dark => "主题: 暗",
        }
    }

    fn render_title_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let subtitle = match (&self.text, &self.binary) {
            (Some(session), _) => {
                let mode = match (session.merge, session.three_way) {
                    (true, true) => "三路合并",
                    (true, false) => "两文件合并",
                    (false, true) => "三路 diff",
                    (false, false) => "双栏 diff",
                };
                if session.merge {
                    if let Some(output) = &session.output {
                        format!("{mode} · {}", output.display())
                    } else {
                        format!("{mode} · 输出未保存")
                    }
                } else {
                    mode.to_owned()
                }
            }
            (None, Some(_)) => "二进制文件".to_owned(),
            _ => String::new(),
        };
        let dirty = self.is_merge() && !self.saved_ok.get();
        TitleBar::new()
            .child(
                h_flex()
                    .size_full()
                    .px_3()
                    .gap_3()
                    .items_center()
                    .child(div().text_sm().font_medium().child("rdiff"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle),
                    )
                    .when(dirty, |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().warning)
                                .child("● 未保存"),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("F8 下一个差异 · F7 下一个未解决冲突 · Alt+1/2/3 采用 A/B/C · Ctrl+S 保存"),
                    ),
            )
            .into_any_element()
    }

    fn render_command_bar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let merge = self.is_merge();
        let unsolved = self
            .output_model
            .as_ref()
            .map(|model| model.unsolved)
            .unwrap_or(0);
        let theme_label = self.theme_label();
        let has_selection = self.selection.is_some();
        let anchor_count = self.manual_anchors.len();
        h_flex()
            .h_9()
            .flex_none()
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(merge, |this| {
                this.child(
                    Button::new("save-btn")
                        .small()
                        .primary()
                        .label(if self.saved_ok.get() {
                            "保存"
                        } else {
                            "保存*"
                        })
                        .disabled(unsolved > 0)
                        .on_click(cx.listener(|this, _, _window, cx| this.save(cx))),
                )
                .child(
                    Button::new("save-as-btn")
                        .small()
                        .label("另存为")
                        .disabled(unsolved > 0)
                        .on_click(cx.listener(|this, _, _window, cx| this.save_as(cx))),
                )
            })
            .child(
                Button::new("prev-delta-btn")
                    .small()
                    .label("上一个差异")
                    .on_click(cx.listener(|this, _, _window, cx| this.nav_delta(-1, cx))),
            )
            .child(
                Button::new("next-delta-btn")
                    .small()
                    .label("下一个差异")
                    .disabled(self.model.changed.iter().all(|changed| !changed))
                    .on_click(cx.listener(|this, _, _window, cx| this.nav_delta(1, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("whitespace-btn")
                    .small()
                    .label("显示空白")
                    .toggled(self.show_whitespace)
                    .on_click(cx.listener(|this, _, _window, cx| this.toggle_whitespace(cx))),
            )
            .child(
                Button::new("manual-add-btn")
                    .small()
                    .label("添加手动对齐")
                    .disabled(!has_selection)
                    .on_click(cx.listener(|this, _, _window, cx| this.add_manual_anchor(cx))),
            )
            .when(anchor_count > 0, |this| {
                this.child(
                    Button::new("manual-clear-btn")
                        .small()
                        .label(format!("清除手动对齐 ({anchor_count})"))
                        .on_click(
                            cx.listener(|this, _, _window, cx| this.clear_manual_anchors(cx)),
                        ),
                )
            })
            .child(
                Button::new("theme-btn")
                    .small()
                    .label(theme_label)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_theme(window, cx))),
            )
            .into_any_element()
    }

    fn render_merge_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (unsolved, solved, whitespace) = match &self.output_model {
            Some(model) => (model.unsolved, model.solved, model.whitespace_conflicts),
            None => (0, 0, 0),
        };
        let three_way = self.is_three_way();
        let current = self.current_group.and_then(|group| {
            self.output_model
                .as_ref()
                .and_then(|model| model.groups.get(group))
        });
        let selectable = current.is_some_and(|meta| meta.kind != GroupKind::Stable);
        let chosen: Vec<Side> = current.map(|meta| meta.chosen.clone()).unwrap_or_default();

        let mut bar = h_flex()
            .h_9()
            .flex_none()
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .text_xs()
                    .text_color(if unsolved > 0 {
                        cx.theme().danger
                    } else {
                        cx.theme().success
                    })
                    .child(format!("未解决冲突 {unsolved}")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("已解决 {solved} · 空白冲突 {whitespace}")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("当前组:"),
            );

        for (idx, side) in [Side::A, Side::B, Side::C].into_iter().enumerate() {
            if idx == 2 && !three_way {
                continue;
            }
            let label = format!("采用 {}", side.label());
            bar = bar.child(
                Button::new(format!("choose-{}-btn", side.label()))
                    .small()
                    .label(label)
                    .toggled(chosen.contains(&side))
                    .disabled(!selectable)
                    .on_click(
                        cx.listener(move |this, _, _window, cx| this.choose_current(side, cx)),
                    ),
            );
        }

        bar = bar
            .child(
                Button::new("global-menu-btn")
                    .small()
                    .label("全局选择…")
                    .on_click(cx.listener(|this, _, _window, cx| {
                        this.modal = Some(Modal::GlobalMenu);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("auto-solve-btn")
                    .small()
                    .label("自动解决")
                    .on_click(cx.listener(|this, _, _window, cx| this.reset_auto(cx))),
            )
            .child(
                Button::new("deltas-to-conflicts-btn")
                    .small()
                    .label("全部设为冲突")
                    .on_click(cx.listener(|this, _, _window, cx| this.deltas_to_conflicts(cx))),
            )
            .child(
                Button::new("auto-advance-btn")
                    .small()
                    .label("自动前进")
                    .toggled(self.auto_advance)
                    .on_click(cx.listener(|this, _, _window, cx| this.toggle_auto_advance(cx))),
            )
            .child(div().flex_1())
            .child(Input::new(&self.regex_input).w(px(190.)))
            .child(
                Button::new("apply-regex-btn")
                    .small()
                    .label("应用正则")
                    .on_click(cx.listener(|this, _, _window, cx| this.apply_regex(cx))),
            );
        bar.into_any_element()
    }

    fn render_pane_header(&mut self, side: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = paint::palette(cx);
        let role = self.side_role_label(side);
        let (name, meta) = match &self.text {
            Some(session) => {
                let source = &session.sources[side];
                let name = session.aliases[side]
                    .clone()
                    .unwrap_or_else(|| source.display_name());
                let meta = format!(
                    "{} · {}",
                    source.encoding.label(),
                    source.line_ending.label()
                );
                (name, meta)
            }
            None => (String::new(), String::new()),
        };
        h_flex()
            .h_8()
            .flex_none()
            .px_2()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                div()
                    .w(px(8.))
                    .h(px(8.))
                    .rounded_full()
                    .bg(palette.side_color(side)),
            )
            .child(div().text_xs().font_medium().child(role))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(name),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(meta),
            )
            .into_any_element()
    }

    fn render_input_pane(
        &mut self,
        side: usize,
        palette: &Palette,
        mono: &SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint_data = paint::InputPaint {
            model: self.model.clone(),
            lines: self.lines.clone(),
            side,
            first_row: self.first_row,
            h_offset: self.h_offset,
            current_row: Some(self.current_row),
            selection: self.selection,
            show_whitespace: self.show_whitespace,
            font_family: mono.clone(),
            palette: *palette,
            bounds_cell: self.input_bounds.clone(),
            visible_cell: self.input_visible.clone(),
        };
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(self.render_pane_header(side, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(paint::render_input_pane(paint_data))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                        this.on_input_scroll(event, cx)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                            this.on_input_click(side, event, cx)
                        }),
                    ),
            )
            .into_any_element()
    }

    fn render_overview(&mut self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let paint_data = paint::OverviewPaint {
            marks: self.model.overview_marks(),
            row_count: self.model.rows.len(),
            first_row: self.first_row,
            visible_rows: self.input_visible_rows(),
            bounds_cell: self.overview_bounds.clone(),
            palette: *palette,
        };
        div()
            .w(px(paint::OVERVIEW_WIDTH))
            .h_full()
            .flex_none()
            .relative()
            .border_l_1()
            .border_color(cx.theme().border)
            .child(paint::render_overview(paint_data))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    this.on_overview_click(event, cx)
                }),
            )
            .on_scroll(
                cx.listener(|this, event: &ScrollEvent, _window, cx| {
                    this.on_input_scroll(event, cx)
                }),
            )
            .into_any_element()
    }

    fn render_output_area(
        &mut self,
        palette: &Palette,
        mono: &SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(model) = self.output_model.clone() else {
            return div().into_any_element();
        };
        let path_label = self
            .text
            .as_ref()
            .and_then(|session| session.output.as_ref())
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "未命名（保存时选择路径）".to_owned());
        let can_edit = self
            .current_output_row
            .and_then(|row_idx| model.rows.get(row_idx))
            .is_some_and(|row| row.line.is_some());
        let header = h_flex()
            .h_8()
            .flex_none()
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(div().text_xs().font_medium().child("合并输出"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(path_label),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(if model.unsolved > 0 {
                        cx.theme().danger
                    } else {
                        cx.theme().success
                    })
                    .child(format!(
                        "未解决 {} · 已解决 {}",
                        model.unsolved, model.solved
                    )),
            )
            .child(
                Button::new("edit-line-btn")
                    .small()
                    .label("编辑行 (F2)")
                    .disabled(!can_edit)
                    .on_click(cx.listener(|this, _, window, cx| this.begin_edit(window, cx))),
            )
            .child(
                Button::new("copy-line-btn")
                    .small()
                    .label("复制行")
                    .on_click(cx.listener(|this, _, _window, cx| this.copy_current_line(cx))),
            );

        let paint_data = paint::OutputPaint {
            model,
            first_row: self.output_first_row,
            h_offset: self.output_h_offset,
            current_group: self.current_group,
            current_output_row: self.current_output_row,
            show_whitespace: self.show_whitespace,
            font_family: mono.clone(),
            palette: *palette,
            bounds_cell: self.output_bounds.clone(),
            visible_cell: self.output_visible.clone(),
        };

        v_flex()
            .h(px(236.))
            .flex_none()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(paint::render_output_pane(paint_data))
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                        this.on_output_scroll(event, cx)
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                            this.on_output_click(event, cx)
                        }),
                    ),
            )
            .into_any_element()
    }

    fn render_workspace(
        &mut self,
        palette: &Palette,
        mono: &SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (sides, merge) = match &self.text {
            Some(session) => (
                if session.three_way { 3 } else { 2 },
                session.merge && self.output_model.is_some(),
            ),
            None => return div().into_any_element(),
        };

        let mut panes = h_flex().flex_1().min_w_0().min_h_0().items_stretch();
        for side in 0..sides {
            panes = panes.child(self.render_input_pane(side, palette, mono, cx));
        }
        panes = panes.child(self.render_overview(palette, cx));

        let mut column = v_flex().flex_1().min_w_0().min_h_0();
        column = column.child(div().flex_1().min_h_0().flex().child(panes));
        if merge {
            column = column.child(self.render_output_area(palette, mono, cx));
        }
        column.into_any_element()
    }

    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (mode, left_extra) = match &self.text {
            Some(session) => {
                let mode = match (session.merge, session.three_way) {
                    (true, true) => "三路合并",
                    (true, false) => "两文件合并",
                    (false, true) => "三路 diff",
                    (false, false) => "双栏 diff",
                };
                let total = self.model.rows.len();
                let position = if total == 0 {
                    "空".to_owned()
                } else {
                    format!("行 {}/{}", self.current_row + 1, total)
                };
                (mode.to_owned(), position)
            }
            None => ("二进制文件".to_owned(), String::new()),
        };
        let right_text = match &self.text {
            Some(session) => {
                if session.merge {
                    let (unsolved, whitespace) = self
                        .output_model
                        .as_ref()
                        .map(|m| (m.unsolved, m.whitespace_conflicts))
                        .unwrap_or((0, 0));
                    format!(
                        "未解决冲突 {} · 空白冲突 {} · 输出编码 {} · 行尾 {}",
                        unsolved,
                        whitespace,
                        session.output_settings.encoding.label(),
                        session.output_settings.line_ending.label()
                    )
                } else {
                    let changed = self
                        .model
                        .changed
                        .iter()
                        .filter(|changed| **changed)
                        .count();
                    let source = &session.sources[0];
                    format!(
                        "差异行 {} · 编码 {} · 行尾 {}",
                        changed,
                        source.encoding.label(),
                        source.line_ending.label()
                    )
                }
            }
            None => String::new(),
        };
        StatusBar::new()
            .left(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("{mode} · {left_extra}")),
            )
            .right(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(right_text),
            )
            .into_any_element()
    }

    fn render_binary(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (title, detail) = match &self.binary {
            Some(session) if session.copy_source.is_some() => (
                "二进制文件相同",
                "输入文件按字节相同，没有文本 diff 可显示。",
            ),
            Some(_) => (
                "二进制文件不同",
                "输入包含二进制内容且字节不同，无法进行文本合并。",
            ),
            None => ("", ""),
        };
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                TitleBar::new().child(
                    h_flex()
                        .size_full()
                        .px_3()
                        .items_center()
                        .child(div().text_sm().font_medium().child("rdiff")),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().text_lg().font_medium().child(title))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(detail),
                    ),
            )
            .into_any_element()
    }

    fn render_global_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let three_way = self.is_three_way();
        let mut panel = v_flex()
            .w(px(480.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("全局选择"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("把同一来源应用到所选范围的所有组；会重置手动选择与编辑。"),
            );
        for (label, scope) in [
            ("全部差异与冲突", GlobalScope::AllGroups),
            ("仅未解决冲突", GlobalScope::UnsolvedConflicts),
            (
                "仅空白冲突（未解决）",
                GlobalScope::UnsolvedWhitespaceConflicts,
            ),
        ] {
            let mut row = h_flex()
                .gap_2()
                .items_center()
                .child(div().flex_1().text_xs().child(label));
            for (idx, side) in [Side::A, Side::B, Side::C].into_iter().enumerate() {
                if idx == 2 && !three_way {
                    continue;
                }
                row = row.child(
                    Button::new(format!("global-{}-{}-btn", scope_key(scope), side.label()))
                        .small()
                        .label(side.label())
                        .on_click(cx.listener(move |this, _, _window, cx| {
                            this.apply_global(side, scope, cx)
                        })),
                );
            }
            panel = panel.child(row);
        }
        panel = panel.child(
            h_flex().justify_end().child(
                Button::new("global-close-btn")
                    .small()
                    .label("关闭")
                    .on_click(cx.listener(|this, _, _window, cx| {
                        this.modal = None;
                        cx.notify();
                    })),
            ),
        );
        panel.into_any_element()
    }

    fn render_close_confirm(&mut self, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .w(px(440.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("合并结果尚未保存"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("关闭窗口前是否保存合并输出？不保存退出将以失败退出码结束。"),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("close-cancel-btn")
                            .small()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("close-discard-btn")
                            .small()
                            .danger()
                            .label("不保存退出")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal = None;
                                window.remove_window();
                                let _ = cx;
                            })),
                    )
                    .child(
                        Button::new("close-save-btn")
                            .small()
                            .primary()
                            .label("保存并退出")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.save(cx);
                                if this.saved_ok.get() {
                                    this.modal = None;
                                    window.remove_window();
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_edit_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(edit) = &self.edit else {
            return div().into_any_element();
        };
        let input = edit.input.clone();
        v_flex()
            .w(px(560.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("编辑输出行"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("支持多行文本，提交后按行拆分；Ctrl+Enter 提交，Esc 取消。"),
            )
            .child(Textarea::new(&input).h(px(120.)))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("edit-cancel-btn")
                            .small()
                            .label("取消")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.cancel_edit(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("edit-commit-btn")
                            .small()
                            .primary()
                            .label("确定")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.commit_edit(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_modal(&mut self, modal: Modal, cx: &mut Context<Self>) -> AnyElement {
        let panel = match modal {
            Modal::GlobalMenu => self.render_global_menu(cx),
            Modal::CloseConfirm => self.render_close_confirm(cx),
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui_kit::Hsla {
                h: 0.,
                s: 0.,
                l: 0.,
                a: 0.45,
            })
            .child(panel)
            .into_any_element()
    }

    fn render_root(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.binary.is_some() {
            return self.render_binary(cx);
        }
        let palette = paint::palette(cx);
        let mono = cx.theme().mono_font_family.clone();

        let mut root = v_flex()
            .relative()
            .key_context("Rdiff")
            .track_focus(&self.focus)
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &Save, _window, cx| this.save(cx)))
            .on_action(cx.listener(|this, _: &SaveAs, _window, cx| this.save_as(cx)))
            .on_action(cx.listener(|this, _: &NextDelta, _window, cx| this.nav_delta(1, cx)))
            .on_action(cx.listener(|this, _: &PrevDelta, _window, cx| this.nav_delta(-1, cx)))
            .on_action(
                cx.listener(|this, _: &NextConflict, _window, cx| this.nav_group(1, false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PrevConflict, _window, cx| this.nav_group(-1, false, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NextUnsolved, _window, cx| this.nav_group(1, true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PrevUnsolved, _window, cx| this.nav_group(-1, true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ChooseA, _window, cx| this.choose_current(Side::A, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ChooseB, _window, cx| this.choose_current(Side::B, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ChooseC, _window, cx| this.choose_current(Side::C, cx)),
            )
            .on_action(cx.listener(|this, _: &EditLine, window, cx| this.begin_edit(window, cx)))
            .on_action(cx.listener(|this, _: &CopyLine, _window, cx| this.copy_current_line(cx)))
            .on_action(cx.listener(|this, _: &AutoSolve, _window, cx| this.reset_auto(cx)))
            .on_action(
                cx.listener(|this, _: &DeltasToConflicts, _window, cx| {
                    this.deltas_to_conflicts(cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ToggleWhitespace, _window, cx| this.toggle_whitespace(cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleTheme, window, cx| this.toggle_theme(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.on_cancel(window, cx)))
            .child(self.render_title_bar(cx))
            .child(self.render_command_bar(_window, cx));
        if self.is_merge() {
            root = root.child(self.render_merge_bar(cx));
        }
        root = root
            .child(self.render_workspace(&palette, &mono, cx))
            .child(self.render_status_bar(cx));

        if let Some(toast) = &self.toast {
            let message = toast.clone();
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(34.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(cx.theme().popover)
                            .border_1()
                            .border_color(cx.theme().border)
                            .text_xs()
                            .child(message),
                    ),
            );
        }
        if let Some(modal) = self.modal {
            root = root.child(self.render_modal(modal, cx));
        }
        if self.edit.is_some() {
            let overlay = div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.cancel_edit(window, cx);
                    }
                }))
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::Hsla {
                    h: 0.,
                    s: 0.,
                    l: 0.,
                    a: 0.45,
                })
                .child(self.render_edit_modal(cx));
            root = root.child(overlay);
        }
        root.into_any_element()
    }
}

fn scope_key(scope: GlobalScope) -> &'static str {
    match scope {
        GlobalScope::AllGroups => "all",
        GlobalScope::UnsolvedConflicts => "unsolved",
        GlobalScope::UnsolvedWhitespaceConflicts => "ws",
    }
}

impl Render for RdiffApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_root(window, cx)
    }
}
