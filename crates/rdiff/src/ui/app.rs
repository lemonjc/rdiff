//! Root application view: command bar, aligned input panes, overview bar,
//! merge output pane and merge/conflict actions.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    popover::Popover,
    status_bar::StatusBar,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ClipboardItem, Context, Entity, ExternalPaths,
    FocusHandle, InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Render, ScrollEvent, SharedString, Styled as _,
    Subscription, Window, div, px,
};
use rdiff_core::{AlignAnchor, GlobalScope, GroupKind, Side, TextEncoding, validate_anchors};

use crate::session::{InputSlot, LineEndingChoice, OutputEncodingChoice, Session};
use crate::settings::{Settings, ThemePref};
use crate::ui::paint::{self, Palette, ROW_HEIGHT};
use crate::view_model::{InputModel, OutputModel, row_line};

mod actions {
    gpui_kit::actions!(
        rdiff,
        [
            Save,
            SaveAs,
            Open,
            Reload,
            PasteInput,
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
enum Picker {
    InputEncoding(usize),
    OutputEncoding,
    OutputLineEnding,
}

#[derive(Clone, Debug)]
enum PendingAction {
    ManualAdd(AlignAnchor),
    ManualClear,
    GlobalChoose(Side, GlobalScope),
    Regex(String),
    ResetAuto,
    DeltasToConflicts,
    ApplyDiffOptions {
        settings: Box<Settings>,
    },
    Reload,
    ToggleMerge,
    SetInput {
        side: Option<usize>,
        slot: Box<InputSlot>,
        remember: Option<Vec<PathBuf>>,
        toast: Option<String>,
    },
    ClearInput(usize),
    DropPaths(Vec<PathBuf>),
    AdoptSession {
        session: Box<Session>,
        paths: Vec<PathBuf>,
    },
    SetInputEncoding {
        side: usize,
        encoding: Option<TextEncoding>,
    },
}

#[derive(Clone, Debug)]
enum Modal {
    Options,
    GlobalMenu,
    CloseConfirm,
    ConfirmModified(PendingAction),
    ConfirmLineEnding { path: PathBuf, close_after: bool },
}

#[derive(Clone, Debug, Default)]
struct OpenState {
    slots: [Option<PathBuf>; 3],
    output: Option<PathBuf>,
}

fn encoding_label_id(prefix: &str, label: &str) -> String {
    format!("{prefix}{}", label.to_ascii_lowercase().replace(' ', "-"))
}

pub struct RdiffApp {
    focus: FocusHandle,
    session: Session,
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
    active_pane: usize,
    selection: Option<(usize, usize)>,
    selection_anchor: Option<usize>,
    manual_anchors: Vec<AlignAnchor>,
    show_whitespace_chars: bool,
    highlight_whitespace_delta: bool,
    auto_advance: bool,
    advance_generation: u64,
    regex_input: Entity<InputState>,
    encoding_input: Entity<InputState>,
    picker: Option<Picker>,
    edit: Option<EditState>,
    edit_subscription: Option<Subscription>,
    modal: Option<Modal>,
    open_modal: Option<OpenState>,
    toast: Option<String>,
    saved_ok: Rc<Cell<bool>>,
}

impl RdiffApp {
    pub fn new(
        session: Session,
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
            KeyBinding::new("ctrl-o", Open, None),
            KeyBinding::new("f5", Reload, None),
            KeyBinding::new("ctrl-v", PasteInput, None),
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

        let show_whitespace_chars = settings.show_whitespace_chars;
        let highlight_whitespace_delta = settings.highlight_whitespace_delta;
        let auto_advance = settings.auto_advance;
        let lines = lines_from_session(&session);
        let model = Rc::new(InputModel::build(
            &session.rows,
            session.three_way(),
            session.merge_active(),
            session.doc.as_ref(),
        ));
        let output_model = if session.merge_active() {
            session
                .doc
                .as_ref()
                .map(|doc| Rc::new(OutputModel::build(doc)))
        } else {
            None
        };

        let regex_value = settings.regex_auto_merge.clone();
        let regex_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("正则自动合并（整行匹配）")
                .default_value(regex_value)
        });
        let encoding_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("编码标签，如 gbk / shift_jis"));

        let mut app = Self {
            focus,
            session,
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
            active_pane: 0,
            selection: None,
            selection_anchor: None,
            manual_anchors: Vec::new(),
            show_whitespace_chars,
            highlight_whitespace_delta,
            auto_advance,
            advance_generation: 0,
            regex_input,
            encoding_input,
            picker: None,
            edit: None,
            edit_subscription: None,
            modal: None,
            open_modal: None,
            toast: None,
            saved_ok,
        };
        app.saved_ok.set(!app.session.merge_active());
        app.sync_models(cx);
        app.pick_initial_selection();

        let entity = cx.entity();
        window.on_window_should_close(cx, move |window, cx| {
            entity.update(cx, |this, cx| this.should_close(window, cx))
        });
        app
    }

    fn is_merge(&self) -> bool {
        self.session.merge_active()
    }

    fn is_three_way(&self) -> bool {
        self.session.three_way()
    }

    fn modal_open(&self) -> bool {
        self.modal.is_some() || self.open_modal.is_some() || self.picker.is_some()
    }

    fn cancel_pending_advance(&mut self) {
        self.advance_generation = self.advance_generation.wrapping_add(1);
    }

    fn would_lose_changes(&self) -> bool {
        self.is_merge()
            && self
                .session
                .doc
                .as_ref()
                .is_some_and(|doc| doc.has_manual_changes())
    }

    /// Run an action directly, or ask for confirmation first when it would
    /// discard manual merge choices/edits.
    fn request(&mut self, action: PendingAction, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_pending_advance();
        if self.would_lose_changes() {
            self.modal = Some(Modal::ConfirmModified(action));
            cx.notify();
        } else {
            self.execute(action, window, cx);
        }
    }

    fn execute(&mut self, action: PendingAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            PendingAction::ManualAdd(anchor) => {
                self.manual_anchors.push(anchor);
                self.selection = None;
                self.selection_anchor = None;
                let count = self.manual_anchors.len();
                self.recompute_alignment(cx);
                self.toast = Some(format!("已添加手动对齐（共 {count} 个）并重新计算"));
            }
            PendingAction::ManualClear => {
                self.manual_anchors.clear();
                self.recompute_alignment(cx);
                self.toast = Some("已清除手动对齐并重新计算".to_owned());
            }
            PendingAction::GlobalChoose(side, scope) => {
                if let Some(doc) = self.session.doc.as_mut() {
                    doc.choose_global(side, scope);
                }
                self.mark_unsaved();
                self.modal = None;
                self.sync_models(cx);
            }
            PendingAction::Regex(pattern) => {
                let result = match self.session.doc.as_mut() {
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
            }
            PendingAction::ResetAuto => {
                if let Some(doc) = self.session.doc.as_mut() {
                    doc.reset_auto();
                }
                self.mark_unsaved();
                self.sync_models(cx);
                self.toast = Some("已自动解决所有简单冲突".to_owned());
            }
            PendingAction::DeltasToConflicts => {
                if let Some(doc) = self.session.doc.as_mut() {
                    doc.set_deltas_to_conflicts();
                }
                self.mark_unsaved();
                self.sync_models(cx);
                self.toast = Some("所有差异已设为冲突".to_owned());
            }
            PendingAction::ApplyDiffOptions { settings } => {
                self.settings = *settings;
                self.settings.save();
                self.session.options = self.settings.diff_options();
                self.recompute_alignment(cx);
                self.toast = Some("差异选项已应用并重新计算".to_owned());
            }
            PendingAction::Reload => self.reload_inputs_now(window, cx),
            PendingAction::ToggleMerge => self.toggle_merge_now(window, cx),
            PendingAction::SetInput {
                side,
                slot,
                remember,
                toast,
            } => {
                let target = side.unwrap_or(self.active_pane);
                let len = self.session.inputs.len();
                if target < len {
                    self.session.inputs[target] = *slot;
                } else if len < 3 {
                    self.session.inputs.push(*slot);
                } else {
                    self.session.inputs[2] = *slot;
                }
                self.after_inputs_changed(window, cx, remember, toast);
            }
            PendingAction::ClearInput(side) => self.clear_input_now(side, window, cx),
            PendingAction::DropPaths(paths) => self.apply_dropped_paths(&paths, window, cx),
            PendingAction::AdoptSession { session, paths } => {
                self.settings.remember_inputs(&paths);
                if let Some(output) = &session.output {
                    self.settings.remember_output(output);
                }
                self.settings.save();
                self.adopt_session(*session, window, cx);
            }
            PendingAction::SetInputEncoding { side, encoding } => {
                if let Some(slot) = self.session.inputs.get_mut(side) {
                    slot.set_encoding_override(encoding);
                    let label = slot.source.encoding.label();
                    let had_errors = slot.source.encoding_had_errors;
                    self.recompute_alignment(cx);
                    self.refresh_lines();
                    self.toast = Some(if had_errors {
                        format!("已按 {label} 重新解码（部分字节无法映射）")
                    } else if encoding.is_some() {
                        format!("已按 {label} 手动重新解码")
                    } else {
                        format!("已恢复自动检测：{label}")
                    });
                }
            }
        }
        cx.notify();
    }

    fn mark_unsaved(&mut self) {
        if self.session.merge_active() {
            self.saved_ok.set(false);
        }
    }

    fn refresh_lines(&mut self) {
        self.lines = lines_from_session(&self.session);
    }

    fn sync_models(&mut self, _cx: &mut Context<Self>) {
        self.model = Rc::new(InputModel::build(
            &self.session.rows,
            self.session.three_way(),
            self.session.merge_active(),
            self.session.doc.as_ref(),
        ));
        self.output_model = if self.session.merge_active() {
            self.session
                .doc
                .as_ref()
                .map(|doc| Rc::new(OutputModel::build(doc)))
        } else {
            None
        };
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

    /// Reset selection to the first unresolved conflict (merge mode) or the
    /// first row.
    fn pick_initial_selection(&mut self) {
        self.first_row = 0;
        self.h_offset = 0.0;
        self.output_first_row = 0;
        self.output_h_offset = 0.0;
        self.current_row = 0;
        self.current_group = None;
        self.current_output_row = None;
        self.selection = None;
        self.selection_anchor = None;
        if self.is_merge()
            && let Some(model) = &self.output_model
            && !model.groups.is_empty()
        {
            let first_conflict = model
                .groups
                .iter()
                .position(|group| group.is_unresolved_conflict());
            let group = first_conflict.unwrap_or(0);
            self.current_group = Some(group);
            self.current_row = model.groups[group]
                .rows
                .start
                .min(self.model.rows.len().saturating_sub(1));
            self.current_output_row = Some(model.group_first_row(group));
        }
    }

    // ---- session / input lifecycle ----

    fn open_open_modal(&mut self, cx: &mut Context<Self>) {
        if self.edit.is_some() {
            return;
        }
        self.cancel_pending_advance();
        let mut slots: [Option<PathBuf>; 3] = [None, None, None];
        for (idx, slot) in self.session.inputs.iter().take(3).enumerate() {
            if let Some(path) = slot.file_path() {
                slots[idx] = Some(path.to_path_buf());
            }
        }
        self.open_modal = Some(OpenState {
            slots,
            output: self.session.output.clone(),
        });
        self.modal = None;
        cx.notify();
    }

    fn open_recent_path(&mut self, path: &str, cx: &mut Context<Self>) {
        let mut state = OpenState::default();
        state.slots[0] = Some(PathBuf::from(path));
        self.open_modal = Some(state);
        cx.notify();
    }

    fn fill_open_slot(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(state) = self.open_modal.as_mut() else {
            return;
        };
        let path = PathBuf::from(path);
        if state.slots.iter().any(|slot| slot.as_ref() == Some(&path)) {
            return;
        }
        if let Some(slot) = state.slots.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(path);
        } else {
            state.slots[0] = Some(path);
        }
        cx.notify();
    }

    fn apply_open_modal(&mut self, merge: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.open_modal.clone() else {
            return;
        };
        let paths: Vec<PathBuf> = state.slots.iter().flatten().cloned().collect();
        if paths.is_empty() {
            self.toast = Some("请至少选择一个输入文件".to_owned());
            cx.notify();
            return;
        }
        let mut inputs = Vec::with_capacity(paths.len());
        for path in &paths {
            match InputSlot::from_file(path) {
                Ok(slot) => inputs.push(slot),
                Err(err) => {
                    self.toast = Some(err);
                    cx.notify();
                    return;
                }
            }
        }
        let output = if merge { state.output.clone() } else { None };
        let mut session = Session {
            inputs,
            output,
            merge,
            aliases: [None, None, None],
            ..Session::empty()
        };
        if let Err(err) = session.compute(&[]) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        self.open_modal = None;
        self.request(
            PendingAction::AdoptSession {
                session: Box::new(session),
                paths,
            },
            window,
            cx,
        );
    }

    fn adopt_session(&mut self, session: Session, window: &mut Window, cx: &mut Context<Self>) {
        self.session = session;
        self.manual_anchors.clear();
        self.selection = None;
        self.selection_anchor = None;
        self.edit = None;
        self.edit_subscription = None;
        self.modal = None;
        self.open_modal = None;
        self.picker = None;
        self.saved_ok.set(!self.session.merge_active());
        self.refresh_lines();
        self.sync_models(cx);
        self.pick_initial_selection();
        window.set_window_title("rdiff");
        cx.notify();
    }

    fn after_inputs_changed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        remember_inputs: Option<Vec<PathBuf>>,
        toast: Option<String>,
    ) {
        self.manual_anchors.clear();
        self.selection = None;
        self.selection_anchor = None;
        self.edit = None;
        self.edit_subscription = None;
        self.picker = None;
        if let Err(err) = self.session.compute(&[]) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        if let Some(paths) = remember_inputs {
            self.settings.remember_inputs(&paths);
            self.settings.save();
        }
        self.saved_ok.set(!self.session.merge_active());
        self.refresh_lines();
        self.sync_models(cx);
        self.pick_initial_selection();
        if let Some(message) = toast {
            self.toast = Some(message);
        }
        window.set_window_title("rdiff");
        cx.notify();
    }

    fn replace_input_file(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() {
            return;
        }
        let Some(path) = rfd::FileDialog::new().pick_file() else {
            return;
        };
        match InputSlot::from_file(&path) {
            Err(err) => {
                self.toast = Some(err);
                cx.notify();
            }
            Ok(slot) => {
                self.request(
                    PendingAction::SetInput {
                        side: Some(side),
                        slot: Box::new(slot),
                        remember: Some(vec![path]),
                        toast: None,
                    },
                    window,
                    cx,
                );
            }
        }
    }

    fn clear_input(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() || side >= self.session.inputs.len() {
            return;
        }
        self.request(PendingAction::ClearInput(side), window, cx);
    }

    fn clear_input_now(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        if side >= self.session.inputs.len() {
            return;
        }
        self.session.inputs.remove(side);
        for idx in side..2 {
            self.session.aliases[idx] = self.session.aliases[idx + 1].take();
        }
        self.session.aliases[2] = None;
        if self.session.inputs.is_empty() {
            self.session.output = None;
            self.session.merge = false;
        }
        self.after_inputs_changed(
            window,
            cx,
            None,
            Some(format!("已清空输入 {}", slot_letter(side))),
        );
    }

    fn paste_into_pane(
        &mut self,
        side: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.edit.is_some() {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            self.toast = Some("剪贴板没有可粘贴的文本".to_owned());
            cx.notify();
            return;
        };
        let target = side.unwrap_or(self.active_pane);
        let len = self.session.inputs.len();
        if len == 0 {
            self.session.merge = false;
        }
        let slot = InputSlot::from_memory(&text, "剪贴板文本");
        self.request(
            PendingAction::SetInput {
                side: Some(target),
                slot: Box::new(slot),
                remember: None,
                toast: Some("已粘贴剪贴板文本为输入".to_owned()),
            },
            window,
            cx,
        );
    }

    fn handle_drop(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() {
            return;
        }
        self.open_dropped_paths(paths.paths(), window, cx);
    }

    fn open_dropped_paths(
        &mut self,
        raw_paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if raw_paths.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = raw_paths.iter().take(3).cloned().collect();
        self.request(PendingAction::DropPaths(paths), window, cx);
    }

    fn apply_dropped_paths(
        &mut self,
        raw_paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if raw_paths.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = raw_paths.iter().take(3).cloned().collect();
        if raw_paths.len() > 3 {
            self.toast = Some("一次最多使用前三个文件".to_owned());
        }
        if paths.len() == 1 {
            // Drop a single file onto the active slot.
            let side = self.active_pane.min(2);
            match InputSlot::from_file(&paths[0]) {
                Err(err) => {
                    self.toast = Some(err);
                    cx.notify();
                }
                Ok(slot) => {
                    let len = self.session.inputs.len();
                    if side < len {
                        self.session.inputs[side] = slot;
                    } else if len < 3 {
                        self.session.inputs.push(slot);
                    } else {
                        self.session.inputs[2] = slot;
                    }
                    self.after_inputs_changed(window, cx, Some(paths), None);
                }
            }
            return;
        }
        let mut inputs = Vec::with_capacity(paths.len());
        for path in &paths {
            match InputSlot::from_file(path) {
                Ok(slot) => inputs.push(slot),
                Err(err) => {
                    self.toast = Some(err);
                    cx.notify();
                    return;
                }
            }
        }
        let mut session = Session {
            inputs,
            output: None,
            merge: false,
            aliases: [None, None, None],
            ..Session::empty()
        };
        if let Err(err) = session.compute(&[]) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        self.settings.remember_inputs(&paths);
        self.settings.save();
        self.adopt_session(session, window, cx);
    }

    fn reload_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() {
            return;
        }
        if self.session.inputs.is_empty() {
            self.toast = Some("没有可重载的输入".to_owned());
            cx.notify();
            return;
        }
        self.request(PendingAction::Reload, window, cx);
    }

    fn reload_inputs_now(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let (reloaded, skipped, errors) = self.session.reload_inputs();
        let mut parts = Vec::new();
        if reloaded > 0 {
            parts.push(format!("已重载 {reloaded} 个文件"));
        }
        if skipped > 0 {
            parts.push(format!("跳过 {skipped} 个内存输入"));
        }
        parts.extend(errors);
        self.manual_anchors.clear();
        self.selection = None;
        self.selection_anchor = None;
        if let Err(err) = self.session.compute(&[]) {
            parts.push(err);
        }
        self.saved_ok.set(!self.session.merge_active());
        self.refresh_lines();
        self.sync_models(cx);
        self.pick_initial_selection();
        self.toast = Some(parts.join(" · "));
        cx.notify();
    }

    fn toggle_merge_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() {
            return;
        }
        if self.session.inputs.len() < 2 || self.session.is_binary {
            self.toast = Some("需要两个文本输入才能切换合并视图".to_owned());
            cx.notify();
            return;
        }
        self.request(PendingAction::ToggleMerge, window, cx);
    }

    fn toggle_merge_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session.merge = !self.session.merge;
        let message = if self.session.merge {
            "已切换到合并视图"
        } else {
            "已切换到 diff 视图"
        }
        .to_owned();
        self.after_inputs_changed(window, cx, None, Some(message));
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
        self.cancel_pending_advance();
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
        self.cancel_pending_advance();
        self.toast = None;
        self.current_group = Some(group);
        self.current_row = row.min(self.model.rows.len().saturating_sub(1));
        self.current_output_row = Some(out_row);
        self.scroll_to_row(self.current_row);
        self.scroll_output_to_group(group);
        let _ = cx;
    }

    fn on_input_click(&mut self, side: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.active_pane = side.min(2);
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
        self.cancel_pending_advance();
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
        self.cancel_pending_advance();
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

    fn schedule_advance(&mut self, from: usize, delay_ms: u64, cx: &mut Context<Self>) {
        self.advance_generation = self.advance_generation.wrapping_add(1);
        let generation = self.advance_generation;
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(delay_ms));
        cx.spawn(async move |weak, cx| {
            timer.await;
            let _ = weak.update(cx, |this, cx| {
                if this.advance_generation == generation {
                    this.advance_to_next_unsolved(from, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---- merge choices ----

    fn choose_current(&mut self, side: Side, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() {
            return;
        }
        self.cancel_pending_advance();
        self.toast = None;
        let Some(group) = self.current_group else {
            return;
        };
        let outcome = {
            let Some(doc) = self.session.doc.as_mut() else {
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
                    let delay = self.settings.auto_advance_delay();
                    if delay == 0 {
                        self.advance_to_next_unsolved(group, cx);
                    } else {
                        self.schedule_advance(group, delay, cx);
                    }
                }
            }
        }
        cx.notify();
    }

    fn apply_global(
        &mut self,
        side: Side,
        scope: GlobalScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = None;
        self.request(PendingAction::GlobalChoose(side, scope), window, cx);
    }

    fn reset_auto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request(PendingAction::ResetAuto, window, cx);
    }

    fn deltas_to_conflicts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.request(PendingAction::DeltasToConflicts, window, cx);
    }

    fn apply_regex(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pattern = self.regex_input.read(cx).value().to_string();
        if pattern.trim().is_empty() {
            self.toast = Some("请输入正则表达式".to_owned());
            cx.notify();
            return;
        }
        if let Err(err) = rdiff_core::validate_regex(&pattern) {
            self.toast = Some(format!("正则无效：{err}"));
            cx.notify();
            return;
        }
        self.request(PendingAction::Regex(pattern), window, cx);
    }

    fn toggle_diff_option(&mut self, which: u8, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        match which {
            0 => next.ignore_case = !next.ignore_case,
            1 => next.ignore_numbers = !next.ignore_numbers,
            _ => next.ignore_comments = !next.ignore_comments,
        }
        self.modal = None;
        self.request(
            PendingAction::ApplyDiffOptions {
                settings: Box::new(next),
            },
            window,
            cx,
        );
    }

    // ---- manual alignment ----

    fn add_manual_anchor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((start, end)) = self.selection else {
            self.toast = Some("请先在输入窗格选择行范围（Shift+点击扩展）".to_owned());
            cx.notify();
            return;
        };
        let three_way = self.is_three_way();
        let sides = if three_way { 3 } else { 2 };
        if self.session.inputs.len() < sides {
            return;
        }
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
                let label = slot_letter(side);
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
        anchors.push(anchor.clone());
        let len_a = self.session.inputs[0].source.lines.len();
        let len_b = self.session.inputs[1].source.lines.len();
        let len_c = three_way.then(|| self.session.inputs[2].source.lines.len());
        if let Err(err) = validate_anchors(&anchors, len_a, len_b, len_c) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        let _ = anchors;
        self.request(PendingAction::ManualAdd(anchor), window, cx);
    }

    fn clear_manual_anchors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.manual_anchors.is_empty() {
            return;
        }
        self.request(PendingAction::ManualClear, window, cx);
    }

    fn recompute_alignment(&mut self, cx: &mut Context<Self>) {
        if let Err(err) = self.session.compute(&self.manual_anchors) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        if self.session.merge_active() {
            self.mark_unsaved();
        }
        self.sync_models(cx);
        self.pick_initial_selection();
        cx.notify();
    }

    // ---- output editing ----

    fn begin_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() || self.modal_open() {
            return;
        }
        self.cancel_pending_advance();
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
        let edited = match self.session.doc.as_mut() {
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
        self.cancel_pending_advance();
        if self.picker.is_some() {
            self.picker = None;
            cx.notify();
            return;
        }
        if self.edit.is_some() {
            self.cancel_edit(window, cx);
        } else if self.open_modal.is_some() {
            self.open_modal = None;
            cx.notify();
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
        let result = crate::engine::write_output(path, &self.session);
        match result {
            Ok(()) => {
                self.session.output = Some(path.to_path_buf());
                self.settings.remember_output(path);
                self.settings.save();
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
        self.save_with(false, cx);
    }

    fn save_as(&mut self, cx: &mut Context<Self>) {
        self.save_as_with(false, cx);
    }

    fn save_with(&mut self, close_after: bool, cx: &mut Context<Self>) {
        if !self.is_merge() {
            return;
        }
        match self.session.output.clone() {
            Some(path) => self.save_to(path, close_after, cx),
            None => self.save_as_with(close_after, cx),
        }
    }

    fn save_as_with(&mut self, close_after: bool, cx: &mut Context<Self>) {
        if !self.is_merge() {
            return;
        }
        let existing = self.session.output.clone();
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
            self.save_to(path, close_after, cx);
        }
    }

    /// Save to `path`, first asking to confirm the line ending when the
    /// automatic choice encounters conflicting input styles.
    fn save_to(&mut self, path: PathBuf, close_after: bool, cx: &mut Context<Self>) {
        if self.session.line_ending_prompt_needed() {
            self.picker = None;
            self.modal = Some(Modal::ConfirmLineEnding { path, close_after });
            cx.notify();
            return;
        }
        self.write_output_to(&path, cx);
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
        self.show_whitespace_chars = !self.show_whitespace_chars;
        self.settings.show_whitespace_chars = self.show_whitespace_chars;
        self.settings.save();
        cx.notify();
    }

    fn toggle_highlight_ws(&mut self, cx: &mut Context<Self>) {
        self.highlight_whitespace_delta = !self.highlight_whitespace_delta;
        self.settings.highlight_whitespace_delta = self.highlight_whitespace_delta;
        self.settings.save();
        cx.notify();
    }

    fn request_input_encoding(
        &mut self,
        side: usize,
        encoding: Option<TextEncoding>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker = None;
        self.focus.focus(window, cx);
        self.request(
            PendingAction::SetInputEncoding { side, encoding },
            window,
            cx,
        );
        cx.notify();
    }

    fn set_output_encoding(
        &mut self,
        choice: OutputEncodingChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker = None;
        self.focus.focus(window, cx);
        self.session.output_encoding_choice = choice;
        self.session.refresh_output_settings();
        if self.session.merge_active() {
            self.mark_unsaved();
        }
        cx.notify();
    }

    fn set_output_line_ending(
        &mut self,
        choice: LineEndingChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker = None;
        self.focus.focus(window, cx);
        self.session.output_line_ending_choice = choice;
        self.session.refresh_output_settings();
        if self.session.merge_active() {
            self.mark_unsaved();
        }
        cx.notify();
    }

    fn output_encoding_choice_button(
        entity: Entity<RdiffApp>,
        id: &str,
        label: &str,
        choice: OutputEncodingChoice,
        selected: bool,
    ) -> Button {
        Button::new(id.to_owned())
            .small()
            .ghost()
            .label(label.to_owned())
            .toggled(selected)
            .on_click(move |_, window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_output_encoding(choice, window, cx);
                    cx.notify();
                });
            })
    }

    fn output_line_ending_choice_button(
        entity: Entity<RdiffApp>,
        id: &str,
        label: &str,
        choice: LineEndingChoice,
        selected: bool,
    ) -> Button {
        Button::new(id.to_owned())
            .small()
            .ghost()
            .label(label.to_owned())
            .toggled(selected)
            .on_click(move |_, window, cx| {
                entity.update(cx, |app, cx| {
                    app.set_output_line_ending(choice, window, cx);
                    cx.notify();
                });
            })
    }

    /// Dropdown to override the encoding of one input slot (auto detection,
    /// explicit list, or a typed label). Re-decoding goes through the
    /// confirmation guard when manual merge changes exist.
    fn render_input_encoding_picker(&self, side: usize, cx: &mut Context<Self>) -> Popover {
        let current = self
            .session
            .inputs
            .get(side)
            .map(|slot| (slot.source.encoding, slot.encoding_manual));
        let is_open = self.picker == Some(Picker::InputEncoding(side));
        let entity = cx.entity();
        let open_entity = entity.clone();
        let input_entity = self.encoding_input.clone();
        let trigger_label = match current {
            Some((encoding, manual)) => format!(
                "{}·{} ▾",
                encoding.label(),
                if manual { "手动" } else { "自动" }
            ),
            None => "—".to_owned(),
        };
        Popover::new(format!("pane-encoding-picker-{side}"))
            .open(is_open)
            .on_open_change(move |&now_open, window, cx: &mut App| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(Picker::InputEncoding(side));
                        app.toast = None;
                        let input = app.encoding_input.clone();
                        input.update(cx, |state, cx| state.set_value("", window, cx));
                        cx.notify();
                    } else if app.picker == Some(Picker::InputEncoding(side)) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                        cx.notify();
                    }
                });
            })
            .trigger(
                Button::new(format!("pane-encoding-btn-{side}"))
                    .small()
                    .ghost()
                    .label(trigger_label),
            )
            .content(move |_state, _window, cx| {
                let mut menu = v_flex().w(px(230.)).gap_1().child(
                    div()
                        .text_xs()
                        .font_medium()
                        .child("输入编码（重新解码当前文件）"),
                );
                let manual = current.map(|(_, manual)| manual).unwrap_or(false);
                let current_encoding = current.map(|(encoding, _)| encoding);
                let auto_entity = entity.clone();
                menu = menu.child(
                    Button::new(format!("pane-encoding-auto-{side}"))
                        .small()
                        .ghost()
                        .label("自动检测")
                        .toggled(!manual)
                        .on_click(move |_, window, cx| {
                            auto_entity.update(cx, |app, cx| {
                                app.request_input_encoding(side, None, window, cx);
                                cx.notify();
                            });
                        }),
                );
                for &label in TextEncoding::CHOICES {
                    let item_entity = entity.clone();
                    let selected = manual
                        && TextEncoding::from_label(label)
                            .is_some_and(|ec| current_encoding == Some(ec));
                    menu = menu.child(
                        Button::new(encoding_label_id(&format!("pane-encoding-{side}-"), label))
                            .small()
                            .ghost()
                            .label(label)
                            .toggled(selected)
                            .on_click(move |_, window, cx| {
                                let Some(encoding) = TextEncoding::from_label(label) else {
                                    return;
                                };
                                item_entity.update(cx, |app, cx| {
                                    app.request_input_encoding(side, Some(encoding), window, cx);
                                    cx.notify();
                                });
                            }),
                    );
                }
                let apply_entity = entity.clone();
                let input_for_click = input_entity.clone();
                menu = menu
                    .child(div().border_t_1().border_color(cx.theme().border))
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(Input::new(&input_entity).w(px(140.)))
                            .child(
                                Button::new(format!("pane-encoding-apply-{side}"))
                                    .small()
                                    .label("应用")
                                    .on_click(move |_, window, cx| {
                                        let raw = input_for_click.read(cx).value().to_string();
                                        apply_entity.update(cx, |app, cx| {
                                            let Some(encoding) = TextEncoding::from_label(&raw)
                                            else {
                                                app.toast =
                                                    Some(format!("无法识别的编码标签：{raw}"));
                                                cx.notify();
                                                return;
                                            };
                                            app.request_input_encoding(
                                                side,
                                                Some(encoding),
                                                window,
                                                cx,
                                            );
                                            cx.notify();
                                        });
                                    }),
                            ),
                    );
                menu
            })
    }

    fn render_output_encoding_picker(&self, cx: &mut Context<Self>) -> Popover {
        let is_open = self.picker == Some(Picker::OutputEncoding);
        let choice = self.session.output_encoding_choice;
        let input_count = self.session.inputs.len();
        let entity = cx.entity();
        let open_entity = entity.clone();
        let input_entity = self.encoding_input.clone();
        let trigger_label = format!("编码 {} ▾", self.session.output_settings.encoding.label());
        Popover::new("output-encoding-picker")
            .open(is_open)
            .on_open_change(move |&now_open, window, cx: &mut App| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(Picker::OutputEncoding);
                        app.toast = None;
                        let input = app.encoding_input.clone();
                        input.update(cx, |state, cx| state.set_value("", window, cx));
                        cx.notify();
                    } else if app.picker == Some(Picker::OutputEncoding) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                        cx.notify();
                    }
                });
            })
            .trigger(
                Button::new("output-encoding-btn")
                    .small()
                    .ghost()
                    .label(trigger_label),
            )
            .content(move |_state, _window, cx| {
                let mut menu = v_flex()
                    .w(px(240.))
                    .gap_1()
                    .child(div().text_xs().font_medium().child("输出编码"));
                menu = menu.child(Self::output_encoding_choice_button(
                    entity.clone(),
                    "output-encoding-auto",
                    "自动（沿用 A）",
                    OutputEncodingChoice::Auto,
                    choice == OutputEncodingChoice::Auto,
                ));
                for (idx, name) in [(0usize, "来自 A"), (1, "来自 B"), (2, "来自 C")] {
                    if idx >= input_count {
                        continue;
                    }
                    let id = format!("output-encoding-{}", ["a", "b", "c"][idx]);
                    menu = menu.child(Self::output_encoding_choice_button(
                        entity.clone(),
                        &id,
                        name,
                        OutputEncodingChoice::Input(idx),
                        choice == OutputEncodingChoice::Input(idx),
                    ));
                }
                menu = menu.child(div().border_t_1().border_color(cx.theme().border));
                for &label in TextEncoding::CHOICES {
                    let Some(encoding) = TextEncoding::from_label(label) else {
                        continue;
                    };
                    let target = OutputEncodingChoice::Encoding(encoding);
                    menu = menu.child(Self::output_encoding_choice_button(
                        entity.clone(),
                        &encoding_label_id("output-encoding-", label),
                        label,
                        target,
                        choice == target,
                    ));
                }
                let apply_entity = entity.clone();
                let input_for_click = input_entity.clone();
                menu = menu
                    .child(div().border_t_1().border_color(cx.theme().border))
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(Input::new(&input_entity).w(px(140.)))
                            .child(
                                Button::new("output-encoding-apply")
                                    .small()
                                    .label("应用")
                                    .on_click(move |_, window, cx| {
                                        let raw = input_for_click.read(cx).value().to_string();
                                        apply_entity.update(cx, |app, cx| {
                                            let Some(encoding) = TextEncoding::from_label(&raw)
                                            else {
                                                app.toast =
                                                    Some(format!("无法识别的编码标签：{raw}"));
                                                cx.notify();
                                                return;
                                            };
                                            app.set_output_encoding(
                                                OutputEncodingChoice::Encoding(encoding),
                                                window,
                                                cx,
                                            );
                                            cx.notify();
                                        });
                                    }),
                            ),
                    );
                menu
            })
    }

    fn render_output_line_ending_picker(&self, cx: &mut Context<Self>) -> Popover {
        let is_open = self.picker == Some(Picker::OutputLineEnding);
        let choice = self.session.output_line_ending_choice;
        let entity = cx.entity();
        let open_entity = entity.clone();
        let trigger_label = match choice {
            LineEndingChoice::Auto => format!(
                "行尾 自动({}) ▾",
                self.session.output_settings.line_ending.label()
            ),
            explicit => format!("行尾 {} ▾", explicit.label()),
        };
        Popover::new("output-line-ending-picker")
            .open(is_open)
            .on_open_change(move |&now_open, window, cx: &mut App| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(Picker::OutputLineEnding);
                        app.toast = None;
                        cx.notify();
                    } else if app.picker == Some(Picker::OutputLineEnding) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                        cx.notify();
                    }
                });
            })
            .trigger(
                Button::new("output-line-ending-btn")
                    .small()
                    .ghost()
                    .label(trigger_label),
            )
            .content(move |_state, _window, _cx| {
                let mut menu = v_flex()
                    .w(px(180.))
                    .gap_1()
                    .child(div().text_xs().font_medium().child("输出行尾"));
                for (label, id, target) in [
                    ("自动（按输入）", "output-le-auto", LineEndingChoice::Auto),
                    ("LF", "output-le-lf", LineEndingChoice::Lf),
                    ("CRLF", "output-le-crlf", LineEndingChoice::CrLf),
                    ("CR", "output-le-cr", LineEndingChoice::Cr),
                ] {
                    menu = menu.child(Self::output_line_ending_choice_button(
                        entity.clone(),
                        id,
                        label,
                        target,
                        choice == target,
                    ));
                }
                menu
            })
    }

    fn toggle_auto_advance(&mut self, cx: &mut Context<Self>) {
        self.auto_advance = !self.auto_advance;
        self.settings.auto_advance = self.auto_advance;
        self.settings.save();
        cx.notify();
    }

    // ---- rendering ----

    fn mode_name(&self) -> String {
        if self.session.is_binary {
            return "二进制文件".to_owned();
        }
        match (self.session.merge, self.session.inputs.len()) {
            (true, 3) => "三路合并",
            (true, 2) => "两文件合并",
            (true, 1) => "合并（等待更多输入）",
            (false, 3) => "三路 diff",
            (false, 2) => "双栏 diff",
            (false, 1) => "单文件（等待第二输入）",
            _ => "未打开文件",
        }
        .to_owned()
    }

    fn side_role_label(&self, side: usize) -> &'static str {
        let merge = self.session.merge;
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
        let mode = self.mode_name();
        let subtitle = if self.is_merge() {
            if let Some(output) = &self.session.output {
                format!("{mode} · {}", output.display())
            } else {
                format!("{mode} · 输出未保存")
            }
        } else {
            mode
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
                            .child("Ctrl+O 打开 · F5 重载 · F8 下一个差异 · F7 下一个未解决 · Alt+1/2/3 采用 · Ctrl+S 保存"),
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
        let has_diff_rows = self.model.changed.iter().any(|changed| *changed);

        h_flex()
            .h_9()
            .flex_none()
            .px_3()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                Button::new("open-btn")
                    .small()
                    .label("打开…")
                    .on_click(cx.listener(|this, _, _window, cx| this.open_open_modal(cx))),
            )
            .child(
                Button::new("paste-input-btn")
                    .small()
                    .label("粘贴输入")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.paste_into_pane(None, window, cx)),
                    ),
            )
            .when(self.session.has_file_inputs(), |this| {
                this.child(
                    Button::new("reload-btn").small().label("重载").on_click(
                        cx.listener(|this, _, window, cx| this.reload_inputs(window, cx)),
                    ),
                )
            })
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
            .when(
                self.session.inputs.len() >= 2 && !self.session.is_binary,
                |this| {
                    this.child(
                        Button::new("merge-toggle-btn")
                            .small()
                            .label("合并视图")
                            .toggled(self.session.merge)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_merge_mode(window, cx)
                            })),
                    )
                },
            )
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
                    .disabled(!has_diff_rows)
                    .on_click(cx.listener(|this, _, _window, cx| this.nav_delta(1, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("options-btn")
                    .small()
                    .label("选项…")
                    .on_click(cx.listener(|this, _, _window, cx| {
                        this.modal = Some(Modal::Options);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("whitespace-btn")
                    .small()
                    .label("显示空白")
                    .toggled(self.show_whitespace_chars)
                    .on_click(cx.listener(|this, _, _window, cx| this.toggle_whitespace(cx))),
            )
            .child(
                Button::new("manual-add-btn")
                    .small()
                    .label("添加手动对齐")
                    .disabled(!has_selection)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.add_manual_anchor(window, cx)),
                    ),
            )
            .when(anchor_count > 0, |this| {
                this.child(
                    Button::new("manual-clear-btn")
                        .small()
                        .label(format!("清除手动对齐 ({anchor_count})"))
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.clear_manual_anchors(window, cx)
                            }),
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
                    .on_click(cx.listener(|this, _, window, cx| this.reset_auto(window, cx))),
            )
            .child(
                Button::new("deltas-to-conflicts-btn")
                    .small()
                    .label("全部设为冲突")
                    .on_click(
                        cx.listener(|this, _, window, cx| this.deltas_to_conflicts(window, cx)),
                    ),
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
                    .on_click(cx.listener(|this, _, window, cx| this.apply_regex(window, cx))),
            );
        bar.into_any_element()
    }

    fn render_pane_header(&mut self, side: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = paint::palette(cx);
        let role = self.side_role_label(side);
        let labels = self.session.pane_labels();
        let present = side < self.session.inputs.len();
        let (name, meta) = if present {
            let slot = &self.session.inputs[side];
            let name = labels.get(side).cloned().unwrap_or_default();
            (name, slot.source.line_ending.label().to_owned())
        } else {
            ("等待输入…".to_owned(), "—".to_owned())
        };
        let encoding_picker = if present {
            Some(self.render_input_encoding_picker(side, cx))
        } else {
            None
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
            .when_some(encoding_picker, |this, picker| this.child(picker))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(meta),
            )
            .child(
                Button::new(format!("pane-replace-{side}"))
                    .small()
                    .ghost()
                    .label("更换")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.replace_input_file(side, window, cx)
                    })),
            )
            .when(present, |this| {
                this.child(
                    Button::new(format!("pane-clear-{side}"))
                        .small()
                        .ghost()
                        .label("清空")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.clear_input(side, window, cx)
                        })),
                )
            })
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
            show_whitespace: self.show_whitespace_chars,
            highlight_whitespace_delta: self.highlight_whitespace_delta,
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

    fn render_placeholder_pane(
        &mut self,
        side: usize,
        _palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(self.render_pane_header(side, cx))
            .child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("等待第二个输入"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("拖放文件、粘贴剪贴板或点击「更换」打开文件"),
                    )
                    .child(
                        Button::new(format!("placeholder-paste-{side}"))
                            .small()
                            .label("粘贴剪贴板")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.paste_into_pane(Some(side), window, cx)
                            })),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _event: &MouseDownEvent, _window, cx| {
                            this.active_pane = side.min(2);
                            cx.notify();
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
            .session
            .output
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "未命名（保存时选择路径）".to_owned());
        let can_edit = self
            .current_output_row
            .and_then(|row_idx| model.rows.get(row_idx))
            .is_some_and(|row| row.line.is_some());
        let encoding_picker = self.render_output_encoding_picker(cx);
        let line_ending_picker = self.render_output_line_ending_picker(cx);
        let line_ending_chip = if self.session.output_settings.line_ending_conflict {
            Some(format!(
                "输入行尾不一致：{}；当前按 {} 保存",
                self.session.line_ending_conflict_detail(),
                self.session.output_settings.line_ending.label()
            ))
        } else {
            None
        };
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
            .when_some(line_ending_chip, |this, chip| {
                this.child(
                    div()
                        .min_w_0()
                        .max_w(px(300.))
                        .truncate()
                        .text_xs()
                        .text_color(cx.theme().warning)
                        .child(chip),
                )
            })
            .child(encoding_picker)
            .child(line_ending_picker)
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
            show_whitespace: self.show_whitespace_chars,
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
        if self.session.is_binary {
            return self.render_binary_notice(cx);
        }
        let count = self.session.inputs.len();
        let pane_count = count.max(2);
        let mut panes = h_flex().flex_1().min_w_0().min_h_0().items_stretch();
        for side in 0..pane_count {
            if side < count {
                panes = panes.child(self.render_input_pane(side, palette, mono, cx));
            } else {
                panes = panes.child(self.render_placeholder_pane(side, palette, cx));
            }
        }
        panes = panes.child(self.render_overview(palette, cx));

        let mut column = v_flex().flex_1().min_w_0().min_h_0();
        column = column.child(div().flex_1().min_h_0().flex().child(panes));
        if self.is_merge() {
            column = column.child(self.render_output_area(palette, mono, cx));
        }
        column.into_any_element()
    }

    fn render_empty_state(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let recent: Vec<String> = self
            .settings
            .recent_inputs
            .iter()
            .take(8)
            .cloned()
            .collect();
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .child(div().text_lg().font_medium().child("rdiff"))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("打开、拖放或粘贴 2–3 个文件开始比较 / 合并"),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("empty-open-btn")
                            .label("打开文件… (Ctrl+O)")
                            .on_click(cx.listener(|this, _, _window, cx| this.open_open_modal(cx))),
                    )
                    .child(
                        Button::new("empty-paste-btn")
                            .label("粘贴剪贴板为输入")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.paste_into_pane(None, window, cx)
                            })),
                    ),
            )
            .when(!recent.is_empty(), |this| {
                this.child(
                    v_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("最近文件"),
                        )
                        .child(h_flex().gap_1().children(recent.into_iter().map(|path| {
                            let label = path.clone();
                            Button::new(format!("recent-empty-{path}"))
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.open_recent_path(&path, cx)
                                }))
                        }))),
                )
            })
            .into_any_element()
    }

    fn render_binary_notice(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (title, detail) = if self.session.binary_copy_source.is_some() {
            (
                "二进制文件相同",
                "输入文件按字节相同，没有文本 diff 可显示。",
            )
        } else {
            (
                "二进制文件不同",
                "输入包含二进制内容且字节不同，无法进行文本合并。",
            )
        };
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
            )
            .into_any_element()
    }

    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mode = self.mode_name();
        let total = self.model.rows.len();
        let left_extra = if total == 0 {
            if self.session.inputs.is_empty() {
                String::new()
            } else {
                "空".to_owned()
            }
        } else {
            format!("行 {}/{}", self.current_row + 1, total)
        };
        let right_text = if self.is_merge() {
            let (unsolved, whitespace) = self
                .output_model
                .as_ref()
                .map(|model| (model.unsolved, model.whitespace_conflicts))
                .unwrap_or((0, 0));
            format!(
                "未解决冲突 {} · 空白冲突 {} · 输出编码 {} · 行尾 {}",
                unsolved,
                whitespace,
                self.session.output_settings.encoding.label(),
                self.session.output_settings.line_ending.label()
            )
        } else if self.session.is_binary {
            format!("{} 个输入", self.session.inputs.len())
        } else if self.session.inputs.is_empty() {
            String::new()
        } else {
            let changed = self
                .model
                .changed
                .iter()
                .filter(|changed| **changed)
                .count();
            let first = &self.session.inputs[0].source;
            format!(
                "差异行 {} · 编码 {} · 行尾 {}",
                changed,
                first.encoding.label(),
                first.line_ending.label()
            )
        };
        StatusBar::new()
            .left(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(if left_extra.is_empty() {
                        mode
                    } else {
                        format!("{mode} · {left_extra}")
                    }),
            )
            .right(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(right_text),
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
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_global(side, scope, window, cx)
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
                                this.save_with(true, cx);
                                if this.modal.is_none() && this.saved_ok.get() {
                                    window.remove_window();
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_open_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.open_modal.clone() else {
            return div().into_any_element();
        };
        let mut panel = v_flex()
            .w(px(640.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("打开文件"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("选择 1–3 个输入文件；填写输出路径后点击「合并」，否则点击「比较」。"),
            );

        for slot in 0..3 {
            let path_label = state.slots[slot]
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "未选择".to_owned());
            let present = state.slots[slot].is_some();
            panel = panel.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(24.))
                            .text_xs()
                            .font_medium()
                            .child(slot_letter(slot)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .child(path_label),
                    )
                    .child(
                        Button::new(format!("open-slot-{slot}-pick"))
                            .small()
                            .label("选择…")
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                if let Some(path) = rfd::FileDialog::new().pick_file() {
                                    if let Some(state) = this.open_modal.as_mut() {
                                        state.slots[slot] = Some(path);
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new(format!("open-slot-{slot}-clear"))
                            .small()
                            .label("清空")
                            .disabled(!present)
                            .on_click(cx.listener(move |this, _, _window, cx| {
                                if let Some(state) = this.open_modal.as_mut() {
                                    state.slots[slot] = None;
                                }
                                cx.notify();
                            })),
                    ),
            );
        }

        let output_label = state
            .output
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "未选择（保存时再选）".to_owned());
        let output_present = state.output.is_some();
        panel = panel
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w(px(24.)).text_xs().font_medium().child("输出"))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .child(output_label),
                    )
                    .child(
                        Button::new("open-output-pick")
                            .small()
                            .label("选择…")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("merged.txt")
                                    .save_file()
                                {
                                    if let Some(state) = this.open_modal.as_mut() {
                                        state.output = Some(path);
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("open-output-clear")
                            .small()
                            .label("清空")
                            .disabled(!output_present)
                            .on_click(cx.listener(|this, _, _window, cx| {
                                if let Some(state) = this.open_modal.as_mut() {
                                    state.output = None;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .child(div().border_t_1().border_color(cx.theme().border));

        let recent: Vec<String> = self
            .settings
            .recent_inputs
            .iter()
            .take(8)
            .cloned()
            .collect();
        if !recent.is_empty() {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("最近文件（点击填入首个空槽）"),
            );
            panel = panel.child(h_flex().gap_1().children(recent.into_iter().map(|path| {
                let label = path.clone();
                Button::new(format!("open-recent-{path}"))
                    .small()
                    .label(label)
                    .on_click(
                        cx.listener(move |this, _, _window, cx| this.fill_open_slot(&path, cx)),
                    )
            })));
        }

        panel = panel.child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("open-cancel-btn")
                        .small()
                        .label("取消")
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.open_modal = None;
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("open-compare-btn")
                        .small()
                        .label("比较")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_open_modal(false, window, cx)
                        })),
                )
                .child(
                    Button::new("open-merge-btn")
                        .small()
                        .primary()
                        .label("合并")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.apply_open_modal(true, window, cx)
                        })),
                ),
        );
        panel.into_any_element()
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

    fn render_options_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = v_flex()
            .w(px(460.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("差异与显示选项"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("忽略选项改变行匹配并重新计算对齐/合并；显示选项仅影响绘制。"),
            );
        for (label, id, which, toggled) in [
            (
                "忽略大小写",
                "opt-ignore-case-btn",
                0u8,
                self.settings.ignore_case,
            ),
            (
                "忽略数字",
                "opt-ignore-numbers-btn",
                1u8,
                self.settings.ignore_numbers,
            ),
            (
                "忽略 C/C++ 注释",
                "opt-ignore-comments-btn",
                2u8,
                self.settings.ignore_comments,
            ),
        ] {
            panel = panel.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_xs().child(label))
                    .child(
                        Button::new(id)
                            .small()
                            .label(if toggled { "开" } else { "关" })
                            .toggled(toggled)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.toggle_diff_option(which, window, cx)
                            })),
                    ),
            );
        }
        panel = panel
            .child(div().border_t_1().border_color(cx.theme().border))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .child("显示空白字符（空格 · / Tab →）"),
                    )
                    .child(
                        Button::new("opt-show-ws-chars-btn")
                            .small()
                            .label(if self.show_whitespace_chars {
                                "开"
                            } else {
                                "关"
                            })
                            .toggled(self.show_whitespace_chars)
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.toggle_whitespace(cx)),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .child("高亮空白差异（摘要列/行底色）"),
                    )
                    .child(
                        Button::new("opt-highlight-ws-btn")
                            .small()
                            .label(if self.highlight_whitespace_delta {
                                "开"
                            } else {
                                "关"
                            })
                            .toggled(self.highlight_whitespace_delta)
                            .on_click(
                                cx.listener(|this, _, _window, cx| this.toggle_highlight_ws(cx)),
                            ),
                    ),
            )
            .child(
                h_flex().justify_end().child(
                    Button::new("options-close-btn")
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

    fn render_confirm_modified(&mut self, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .w(px(440.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("输出已修改"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("当前合并结果包含手动选择或编辑，继续将重置这些修改。是否继续？"),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("confirm-cancel-btn")
                            .small()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("confirm-continue-btn")
                            .small()
                            .primary()
                            .label("继续")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let Some(Modal::ConfirmModified(action)) = this.modal.take() else {
                                    return;
                                };
                                this.execute(action, window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_line_ending_confirm(&mut self, path: PathBuf, cx: &mut Context<Self>) -> AnyElement {
        let ending = self.session.output_settings.line_ending.label();
        let detail = self.session.line_ending_conflict_detail();
        v_flex()
            .w(px(460.))
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .child(div().text_sm().font_medium().child("输入行尾不一致"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!(
                        "输入行尾：{detail}。当前按 {ending} 保存到 {}。",
                        path.display()
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("如需其他行尾，请取消后在输出栏选择行尾再保存。"),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("le-save-cancel-btn")
                            .small()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _window, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("le-save-confirm-btn")
                            .small()
                            .primary()
                            .label(format!("按 {ending} 保存"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let Some(Modal::ConfirmLineEnding { path, close_after }) =
                                    this.modal.take()
                                else {
                                    return;
                                };
                                this.write_output_to(&path, cx);
                                if close_after && this.saved_ok.get() {
                                    window.remove_window();
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_modal(&mut self, modal: Modal, cx: &mut Context<Self>) -> AnyElement {
        let panel = match modal {
            Modal::Options => self.render_options_modal(cx),
            Modal::GlobalMenu => self.render_global_menu(cx),
            Modal::CloseConfirm => self.render_close_confirm(cx),
            Modal::ConfirmModified(_) => self.render_confirm_modified(cx),
            Modal::ConfirmLineEnding { path, .. } => self.render_line_ending_confirm(path, cx),
        };
        modal_overlay(cx).child(panel).into_any_element()
    }

    fn render_root(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
            .on_action(cx.listener(|this, _: &Open, _window, cx| this.open_open_modal(cx)))
            .on_action(cx.listener(|this, _: &Reload, window, cx| this.reload_inputs(window, cx)))
            .on_action(cx.listener(|this, _: &PasteInput, window, cx| {
                this.paste_into_pane(None, window, cx)
            }))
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
            .on_action(cx.listener(|this, _: &AutoSolve, window, cx| this.reset_auto(window, cx)))
            .on_action(cx.listener(|this, _: &DeltasToConflicts, window, cx| {
                this.deltas_to_conflicts(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ToggleWhitespace, _window, cx| this.toggle_whitespace(cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleTheme, window, cx| this.toggle_theme(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.on_cancel(window, cx)))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_drop(paths, window, cx)
            }))
            .child(self.render_title_bar(cx))
            .child(self.render_command_bar(_window, cx));
        if self.is_merge() {
            root = root.child(self.render_merge_bar(cx));
        }
        let workspace = if self.session.inputs.is_empty() && !self.session.is_binary {
            self.render_empty_state(cx)
        } else {
            self.render_workspace(&palette, &mono, cx)
        };
        root = root.child(workspace).child(self.render_status_bar(cx));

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
        if let Some(modal) = self.modal.clone() {
            root = root.child(self.render_modal(modal, cx));
        }
        if self.open_modal.is_some() {
            root = root.child(modal_overlay(cx).child(self.render_open_modal(cx)));
        }
        if self.edit.is_some() {
            let overlay = modal_overlay(cx)
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.cancel_edit(window, cx);
                    }
                }))
                .child(self.render_edit_modal(cx));
            root = root.child(overlay);
        }
        root.into_any_element()
    }
}

fn modal_overlay(cx: &Context<RdiffApp>) -> gpui_kit::Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(cx.theme().overlay)
}

fn lines_from_session(session: &Session) -> Rc<[Vec<String>; 3]> {
    let mut lines: [Vec<String>; 3] = Default::default();
    for (idx, slot) in session.inputs.iter().take(3).enumerate() {
        lines[idx] = slot.source.lines.clone();
    }
    Rc::new(lines)
}

fn slot_letter(side: usize) -> &'static str {
    match side {
        0 => "A",
        1 => "B",
        _ => "C",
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{ClipboardItem, TestAppContext, WindowHandle, size};
    use rdiff_core::LineEnding;

    fn open_app(
        cx: &mut TestAppContext,
        session: Session,
        settings: Settings,
    ) -> (WindowHandle<Root>, Entity<RdiffApp>, Rc<Cell<bool>>) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT_TEST: AtomicUsize = AtomicUsize::new(0);
        cx.update(gpui_kit::init);
        let mut settings = settings;
        if settings.path_override.is_none() {
            let dir =
                std::env::temp_dir().join(format!("rdiff-ui-settings-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let id = NEXT_TEST.fetch_add(1, Ordering::SeqCst);
            settings.path_override = Some(dir.join(format!("settings-{id}.json")));
        }
        let saved_ok = Rc::new(Cell::new(!session.merge_active()));
        let saved_for_view = saved_ok.clone();
        let mut entity: Option<Entity<RdiffApp>> = None;
        let handle = cx.open_window(size(px(1280.), px(820.)), |window, cx| {
            let view = cx.new(|cx| RdiffApp::new(session, settings, saved_for_view, window, cx));
            entity = Some(view.clone());
            Root::new(view, window, cx)
        });
        (handle, entity.expect("window built"), saved_ok)
    }

    fn file_session(paths: &[(&str, &str)]) -> Session {
        let inputs = paths
            .iter()
            .map(|(name, text)| {
                let mut source = rdiff_core::SourceText::from_text(text);
                source.path = Some(PathBuf::from(name));
                InputSlot {
                    source,
                    origin: crate::session::InputOrigin::File(PathBuf::from(name)),
                    encoding_manual: false,
                }
            })
            .collect();
        let mut session = Session {
            inputs,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        session
    }

    #[gpui_kit::test]
    fn empty_state_opens_and_closes_open_modal(cx: &mut TestAppContext) {
        let (handle, app, _saved) = open_app(cx, Session::empty(), Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("empty-open-btn").is_some());
            assert!(window.try_find("empty-paste-btn").is_some());
            window.click("empty-open-btn", cx);
            assert!(window.try_find("open-slot-0-pick").is_some());
            assert!(window.try_find("open-merge-btn").is_some());
            window.press("escape", cx);
            assert!(app.read_with(cx, |app, _| app.open_modal.is_none()));
            assert!(window.try_find("open-slot-0-pick").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn paste_clipboard_fills_placeholder_pane(cx: &mut TestAppContext) {
        cx.write_to_clipboard(ClipboardItem::new_string("one\nTWO\n".to_owned()));
        let mut session = Session {
            inputs: vec![InputSlot::from_memory("one\ntwo\n", "A")],
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("placeholder-paste-1").is_some());
            window.click("placeholder-paste-1", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.inputs.len(), 2);
                assert_eq!(app.model.changed, vec![false, true]);
                assert!(app.session.inputs[1].is_memory());
            });
            assert!(window.try_find("pane-replace-1").is_some());
            assert!(window.try_find("placeholder-paste-1").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn clear_input_returns_to_placeholder_and_empty_state(cx: &mut TestAppContext) {
        let session = file_session(&[("a.txt", "one\ntwo\n"), ("b.txt", "one\nTWO\n")]);
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("pane-clear-1", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.inputs.len(), 1);
                assert!(app.model.rows.is_empty());
            });
            assert!(window.try_find("placeholder-paste-1").is_some());
            window.click("pane-clear-0", cx);
            app.read_with(cx, |app, _| {
                assert!(app.session.inputs.is_empty());
                assert!(!app.session.merge);
            });
            assert!(window.try_find("empty-open-btn").is_some());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn toggle_merge_mode_button_switches_views(cx: &mut TestAppContext) {
        let session = file_session(&[("a.txt", "same\nbase\n"), ("b.txt", "same\nnew\n")]);
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("choose-B-btn").is_none());
            window.click("merge-toggle-btn", cx);
            app.read_with(cx, |app, _| assert!(app.session.merge_active()));
            assert!(window.try_find("choose-B-btn").is_some());
            assert!(window.try_find("save-btn").is_some());
            window.click("merge-toggle-btn", cx);
            app.read_with(cx, |app, _| assert!(!app.session.merge));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn choose_button_and_keyboard_resolve_conflict(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("merged.txt");
        let session = file_session(&[
            ("base.txt", "base\n"),
            ("local.txt", "local\n"),
            ("remote.txt", "remote\n"),
        ]);
        let mut session = session;
        session.merge = true;
        session.output = Some(out.clone());
        session.compute(&[]).unwrap();
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("save-btn").is_some());
            // Resolve with keyboard (Alt+3 -> ChooseC).
            window.press("alt-3", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.output_model.as_ref().unwrap().unsolved, 0);
            });
            window.press("ctrl-s", cx);
            assert!(saved_ok.get());
            assert_eq!(std::fs::read_to_string(&out).unwrap(), "remote\n");
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn f5_reload_rereads_file_slots(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-reload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a_path = dir.join("a.txt");
        let b_path = dir.join("b.txt");
        std::fs::write(&a_path, "one\ntwo\n").unwrap();
        std::fs::write(&b_path, "one\ntwo\n").unwrap();
        let session = Session {
            inputs: vec![
                InputSlot::from_file(&a_path).unwrap(),
                InputSlot::from_file(&b_path).unwrap(),
            ],
            ..Session::empty()
        };
        let mut session = session;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        std::fs::write(&a_path, "one\nTWO\n").unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("f5", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.model.changed, vec![false, true]);
                assert_eq!(app.session.inputs[0].source.lines[1], "TWO");
            });
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn open_modal_recent_files_build_comparison(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a_path = dir.join("a.txt");
        let b_path = dir.join("b.txt");
        std::fs::write(&a_path, "one\ntwo\n").unwrap();
        std::fs::write(&b_path, "one\nTWO\n").unwrap();
        let settings = Settings {
            recent_inputs: vec![
                b_path.to_string_lossy().into_owned(),
                a_path.to_string_lossy().into_owned(),
            ],
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, Session::empty(), settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(format!("recent-empty-{}", b_path.display()), cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.open_modal.as_ref().unwrap().slots[0].as_deref(),
                    Some(b_path.as_path())
                );
            });
            window.click(format!("open-recent-{}", a_path.display()), cx);
            window.click("open-compare-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.open_modal.is_none());
                assert_eq!(app.session.inputs.len(), 2);
                assert_eq!(app.model.changed, vec![false, true]);
                assert!(!app.session.merge);
            });
            assert!(window.try_find("pane-replace-0").is_some());
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn dropped_paths_replace_session_as_diff(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a_path = dir.join("a.txt");
        let b_path = dir.join("b.txt");
        let c_path = dir.join("c.txt");
        std::fs::write(&a_path, "one\n").unwrap();
        std::fs::write(&b_path, "one\ntwo\n").unwrap();
        std::fs::write(&c_path, "one\n").unwrap();
        let (handle, app, _saved) = open_app(cx, Session::empty(), Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let paths = vec![a_path.clone(), b_path.clone()];
            app.update(cx, |app, cx| {
                app.open_dropped_paths(&paths, window, cx);
            });
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.inputs.len(), 2);
                assert!(!app.session.merge);
                assert_eq!(app.model.changed, vec![false, true]);
            });
            let paths = vec![a_path.clone(), b_path.clone(), c_path.clone()];
            app.update(cx, |app, cx| {
                app.open_dropped_paths(&paths, window, cx);
            });
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.inputs.len(), 3);
                assert!(app.session.three_way());
            });
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn options_modal_ignore_case_recomputes_and_saves(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-opt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a_path = dir.join("a.txt");
        let b_path = dir.join("b.txt");
        std::fs::write(&a_path, "Value\n").unwrap();
        std::fs::write(&b_path, "value\n").unwrap();
        let mut settings = Settings::default();
        let config_path = dir.join("settings.json");
        settings.path_override = Some(config_path.clone());
        let mut session = Session {
            inputs: vec![
                InputSlot::from_file(&a_path).unwrap(),
                InputSlot::from_file(&b_path).unwrap(),
            ],
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.session.rows[0].eq_ab);
                assert_eq!(app.model.changed, vec![true]);
            });
            window.click("options-btn", cx);
            assert!(window.try_find("opt-ignore-case-btn").is_some());
            window.click("opt-ignore-case-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.ignore_case);
                assert!(app.session.options.ignore_case);
                assert!(app.session.rows[0].eq_ab);
                assert!(app.modal.is_none());
            });
            // Display toggle keeps the modal open and only changes display settings.
            window.click("options-btn", cx);
            window.click("opt-highlight-ws-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.highlight_whitespace_delta);
                assert!(app.modal.is_some());
            });
            assert!(window.try_find("opt-highlight-ws-btn").is_some());
        })
        .unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(saved["ignore_case"], serde_json::Value::Bool(true));
        assert_eq!(
            saved["show_whitespace_chars"],
            serde_json::Value::Bool(false)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn manual_changes_require_confirmation_before_global_choose(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "base\n"),
            ("local.txt", "local\n"),
            ("remote.txt", "remote\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("choose-C-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.output_model.as_ref().unwrap().unsolved, 0);
                assert!(app.session.doc.as_ref().unwrap().has_manual_changes());
            });
            window.click("global-menu-btn", cx);
            window.click("global-unsolved-A-btn", cx);
            // Manual choice present -> confirmation instead of immediate re-merge.
            assert!(window.try_find("confirm-continue-btn").is_some());
            window.click("confirm-cancel-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["remote"]
                );
                assert!(app.modal.is_none());
            });
            window.click("global-menu-btn", cx);
            window.click("global-unsolved-A-btn", cx);
            window.click("confirm-continue-btn", cx);
            app.read_with(cx, |app, _| {
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.output_lines().unwrap(), vec!["base"]);
                assert!(app.modal.is_none());
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn delayed_auto_advance_jumps_after_delay_and_cancels_on_input(cx: &mut TestAppContext) {
        use gpui_kit::AnyWindowHandle;
        use std::time::Duration;

        let conflict_files = [
            ("base.txt", "base1\nsame\nbase2\n"),
            ("local.txt", "local1\nsame\nlocal2\n"),
            ("remote.txt", "remote1\nsame\nremote2\n"),
        ];
        let auto_settings = || Settings {
            auto_advance: true,
            auto_advance_delay_ms: 300,
            ..Settings::default()
        };

        // Delay elapses -> jump to the next unsolved conflict.
        let mut session = file_session(&conflict_files);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, auto_settings());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.press("alt-3", cx);
        })
        .unwrap();
        app.read_with(cx, |app, _| {
            assert_eq!(app.output_model.as_ref().unwrap().unsolved, 1);
            assert_eq!(app.current_group, Some(0), "jump waits for the delay");
        });
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        app.read_with(cx, |app, _| {
            let next = app.current_group.expect("moved to next conflict");
            assert_ne!(next, 0);
            assert!(app.output_model.as_ref().unwrap().groups[next].is_unresolved_conflict());
        });

        // User navigation before the delay elapses cancels the pending jump.
        let mut session = file_session(&conflict_files);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, auto_settings());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.press("alt-3", cx);
            window.press("f8", cx);
        })
        .unwrap();
        let selected = app.read_with(cx, |app, _| app.current_group);
        cx.executor().advance_clock(Duration::from_millis(300));
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        app.read_with(cx, |app, _| {
            assert_eq!(
                app.current_group, selected,
                "user navigation cancels pending jump"
            );
        });
    }

    #[gpui_kit::test]
    fn input_encoding_picker_redecodes_manually_and_restores_auto(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-enc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a_path = dir.join("a.txt");
        let b_path = dir.join("b.txt");
        std::fs::write(&a_path, "café\n").unwrap();
        std::fs::write(&b_path, "café\n").unwrap();
        let mut session = Session {
            inputs: vec![
                InputSlot::from_file(&a_path).unwrap(),
                InputSlot::from_file(&b_path).unwrap(),
            ],
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("pane-encoding-btn-0", cx);
            window.click("pane-encoding-0-windows-1252", cx);
            app.read_with(cx, |app, _| {
                let slot = &app.session.inputs[0];
                assert!(slot.encoding_manual);
                assert_eq!(slot.source.encoding.label(), "windows-1252");
                assert_ne!(slot.source.lines[0], "café");
                assert_eq!(slot.source.lines[0], "cafÃ©");
                assert!(app.picker.is_none());
                assert_eq!(app.lines[0][0], "cafÃ©");
            });
            window.click("pane-encoding-btn-0", cx);
            window.click("pane-encoding-auto-0", cx);
            app.read_with(cx, |app, _| {
                let slot = &app.session.inputs[0];
                assert!(!slot.encoding_manual);
                assert_eq!(slot.source.encoding.label(), "UTF-8");
                assert_eq!(slot.source.lines[0], "café");
            });
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn output_encoding_line_ending_pickers_and_save_flow(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-outopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out_path = dir.join("out.txt");
        let mut session = file_session(&[
            ("base.txt", "x\ny\n"),
            ("local.txt", "x\r\nY\r\n"),
            ("remote.txt", "x\ny\n"),
        ]);
        session.merge = true;
        session.output = Some(out_path.clone());
        session.compute(&[]).unwrap();
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 0);
        assert!(session.output_settings.line_ending_conflict);
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("output-encoding-btn", cx);
            window.click("output-encoding-utf-16-le", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.output_settings.encoding, TextEncoding::Utf16Le);
                assert!(!app.session.output_settings.bom);
                assert!(app.picker.is_none());
            });
            window.click("output-line-ending-btn", cx);
            window.click("output-le-crlf", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.output_settings.line_ending, LineEnding::CrLf);
                assert!(!app.session.line_ending_prompt_needed());
            });
            // Explicit line ending: save writes without prompting.
            window.press("ctrl-s", cx);
            assert!(saved_ok.get());
            assert!(window.try_find("le-save-confirm-btn").is_none());
        })
        .unwrap();
        let expected: Vec<u8> = "x\r\nY\r\n"
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        assert_eq!(std::fs::read(&out_path).unwrap(), expected);

        // Back to automatic choices: saving prompts because inputs disagree.
        cx.update_window(handle.into(), |_, window, cx| {
            window.click("output-line-ending-btn", cx);
            window.click("output-le-auto", cx);
            window.click("output-encoding-btn", cx);
            window.click("output-encoding-auto", cx);
            app.read_with(cx, |app, _| {
                assert!(app.session.line_ending_prompt_needed());
                assert_eq!(app.session.output_settings.encoding, TextEncoding::Utf8);
                assert_eq!(app.session.output_settings.line_ending, LineEnding::Lf);
            });
            window.press("ctrl-s", cx);
            assert!(window.try_find("le-save-confirm-btn").is_some());
            // File untouched while the prompt is pending.
            assert_eq!(
                std::fs::read(&out_path).unwrap(),
                "x\r\nY\r\n"
                    .encode_utf16()
                    .flat_map(|unit| unit.to_le_bytes())
                    .collect::<Vec<_>>()
            );
            window.click("le-save-cancel-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
            assert!(!saved_ok.get());
            window.press("ctrl-s", cx);
            window.click("le-save-confirm-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
            assert!(saved_ok.get());
        })
        .unwrap();
        assert_eq!(std::fs::read(&out_path).unwrap(), b"x\nY\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn input_encoding_change_after_manual_choice_requires_confirmation(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "base\n"),
            ("local.txt", "local\n"),
            ("remote.txt", "remote\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("choose-C-btn", cx);
            window.click("pane-encoding-btn-0", cx);
            window.click("pane-encoding-0-windows-1252", cx);
            assert!(window.try_find("confirm-continue-btn").is_some());
            window.click("confirm-cancel-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(!app.session.inputs[0].encoding_manual);
                assert!(app.session.doc.as_ref().unwrap().has_manual_changes());
            });
            window.click("pane-encoding-btn-0", cx);
            window.click("pane-encoding-0-windows-1252", cx);
            window.click("confirm-continue-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.session.inputs[0].encoding_manual);
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.unsolved_conflicts(), 1);
                assert!(!doc.has_manual_changes());
            });
        })
        .unwrap();
    }
}
