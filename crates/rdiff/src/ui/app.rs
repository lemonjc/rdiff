//! Root application view: command bar, aligned input panes, overview bar,
//! merge output pane and merge/conflict actions.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    popover::Popover,
    status_bar::StatusBar,
    switch::Switch,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, App, AppContext as _, Bounds, ClipboardItem, Context, CursorStyle, Div,
    Entity, ExternalPaths, FocusHandle, Hsla, InteractiveElement as _, IntoElement, KeyBinding,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Pixels, Render, ScrollEvent, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, canvas, div, px,
};
use rdiff_core::{AlignAnchor, GlobalScope, GroupKind, Side, TextEncoding, validate_anchors};

use crate::editor::{EditorError, EditorPos, OutputEditor, clamp_col};
use crate::git_integration::{GitConfigBackend, GitIntegrationStatus, GitScope, GitTarget};
use crate::row_metrics::{InputWrapStore, OutputWrapStore};
use crate::search::{OutputRowMatches, SearchHit, SearchTarget, SideRowMatches};
use crate::session::{InputOrigin, InputSlot, LineEndingChoice, OutputEncodingChoice, Session};
use crate::settings::{FineDiffMode, Settings, SplitOrientation, ThemePref};
use crate::syntax::{self, SyntaxSpan};
use crate::ui::language_icon::{self, LanguageGlyph};
use crate::ui::paint::{self, Palette, ROW_HEIGHT};
use crate::ui::style;
use crate::view_filter::{DiffDisplayMode, MAX_CONTEXT_LINES, RowViewState};
use crate::view_model::{
    InputModel, InputPos, InputTextSelection, OutputModel, OutputRowView, OverviewMode, RowBranch,
    row_line,
};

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
            CopyInput,
            AutoSolve,
            DeltasToConflicts,
            ToggleWhitespace,
            ToggleTheme,
            Cancel,
            OutputSelectAll,
            OutputCopy,
            OutputCut,
            OutputPaste,
            OutputUndo,
            OutputRedo,
            OutputLineBelow,
            OutputDeleteLine,
            OutputTab,
            CurrentDelta,
            FirstDelta,
            LastDelta,
            OpenFind,
            FindNext,
            FindPrev,
            PrintHtml,
            OpenSettings
        ]
    );
}
use actions::*;

/// Look up `key` in the requested locale (source Chinese text is the key).
fn translate(locale: &str, key: &str) -> String {
    rust_i18n::t!(key, locale = locale).to_string()
}

fn translate_args(locale: &str, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = translate(locale, key);
    for (name, value) in args {
        text = text.replace(&format!("%{{{name}}}"), value);
    }
    text
}

fn display_keystroke(raw: &str) -> String {
    raw.split('-')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_owned(),
            "alt" => "Alt".to_owned(),
            "shift" => "Shift".to_owned(),
            "escape" => "Esc".to_owned(),
            "space" => "Space".to_owned(),
            "enter" | "return" => "Enter".to_owned(),
            "tab" => "Tab".to_owned(),
            "up" => "↑".to_owned(),
            "down" => "↓".to_owned(),
            "left" => "←".to_owned(),
            "right" => "→".to_owned(),
            "backspace" => "Backspace".to_owned(),
            "delete" => "Delete".to_owned(),
            "home" => "Home".to_owned(),
            "end" => "End".to_owned(),
            "pageup" => "PgUp".to_owned(),
            "pagedown" => "PgDn".to_owned(),
            other => {
                let mut chars = other.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => String::new(),
                }
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn visual_column(prefix: &str, tab_size: usize) -> usize {
    let tab_size = tab_size.max(1);
    let mut col = 0usize;
    for ch in prefix.chars() {
        if ch == '\t' {
            col += tab_size - col % tab_size;
        } else {
            col += 1;
        }
    }
    col
}

fn shortcut_action(id: &str) -> Option<Box<dyn gpui_kit::Action>> {
    Some(match id {
        "save" => Box::new(Save),
        "save_as" => Box::new(SaveAs),
        "open" => Box::new(Open),
        "reload" => Box::new(Reload),
        "paste_input" => Box::new(PasteInput),
        "next_delta" => Box::new(NextDelta),
        "prev_delta" => Box::new(PrevDelta),
        "next_conflict" => Box::new(NextConflict),
        "prev_conflict" => Box::new(PrevConflict),
        "next_unsolved" => Box::new(NextUnsolved),
        "prev_unsolved" => Box::new(PrevUnsolved),
        "choose_a" => Box::new(ChooseA),
        "choose_b" => Box::new(ChooseB),
        "choose_c" => Box::new(ChooseC),
        "edit_line" => Box::new(EditLine),
        "copy_line" => Box::new(CopyLine),
        "auto_solve" => Box::new(AutoSolve),
        "cancel" => Box::new(Cancel),
        "current_delta" => Box::new(CurrentDelta),
        "first_delta" => Box::new(FirstDelta),
        "last_delta" => Box::new(LastDelta),
        "open_find" => Box::new(OpenFind),
        "find_next" => Box::new(FindNext),
        "find_prev" => Box::new(FindPrev),
        "print_html" => Box::new(PrintHtml),
        "open_settings" => Box::new(OpenSettings),
        _ => return None,
    })
}

fn shortcut_bindings(settings: &Settings, cx: &App) -> Vec<KeyBinding> {
    let context = std::rc::Rc::new(
        gpui_kit::KeyBindingContextPredicate::parse("Rdiff").expect("valid Rdiff shortcut context"),
    );
    let mut bindings = Vec::new();
    for (def, keystroke) in crate::shortcuts::shortcut_specs(&settings.shortcuts) {
        let Some(action) = shortcut_action(def.id) else {
            continue;
        };
        let binding = KeyBinding::load(&keystroke, action, Some(context.clone()), false, None, cx)
            .or_else(|_| {
                let fallback = shortcut_action(def.id).expect("known shortcut action");
                KeyBinding::load(
                    def.default,
                    fallback,
                    Some(context.clone()),
                    false,
                    None,
                    cx,
                )
            });
        if let Ok(binding) = binding {
            bindings.push(binding);
        }
    }
    bindings
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SplitKind {
    Vertical,
    Panes { left: usize, right: usize },
}

#[derive(Clone, Debug)]
struct SplitDrag {
    kind: SplitKind,
    start: f32,
    input_total: f32,
    output_total: f32,
    pane_sizes: [Option<f32>; 3],
}

#[derive(Clone, Copy, Debug)]
struct InputDrag {
    side: usize,
    anchor: InputPos,
    moved: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InlineSurface {
    Input(usize),
    Output,
}

#[derive(Clone, Copy, Debug)]
struct InlinePointerAnchor {
    surface: InlineSurface,
    position: gpui_kit::Point<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollKind {
    InputV(usize),
    InputH(usize),
    OutputV,
    OutputH,
}

#[derive(Clone, Copy, Debug)]
struct ScrollDrag {
    kind: ScrollKind,
    grab: f32,
    geom: paint::ScrollbarGeom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Picker {
    InputEncoding(usize),
    OutputEncoding,
    OutputLineEnding,
    LanguageInput(usize),
    LanguageOutput,
    DeltaMenu,
    MoreMenu,
    ViewMenu,
}

#[derive(Clone, Copy)]
enum LanguageTarget {
    Input(usize),
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsTab {
    Appearance,
    Editor,
    Colors,
    DiffMerge,
    Git,
    Shortcuts,
    Recent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GitOperation {
    InstallDiff,
    UninstallDiff,
    InstallMerge,
    UninstallMerge,
}

const COLOR_KEYS: [&str; 21] = [
    "side_a",
    "side_b",
    "side_c",
    "diff_bg",
    "conflict_bg",
    "current_bg",
    "ws_delta_bg",
    "kind_added",
    "kind_removed",
    "kind_modified",
    "kind_moved",
    "kind_whitespace",
    "fine_added",
    "fine_removed",
    "fine_modified",
    "fine_moved",
    "fine_whitespace",
    "fine_conflict",
    "overview_mark",
    "overview_conflict",
    "overview_link",
];

const COLOR_LABELS: [&str; 21] = [
    "A 颜色",
    "B 颜色",
    "C 颜色",
    "差异背景",
    "冲突背景",
    "当前组高亮",
    "空白差异高亮",
    "新增强调色",
    "减少强调色",
    "更改强调色",
    "移动强调色",
    "空白强调色",
    "新增行内色",
    "减少行内色",
    "更改行内色",
    "移动行内色",
    "空白行内色",
    "冲突行内色",
    "概览标记色",
    "概览冲突色",
    "概览连线色",
];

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
    SplitDiff {
        first_row: usize,
        last_row: usize,
    },
    JoinDiff {
        first_row: usize,
        last_row: usize,
    },
}

#[derive(Clone, Debug)]
enum Modal {
    Options,
    GlobalMenu,
    CloseConfirm,
    ConfirmModified {
        action: PendingAction,
        return_to: Option<Box<Modal>>,
    },
    ConfirmLineEnding {
        path: PathBuf,
        close_after: bool,
    },
    Stats,
    Settings,
}

#[derive(Clone, Debug, Default)]
struct OpenState {
    slots: [Option<PathBuf>; 3],
    output: Option<PathBuf>,
}

/// Inputs up to this size are highlighted synchronously; larger documents
/// highlight on the background executor to keep scrolling/typing responsive.
const SYNTAX_SYNC_MAX_BYTES: usize = 256 * 1024;
const SYNTAX_OUTPUT_DEBOUNCE_MS: u64 = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
struct SyntaxKey {
    language: Option<String>,
    hash: u64,
}

#[derive(Default)]
struct SyntaxCacheState {
    key: Option<SyntaxKey>,
    spans: Option<Arc<Vec<Vec<SyntaxSpan>>>>,
    generation: u64,
    pending: bool,
}

impl SyntaxCacheState {
    /// Accept a finished background result only if its request generation is
    /// still the newest one for this cache.
    fn accept(&mut self, generation: u64, spans: Option<Arc<Vec<Vec<SyntaxSpan>>>>) -> bool {
        if self.generation != generation {
            return false;
        }
        self.spans = spans;
        self.pending = false;
        true
    }
}

fn hash_syntax_lines(lines: &[String]) -> u64 {
    let mut hasher = DefaultHasher::new();
    lines.len().hash(&mut hasher);
    for line in lines {
        let bytes = line.as_bytes();
        bytes.len().hash(&mut hasher);
        bytes.hash(&mut hasher);
    }
    hasher.finish()
}

fn syntax_lines_bytes(lines: &[String]) -> usize {
    lines.iter().map(|line| line.len() + 1).sum()
}

fn syntax_key(language: Option<String>, lines: &[String]) -> SyntaxKey {
    SyntaxKey {
        language,
        hash: hash_syntax_lines(lines),
    }
}

fn hash_output_rows(rows: &[OutputRowView]) -> u64 {
    let mut hasher = DefaultHasher::new();
    rows.len().hash(&mut hasher);
    for row in rows {
        let bytes = row.text.as_bytes();
        bytes.len().hash(&mut hasher);
        bytes.hash(&mut hasher);
    }
    hasher.finish()
}

fn encoding_label_id(prefix: &str, label: &str) -> String {
    format!("{prefix}{}", label.to_ascii_lowercase().replace(' ', "-"))
}

fn language_slug(name: &str) -> String {
    fn push_word(slug: &mut String, word: &str, last_dash: &mut bool) {
        if !*last_dash && !slug.is_empty() {
            slug.push('-');
        }
        slug.push_str(word);
        *last_dash = false;
    }

    let mut slug = String::new();
    let mut last_dash = false;
    for ch in name.to_ascii_lowercase().chars() {
        match ch {
            'a'..='z' | '0'..='9' => {
                slug.push(ch);
                last_dash = false;
            }
            '#' => push_word(&mut slug, "sharp", &mut last_dash),
            '+' => push_word(&mut slug, "plus", &mut last_dash),
            _ if !last_dash && !slug.is_empty() => {
                slug.push('-');
                last_dash = true;
            }
            _ => {}
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

#[derive(Clone, Copy)]
struct LanguageOptionColors {
    selected: bool,
    dark: bool,
    fg: Hsla,
    selected_fg: Hsla,
    muted: Hsla,
}

fn language_option_button(
    id: impl Into<gpui_kit::ElementId>,
    label: String,
    glyph: LanguageGlyph,
    colors: LanguageOptionColors,
) -> Button {
    let LanguageOptionColors {
        selected,
        dark,
        fg,
        selected_fg,
        muted,
    } = colors;
    let text_color = if selected { selected_fg } else { fg };
    let button = Button::new(id)
        .small()
        .h(px(28.))
        .w_full()
        .justify_start()
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap_2()
                .child(language_icon::render(
                    glyph,
                    selected,
                    dark,
                    selected_fg,
                    muted,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(text_color)
                        .child(label),
                )
                .when(selected, |this| {
                    this.child(style::icon(style::icons::CHECK, text_color, 13.))
                }),
        );
    style::choice_button(button, selected)
}

pub struct RdiffApp {
    focus: FocusHandle,
    session: Session,
    settings: Settings,
    lines: Rc<[Vec<String>; 3]>,
    model: Rc<InputModel>,
    view_state: Rc<RowViewState>,
    view_mode: DiffDisplayMode,
    context_lines: u8,
    ignore_minor: bool,
    /// Hidden gaps explicitly expanded by the user (model-row ranges).
    expanded_gaps: Vec<std::ops::Range<usize>>,
    output_model: Option<Rc<OutputModel>>,
    input_visible: Rc<Cell<usize>>,
    output_visible: Rc<Cell<usize>>,
    input_bounds: Rc<RefCell<[Option<Bounds<Pixels>>; 3]>>,
    output_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    overview_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    first_row: usize,
    input_scroll_y: f32,
    h_offset: f32,
    output_first_row: usize,
    output_scroll_y: f32,
    output_h_offset: f32,
    input_metrics: Rc<RefCell<InputWrapStore>>,
    output_metrics: Rc<RefCell<OutputWrapStore>>,
    word_wrap: bool,
    show_line_numbers: bool,
    syntax_highlight: bool,
    input_syntax: [SyntaxCacheState; 3],
    output_syntax: SyntaxCacheState,
    split_drag: Option<SplitDrag>,
    scroll_drag: Option<ScrollDrag>,
    overview_mode: OverviewMode,
    find_open: bool,
    find_input: Entity<InputState>,
    find_case: bool,
    find_pattern: String,
    find_hits: Vec<SearchHit>,
    find_index: Option<usize>,
    _find_subscription: Option<Vec<Subscription>>,
    settings_tab: SettingsTab,
    settings_font_input: Entity<InputState>,
    settings_font_size_input: Entity<InputState>,
    settings_tab_size_input: Entity<InputState>,
    settings_regex_input: Entity<InputState>,
    settings_color_inputs: [Entity<InputState>; 21],
    capturing_shortcut: Option<String>,
    _keystroke_interceptor: Option<Subscription>,
    _settings_subscriptions: Vec<Subscription>,
    find_side_matches: [Rc<SideRowMatches>; 3],
    find_output_matches: Rc<OutputRowMatches>,
    last_auto_copy_input: Option<(usize, usize)>,
    last_auto_copy_output: Option<(EditorPos, EditorPos)>,
    current_row: usize,
    current_group: Option<usize>,
    current_output_row: Option<usize>,
    active_pane: usize,
    selection: Option<(usize, usize)>,
    selection_anchor: Option<usize>,
    text_selection: Option<InputTextSelection>,
    input_drag: Option<InputDrag>,
    inline_anchor: Option<InlinePointerAnchor>,
    manual_anchors: Vec<AlignAnchor>,
    show_whitespace_chars: bool,
    highlight_whitespace_delta: bool,
    auto_advance: bool,
    advance_generation: u64,
    regex_input: Entity<InputState>,
    encoding_input: Entity<InputState>,
    language_filter_input: Entity<InputState>,
    _language_filter_sub: Option<Subscription>,
    picker: Option<Picker>,
    output_focus: FocusHandle,
    editor: OutputEditor,
    modal: Option<Modal>,
    open_modal: Option<OpenState>,
    git_scope: GitScope,
    git_repo_root: Option<PathBuf>,
    git_backend: GitConfigBackend,
    git_status: Option<GitIntegrationStatus>,
    git_pending: bool,
    git_generation: u64,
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
        let output_focus = cx.focus_handle();
        focus.focus(window, cx);
        crate::ui::apply_theme(settings.theme, window, cx);
        window.set_window_title("rdiff");
        let mut bindings = shortcut_bindings(&settings, &*cx);
        bindings.extend([
            KeyBinding::new("ctrl-c", CopyInput, Some("Rdiff")),
            KeyBinding::new("ctrl-a", OutputSelectAll, Some("OutputEditor")),
            KeyBinding::new("ctrl-c", OutputCopy, Some("OutputEditor")),
            KeyBinding::new("ctrl-x", OutputCut, Some("OutputEditor")),
            KeyBinding::new("ctrl-v", OutputPaste, Some("OutputEditor")),
            KeyBinding::new("ctrl-z", OutputUndo, Some("OutputEditor")),
            KeyBinding::new("ctrl-shift-z", OutputRedo, Some("OutputEditor")),
            KeyBinding::new("ctrl-y", OutputRedo, Some("OutputEditor")),
            KeyBinding::new("ctrl-enter", OutputLineBelow, Some("OutputEditor")),
            KeyBinding::new("ctrl-d", OutputDeleteLine, Some("OutputEditor")),
            KeyBinding::new("tab", OutputTab, Some("OutputEditor")),
        ]);
        cx.bind_keys(bindings);

        let show_whitespace_chars = settings.show_whitespace_chars;
        let highlight_whitespace_delta = settings.highlight_whitespace_delta;
        let auto_advance = settings.auto_advance;
        let word_wrap = settings.word_wrap;
        let show_line_numbers = settings.show_line_numbers;
        let syntax_highlight = settings.syntax_highlight;
        let lines = lines_from_session(&session);
        let line_refs = [
            lines[0].as_slice(),
            lines[1].as_slice(),
            lines[2].as_slice(),
        ];
        let model = Rc::new(InputModel::build_with_lines(
            &session.rows,
            session.three_way(),
            session.merge_active(),
            session.doc.as_ref(),
            Some(&line_refs),
        ));
        let view_mode = if settings.show_only_differences {
            DiffDisplayMode::ChangesOnly
        } else {
            DiffDisplayMode::All
        };
        let context_lines = settings.context_lines.min(MAX_CONTEXT_LINES as u8);
        let ignore_minor = settings.ignore_minor_differences;
        let view_state = Rc::new(RowViewState::build(
            &model,
            view_mode,
            usize::from(context_lines),
            ignore_minor,
        ));
        let conflict_label = translate(&settings.language, "«合并冲突»");
        let output_model = if session.merge_active() {
            session
                .doc
                .as_ref()
                .map(|doc| Rc::new(OutputModel::build_with_placeholder(doc, &conflict_label)))
        } else {
            None
        };
        let input_metrics = Rc::new(RefCell::new(InputWrapStore::new(session.rows.len())));
        let output_metrics = Rc::new(RefCell::new(OutputWrapStore::new(
            output_model
                .as_ref()
                .map(|model| model.rows.len())
                .unwrap_or(0),
        )));
        input_metrics.borrow_mut().wrap = word_wrap;
        input_metrics.borrow_mut().show_line_numbers = show_line_numbers;
        output_metrics.borrow_mut().wrap = word_wrap;

        let language = settings.language.clone();
        let regex_value = settings.regex_auto_merge.clone();
        let regex_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(translate(&language, "正则自动合并（整行匹配）"))
                .default_value(regex_value.clone())
        });
        let encoding_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(translate(&language, "编码标签，如 gbk / shift_jis"))
        });
        let language_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(translate(&language, "搜索语言…")));
        let language_filter_sub = cx.observe(&language_filter_input, |_, _, cx| cx.notify());
        let find_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(translate(&language, "查找文本（Ctrl+F）"))
        });
        let settings_font_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(translate(&language, "字体族（留空沿用主题字体）"))
                .default_value(settings.font_family.clone())
        });
        let settings_font_size_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(translate(&language, "字号 8–18"))
                .default_value(settings.font_size().to_string())
        });
        let settings_tab_size_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(translate(&language, "Tab 宽度 1–16"))
                .default_value(settings.tab_size.to_string())
        });
        let settings_regex_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(translate(&language, "正则自动合并（整行匹配）"))
                .default_value(regex_value)
        });
        let color_values =
            COLOR_KEYS.map(|key| settings.custom_colors.get(key).cloned().unwrap_or_default());
        let settings_color_inputs: [Entity<InputState>; 21] = std::array::from_fn(|idx| {
            let value = color_values[idx].clone();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("#RRGGBB")
                    .default_value(value)
            })
        });

        let font_family_sub = cx.observe(&settings_font_input, |this, input, cx| {
            let value = input.read(cx).value().trim().to_owned();
            if this.settings.font_family != value {
                this.settings.font_family = value;
                this.settings.save();
                cx.notify();
            }
        });
        let font_size_sub = cx.observe(&settings_font_size_input, |this, input, cx| {
            let value = input.read(cx).value().trim().parse::<f32>();
            if let Ok(value) = value
                && value.is_finite()
                && (8.0..=18.0).contains(&value)
                && (this.settings.font_size - value).abs() > f32::EPSILON
            {
                this.settings.font_size = value;
                this.settings.save();
                cx.notify();
            }
        });
        let tab_size_sub = cx.observe(&settings_tab_size_input, |this, input, cx| {
            let value = input.read(cx).value().trim().parse::<u8>();
            if let Ok(value) = value
                && (1..=16).contains(&value)
                && this.settings.tab_size != value
            {
                this.settings.tab_size = value;
                this.settings.save();
                cx.notify();
            }
        });
        let regex_sub = cx.observe(&settings_regex_input, |this, input, cx| {
            let value = input.read(cx).value().to_string();
            if value == this.settings.regex_auto_merge {
                return;
            }
            if !value.is_empty() && rdiff_core::validate_regex(&value).is_err() {
                return;
            }
            this.settings.regex_auto_merge = value;
            this.settings.save();
            cx.notify();
        });
        let color_subs: Vec<Subscription> = (0..COLOR_KEYS.len())
            .map(|idx| {
                let entity = settings_color_inputs[idx].clone();
                cx.observe(&entity, move |this, input, cx| {
                    let raw = input.read(cx).value().trim().to_string();
                    if raw.is_empty() {
                        if this
                            .settings
                            .custom_colors
                            .remove(COLOR_KEYS[idx])
                            .is_some()
                        {
                            this.settings.save();
                            cx.notify();
                        }
                    } else if paint::parse_hex_color(&raw).is_some() {
                        let normalized = raw.to_ascii_uppercase();
                        if this.settings.custom_colors.get(COLOR_KEYS[idx]) != Some(&normalized) {
                            this.settings
                                .custom_colors
                                .insert(COLOR_KEYS[idx].to_owned(), normalized);
                            this.settings.save();
                            cx.notify();
                        }
                    }
                })
            })
            .collect();
        let mut settings_subscriptions =
            vec![font_family_sub, font_size_sub, tab_size_sub, regex_sub];
        settings_subscriptions.extend(color_subs);

        let capture_weak = cx.weak_entity();
        let keystroke_interceptor = cx.intercept_keystrokes(move |event, _window, cx| {
            let Some(entity) = capture_weak.upgrade() else {
                return;
            };
            if entity.read(cx).capturing_shortcut.is_none() {
                return;
            }
            cx.stop_propagation();
            entity.update(cx, |this, cx| {
                this.handle_captured_keystroke(&event.keystroke, cx)
            });
        });
        let mut app = Self {
            focus,
            session,
            settings,
            lines,
            model,
            view_state,
            view_mode,
            context_lines,
            ignore_minor,
            expanded_gaps: Vec::new(),
            output_model,
            input_visible: Rc::new(Cell::new(20)),
            output_visible: Rc::new(Cell::new(10)),
            input_bounds: Rc::new(RefCell::new([None, None, None])),
            output_bounds: Rc::new(RefCell::new(None)),
            overview_bounds: Rc::new(RefCell::new(None)),
            first_row: 0,
            input_scroll_y: 0.0,
            h_offset: 0.0,
            output_first_row: 0,
            output_scroll_y: 0.0,
            output_h_offset: 0.0,
            input_metrics,
            output_metrics,
            word_wrap,
            show_line_numbers,
            syntax_highlight,
            input_syntax: std::array::from_fn(|_| SyntaxCacheState::default()),
            output_syntax: SyntaxCacheState::default(),
            split_drag: None,
            scroll_drag: None,
            overview_mode: OverviewMode::Normal,
            find_open: false,
            find_input,
            find_case: false,
            find_pattern: String::new(),
            find_hits: Vec::new(),
            find_index: None,
            _find_subscription: None,
            settings_tab: SettingsTab::Appearance,
            settings_font_input,
            settings_font_size_input,
            settings_tab_size_input,
            settings_regex_input,
            settings_color_inputs,
            capturing_shortcut: None,
            _keystroke_interceptor: Some(keystroke_interceptor),
            _settings_subscriptions: settings_subscriptions,
            find_side_matches: std::array::from_fn(|_| Rc::new(Vec::new())),
            find_output_matches: Rc::new(Vec::new()),
            last_auto_copy_input: None,
            last_auto_copy_output: None,
            current_row: 0,
            current_group: None,
            current_output_row: None,
            active_pane: 0,
            selection: None,
            selection_anchor: None,
            text_selection: None,
            input_drag: None,
            inline_anchor: None,
            manual_anchors: Vec::new(),
            show_whitespace_chars,
            highlight_whitespace_delta,
            auto_advance,
            advance_generation: 0,
            regex_input,
            encoding_input,
            language_filter_input,
            _language_filter_sub: Some(language_filter_sub),
            picker: None,
            output_focus,
            editor: OutputEditor::new(),
            modal: None,
            open_modal: None,
            git_scope: GitScope::Global,
            git_repo_root: None,
            git_backend: GitConfigBackend::global(),
            git_status: None,
            git_pending: false,
            git_generation: 0,
            toast: None,
            saved_ok,
        };
        app.saved_ok.set(!app.session.merge_active());
        app.sync_models(cx);
        app.pick_initial_selection();
        app.editor.reset(app.session.doc.as_ref());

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

    fn cancel_pending_confirmation(&mut self) {
        self.modal = match self.modal.take() {
            Some(Modal::ConfirmModified { return_to, .. }) => return_to.map(|modal| *modal),
            other => other,
        };
    }

    /// Run an action directly, or ask for confirmation first when it would
    /// discard manual merge choices/edits.
    fn request(&mut self, action: PendingAction, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_pending_advance();
        if self.would_lose_changes() {
            let return_to = self
                .modal
                .clone()
                .filter(|modal| matches!(modal, Modal::Options | Modal::Settings))
                .map(Box::new);
            self.modal = Some(Modal::ConfirmModified { action, return_to });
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
                self.text_selection = None;
                self.input_drag = None;
                self.inline_anchor = None;
                let count = self.manual_anchors.len();
                self.recompute_alignment(cx);
                self.toast = Some(self.trf(
                    "已添加手动对齐（共 %{count} 个）并重新计算",
                    &[("count", &count.to_string())],
                ));
            }
            PendingAction::ManualClear => {
                self.manual_anchors.clear();
                self.recompute_alignment(cx);
                self.toast = Some(self.tr("已清除手动对齐并重新计算"));
            }
            PendingAction::GlobalChoose(side, scope) => {
                if let Some(doc) = self.session.doc.as_mut() {
                    doc.choose_global(side, scope);
                }
                self.mark_unsaved();
                self.modal = None;
                self.sync_models(cx);
                self.reset_editor_for_doc();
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
                        self.reset_editor_for_doc();
                        self.toast = Some(self.trf(
                            "正则自动合并：已解决 %{count} 个冲突组",
                            &[("count", &count.to_string())],
                        ));
                    }
                    Err(err) => {
                        self.toast =
                            Some(self.trf("正则无效：%{err}", &[("err", &err.to_string())]))
                    }
                }
            }
            PendingAction::ResetAuto => {
                if let Some(doc) = self.session.doc.as_mut() {
                    doc.reset_auto();
                }
                self.mark_unsaved();
                self.sync_models(cx);
                self.reset_editor_for_doc();
                self.toast = Some(self.tr("已自动解决所有简单冲突"));
            }
            PendingAction::DeltasToConflicts => {
                if let Some(doc) = self.session.doc.as_mut() {
                    doc.set_deltas_to_conflicts();
                }
                self.mark_unsaved();
                self.sync_models(cx);
                self.reset_editor_for_doc();
                self.toast = Some(self.tr("所有差异已设为冲突"));
            }
            PendingAction::ApplyDiffOptions { settings } => {
                self.settings = *settings;
                self.settings.save();
                self.session.options = self.settings.diff_options();
                self.recompute_alignment(cx);
                self.toast = Some(self.tr("差异选项已应用并重新计算"));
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
                    self.session.language_overrides[target] = None;
                } else if len < 3 {
                    self.session.inputs.push(*slot);
                } else {
                    self.session.inputs[2] = *slot;
                    self.session.language_overrides[2] = None;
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
                        self.trf(
                            "已按 %{label} 重新解码（部分字节无法映射）",
                            &[("label", label)],
                        )
                    } else if encoding.is_some() {
                        self.trf("已按 %{label} 手动重新解码", &[("label", label)])
                    } else {
                        self.trf("已恢复自动检测：%{label}", &[("label", label)])
                    });
                }
            }
            PendingAction::SplitDiff {
                first_row,
                last_row,
            } => {
                let splits = self
                    .session
                    .doc
                    .as_mut()
                    .map(|doc| doc.split_at_row_bounds(first_row, last_row))
                    .unwrap_or(0);
                if splits > 0 {
                    self.mark_unsaved();
                    self.sync_models(cx);
                    self.reset_editor_for_doc();
                    self.toast = Some(self.trf(
                        "已拆分差异组（新增 %{count} 个分组）",
                        &[("count", &splits.to_string())],
                    ));
                } else {
                    self.toast = Some(self.tr("选区边界不在分组内部，无需拆分"));
                }
            }
            PendingAction::JoinDiff {
                first_row,
                last_row,
            } => {
                let joined = self
                    .session
                    .doc
                    .as_mut()
                    .map(|doc| doc.join_groups(first_row, last_row))
                    .unwrap_or(false);
                if joined {
                    self.mark_unsaved();
                    self.sync_models(cx);
                    self.reset_editor_for_doc();
                    self.toast = Some(self.tr("已合并所选分组为未解决冲突"));
                } else {
                    self.toast = Some(self.tr("请选择跨多个合并组的行范围"));
                }
            }
        }
        cx.notify();
    }

    fn tr(&self, key: &str) -> String {
        translate(&self.settings.language, key)
    }

    fn trf(&self, key: &str, args: &[(&str, &str)]) -> String {
        translate_args(&self.settings.language, key, args)
    }

    fn ui_font_family(&self, cx: &Context<Self>) -> SharedString {
        self.settings
            .font_family()
            .map(SharedString::from)
            .unwrap_or_else(|| cx.theme().mono_font_family.clone())
    }

    fn mark_unsaved(&mut self) {
        if self.session.merge_active() {
            self.saved_ok.set(false);
        }
    }

    fn input_auto_language(&self, side: usize) -> Option<String> {
        self.session.input_language(side)
    }

    fn output_auto_language(&self) -> Option<String> {
        self.session.output_language()
    }

    fn input_syntax_lines(&self, side: usize) -> Option<Arc<Vec<Vec<SyntaxSpan>>>> {
        if !self.syntax_highlight {
            return None;
        }
        self.input_syntax
            .get(side)
            .and_then(|cache| cache.spans.clone())
    }

    fn output_syntax_lines(&self) -> Option<Arc<Vec<Vec<SyntaxSpan>>>> {
        if !self.syntax_highlight {
            return None;
        }
        self.output_syntax.spans.clone()
    }

    /// Rebuild cached syntax spans for all input panes and the merge output.
    /// Parsing happens once per (language, text) change; painting only reads
    /// the cached spans.
    fn refresh_syntax(&mut self, cx: &mut Context<Self>) {
        if !self.syntax_highlight {
            return;
        }
        for side in 0..3 {
            self.refresh_input_syntax(side, cx);
        }
        self.refresh_output_syntax(cx);
    }

    /// Refresh after a language picker choice without blocking the click
    /// handler. The picker closes and the new name/icon paint immediately;
    /// parsing runs on the background executor even for small files.
    fn refresh_syntax_async(&mut self, cx: &mut Context<Self>) {
        if !self.syntax_highlight {
            return;
        }
        for side in 0..3 {
            self.refresh_input_syntax_mode(side, cx, true);
        }
        self.refresh_output_syntax_mode(cx, true);
    }

    fn refresh_input_syntax(&mut self, side: usize, cx: &mut Context<Self>) {
        self.refresh_input_syntax_mode(side, cx, false);
    }

    fn refresh_input_syntax_mode(
        &mut self,
        side: usize,
        cx: &mut Context<Self>,
        background_only: bool,
    ) {
        let Some(slot) = self.session.inputs.get(side) else {
            self.input_syntax[side] = SyntaxCacheState::default();
            return;
        };
        let language = self.input_auto_language(side);
        let key = syntax_key(language.clone(), &slot.source.lines);
        let cache = &mut self.input_syntax[side];
        if cache.key.as_ref() == Some(&key)
            && (language.is_none() || cache.spans.is_some() || cache.pending)
        {
            return;
        }
        cache.generation = cache.generation.wrapping_add(1);
        let generation = cache.generation;
        cache.key = Some(key);
        cache.pending = false;
        let Some(language) = language else {
            cache.spans = None;
            return;
        };
        if !background_only && syntax_lines_bytes(&slot.source.lines) <= SYNTAX_SYNC_MAX_BYTES {
            cache.spans = syntax::highlight_lines(&language, &slot.source.lines).map(Arc::new);
            return;
        }
        let lines = slot.source.lines.clone();
        cache.pending = true;
        let task =
            cx.background_spawn(
                async move { syntax::highlight_lines(&language, &lines).map(Arc::new) },
            );
        cx.spawn(async move |weak, cx| {
            let spans = task.await;
            let _ = weak.update(cx, |this, cx| {
                if this.input_syntax[side].accept(generation, spans) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn refresh_output_syntax(&mut self, cx: &mut Context<Self>) {
        self.refresh_output_syntax_mode(cx, false);
    }

    fn refresh_output_syntax_mode(&mut self, cx: &mut Context<Self>, background_only: bool) {
        let Some(model) = self.output_model.clone() else {
            self.output_syntax = SyntaxCacheState::default();
            return;
        };
        let language = self.output_auto_language();
        let key = SyntaxKey {
            language: language.clone(),
            hash: hash_output_rows(&model.rows),
        };
        let cache = &mut self.output_syntax;
        if cache.key.as_ref() == Some(&key)
            && (language.is_none() || cache.spans.is_some() || cache.pending)
        {
            return;
        }
        cache.generation = cache.generation.wrapping_add(1);
        let generation = cache.generation;
        cache.key = Some(key);
        cache.pending = false;
        let Some(language) = language else {
            cache.spans = None;
            return;
        };
        let lines: Vec<String> = model.rows.iter().map(|row| row.text.clone()).collect();
        if !background_only && syntax_lines_bytes(&lines) <= SYNTAX_SYNC_MAX_BYTES {
            cache.spans = syntax::highlight_lines(&language, &lines).map(Arc::new);
            return;
        }
        cache.pending = true;
        if background_only {
            let task = cx.background_spawn(async move {
                syntax::highlight_lines(&language, &lines).map(Arc::new)
            });
            cx.spawn(async move |weak, cx| {
                let spans = task.await;
                let _ = weak.update(cx, |this, cx| {
                    if this.output_syntax.accept(generation, spans) {
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        let executor = cx.background_executor().clone();
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(SYNTAX_OUTPUT_DEBOUNCE_MS));
        cx.spawn(async move |weak, cx| {
            timer.await;
            let still_current = weak
                .update(cx, |this, _| this.output_syntax.generation == generation)
                .unwrap_or(false);
            if !still_current {
                return;
            }
            let spans = executor
                .spawn(async move { syntax::highlight_lines(&language, &lines).map(Arc::new) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.output_syntax.accept(generation, spans) {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn toggle_syntax_highlight(&mut self, cx: &mut Context<Self>) {
        self.syntax_highlight = !self.syntax_highlight;
        self.settings.syntax_highlight = self.syntax_highlight;
        self.settings.save();
        self.refresh_syntax(cx);
        cx.notify();
    }

    fn refresh_lines(&mut self) {
        self.lines = lines_from_session(&self.session);
        let mut store = self.input_metrics.borrow_mut();
        store.data_version = store.data_version.wrapping_add(1);
    }

    fn refresh_input_metrics(&self) -> crate::row_metrics::RowMetrics {
        let rows = self.model.rows.len();
        let visible = self.visible_input_sides();
        let view = self.view_state.clone();
        let mut store = self.input_metrics.borrow_mut();
        store.set_visible(visible, rows, &view.visible_rows);
        store.recompute_combined(rows, &view.visible_rows);
        store.metrics.clone()
    }

    fn display_of_nearest(&self, model_row: usize) -> Option<usize> {
        self.view_state.display_of(model_row).or_else(|| {
            self.view_state
                .nearest_visible_row(model_row)
                .and_then(|row| self.view_state.display_of(row))
        })
    }

    fn model_row_at_display(&self, display_row: usize) -> Option<usize> {
        self.view_state.model_row(display_row)
    }

    fn visible_target_for_row(&self, model_row: usize) -> Option<usize> {
        if self.view_state.display_of(model_row).is_some() {
            return Some(model_row);
        }
        self.view_state
            .delta_blocks
            .iter()
            .find(|block| block.start > model_row)
            .map(|block| block.start)
            .or_else(|| {
                self.view_state
                    .delta_blocks
                    .iter()
                    .rev()
                    .find(|block| block.end <= model_row)
                    .map(|block| block.start)
            })
            .or_else(|| self.view_state.visible_rows.first().copied())
    }

    fn visible_input_sides(&self) -> [bool; 3] {
        let mut visible = [false; 3];
        let count = self.session.inputs.len().min(3);
        for (side, flag) in visible.iter_mut().enumerate().take(count) {
            *flag = !self.settings.pane_is_hidden(side);
        }
        visible
    }

    fn input_viewport_height(&self) -> f32 {
        let bounds = self.input_bounds.borrow();
        let visible = self.visible_input_sides();
        let mut min: Option<f32> = None;
        for side in 0..3 {
            if !visible[side] {
                continue;
            }
            if let Some(b) = bounds[side] {
                let h = b.size.height.as_f32();
                if h > 1.0 {
                    min = Some(min.map_or(h, |current: f32| current.min(h)));
                }
            }
        }
        min.unwrap_or(220.0)
    }

    fn output_viewport_height(&self) -> f32 {
        self.output_bounds
            .borrow()
            .map(|b| b.size.height.as_f32())
            .filter(|h| *h > 1.0)
            .unwrap_or(160.0)
    }

    fn input_max_h_scroll(&self, side: usize) -> f32 {
        let Some(bounds) = self.input_bounds.borrow()[side.min(2)] else {
            return 0.0;
        };
        let content = self.input_metrics.borrow().side_content_widths[side.min(2)];
        (content - bounds.size.width.as_f32()).max(0.0)
    }

    fn output_max_h_scroll(&self) -> f32 {
        let Some(bounds) = *self.output_bounds.borrow() else {
            return 0.0;
        };
        let content = self.output_metrics.borrow().content_width;
        (content - bounds.size.width.as_f32()).max(0.0)
    }

    fn sync_models(&mut self, cx: &mut Context<Self>) {
        let line_refs = [
            self.lines[0].as_slice(),
            self.lines[1].as_slice(),
            self.lines[2].as_slice(),
        ];
        self.model = Rc::new(InputModel::build_with_lines(
            &self.session.rows,
            self.session.three_way(),
            self.session.merge_active(),
            self.session.doc.as_ref(),
            Some(&line_refs),
        ));
        self.view_state = Rc::new(RowViewState::build(
            &self.model,
            self.view_mode,
            usize::from(self.context_lines),
            self.ignore_minor,
        ));
        let view = self.view_state.clone();
        let conflict_label = self.tr("«合并冲突»");
        self.output_model = if self.session.merge_active() {
            self.session
                .doc
                .as_ref()
                .map(|doc| Rc::new(OutputModel::build_with_placeholder(doc, &conflict_label)))
        } else {
            None
        };
        let rows = self.model.rows.len();
        if rows == 0 {
            self.current_row = 0;
            self.input_scroll_y = 0.0;
            self.first_row = 0;
        } else if self.current_row >= rows {
            self.current_row = rows - 1;
        }
        if rows == 0 || view.visible_rows.is_empty() {
            self.input_scroll_y = 0.0;
            self.first_row = 0;
        } else if view.display_of(self.current_row).is_none()
            && let Some(row) = self.visible_target_for_row(self.current_row)
        {
            self.current_row = row;
        }
        let visible = self.visible_input_sides();
        let input_metrics = {
            let mut store = self.input_metrics.borrow_mut();
            store.set_visible(visible, rows, &view.visible_rows);
            store.recompute_combined(rows, &view.visible_rows);
            store.metrics.clone()
        };
        let input_viewport = self.input_viewport_height();
        self.input_scroll_y = input_metrics.clamp_scroll(self.input_scroll_y, input_viewport);
        self.first_row = input_metrics.row_at_y(self.input_scroll_y).unwrap_or(0);

        let out_rows = self
            .output_model
            .as_ref()
            .map(|model| model.rows.len())
            .unwrap_or(0);
        {
            let mut store = self.output_metrics.borrow_mut();
            store.data_version = store.data_version.wrapping_add(1);
            store.recompute_combined(out_rows);
        }
        if let Some(model) = &self.output_model {
            let count = model.groups.len();
            if self.current_group.is_none_or(|group| group >= count) {
                self.current_group = if count == 0 { None } else { Some(0) };
            }
            if out_rows == 0 {
                self.output_scroll_y = 0.0;
                self.output_first_row = 0;
                self.current_output_row = None;
            } else {
                if self.output_scroll_y <= 0.0 {
                    self.output_first_row = 0;
                }
                if self.current_output_row.is_none_or(|row| row >= out_rows) {
                    self.current_output_row = self.current_group.map(|g| model.group_first_row(g));
                }
            }
        } else {
            self.current_group = None;
            self.current_output_row = None;
            self.output_scroll_y = 0.0;
            self.output_first_row = 0;
        }
        let output_viewport = self.output_viewport_height();
        {
            let store = self.output_metrics.borrow();
            if out_rows > 0 {
                self.output_scroll_y = store
                    .metrics
                    .clamp_scroll(self.output_scroll_y, output_viewport);
                self.output_first_row = store.metrics.row_at_y(self.output_scroll_y).unwrap_or(0);
            }
        }
        if self.find_open && !self.find_pattern.is_empty() {
            self.refresh_find_hits();
        }
        self.refresh_syntax(cx);
    }

    /// Reset selection to the first unresolved conflict (merge mode) or the
    /// first row.
    fn pick_initial_selection(&mut self) {
        self.first_row = 0;
        self.input_scroll_y = 0.0;
        self.h_offset = 0.0;
        self.output_first_row = 0;
        self.output_scroll_y = 0.0;
        self.output_h_offset = 0.0;
        self.current_row = 0;
        self.current_group = None;
        self.current_output_row = None;
        self.selection = None;
        self.selection_anchor = None;
        self.text_selection = None;
        self.input_drag = None;
        self.inline_anchor = None;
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
        if self.view_state.has_visible_rows()
            && self.view_state.display_of(self.current_row).is_none()
            && let Some(row) = self.visible_target_for_row(self.current_row)
        {
            self.current_row = row;
        }
    }

    // ---- session / input lifecycle ----

    fn open_open_modal(&mut self, cx: &mut Context<Self>) {
        if self.modal_open() {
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
            self.toast = Some(self.tr("请至少选择一个输入文件"));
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
        self.modal = None;
        self.open_modal = None;
        self.picker = None;
        self.saved_ok.set(!self.session.merge_active());
        self.refresh_lines();
        self.sync_models(cx);
        self.pick_initial_selection();
        self.reset_editor_for_doc();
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
        self.reset_editor_for_doc();
        if let Some(message) = toast {
            self.toast = Some(message);
        }
        window.set_window_title("rdiff");
        cx.notify();
    }

    fn replace_input_file(&mut self, side: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() {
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
        if self.modal_open() || side >= self.session.inputs.len() {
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
            self.session.language_overrides[idx] = self.session.language_overrides[idx + 1].take();
        }
        self.session.aliases[2] = None;
        self.session.language_overrides[2] = None;
        if self.session.inputs.is_empty() {
            self.session.output = None;
            self.session.output_language_override = None;
            self.session.merge = false;
        }
        self.after_inputs_changed(
            window,
            cx,
            None,
            Some(self.trf("已清空输入 %{slot}", &[("slot", slot_letter(side))])),
        );
    }

    fn paste_into_pane(
        &mut self,
        side: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal_open() {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            self.toast = Some(self.tr("剪贴板没有可粘贴的文本"));
            cx.notify();
            return;
        };
        let target = side.unwrap_or(self.active_pane);
        let len = self.session.inputs.len();
        if len == 0 {
            self.session.merge = false;
        }
        let slot = InputSlot::from_memory(&text, self.tr("剪贴板文本"));
        self.request(
            PendingAction::SetInput {
                side: Some(target),
                slot: Box::new(slot),
                remember: None,
                toast: Some(self.tr("已粘贴剪贴板文本为输入")),
            },
            window,
            cx,
        );
    }

    fn handle_drop(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() {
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
            self.toast = Some(self.tr("一次最多使用前三个文件"));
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
                        self.session.language_overrides[side] = None;
                    } else if len < 3 {
                        self.session.inputs.push(slot);
                    } else {
                        self.session.inputs[2] = slot;
                        self.session.language_overrides[2] = None;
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
        if self.modal_open() {
            return;
        }
        if self.session.inputs.is_empty() {
            self.toast = Some(self.tr("没有可重载的输入"));
            cx.notify();
            return;
        }
        self.request(PendingAction::Reload, window, cx);
    }

    fn reload_inputs_now(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let (reloaded, skipped, errors) = self.session.reload_inputs();
        let mut parts = Vec::new();
        if reloaded > 0 {
            parts.push(self.trf(
                "已重载 %{count} 个文件",
                &[("count", &reloaded.to_string())],
            ));
        }
        if skipped > 0 {
            parts.push(self.trf(
                "跳过 %{count} 个内存输入",
                &[("count", &skipped.to_string())],
            ));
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
        if self.modal_open() {
            return;
        }
        if self.session.inputs.len() < 2 || self.session.is_binary {
            self.toast = Some(self.tr("需要两个文本输入才能切换合并视图"));
            cx.notify();
            return;
        }
        self.request(PendingAction::ToggleMerge, window, cx);
    }

    fn toggle_merge_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session.merge = !self.session.merge;
        let message = if self.session.merge {
            self.tr("已切换到合并视图")
        } else {
            self.tr("已切换到 diff 视图")
        };
        if !self.session.merge {
            self.focus.focus(window, cx);
        }
        self.after_inputs_changed(window, cx, None, Some(message));
    }

    // ---- scrolling & hit testing ----

    fn input_visible_rows(&self) -> usize {
        self.input_visible.get().max(1)
    }

    fn scroll_to_row(&mut self, row: usize) {
        let Some(display_row) = self.display_of_nearest(row) else {
            return;
        };
        let viewport = self.input_viewport_height();
        let store = self.input_metrics.borrow();
        let next = store
            .metrics
            .scroll_to_show(self.input_scroll_y, viewport, display_row);
        self.input_scroll_y = next;
        self.first_row = store.metrics.row_at_y(next).unwrap_or(0);
    }

    fn scroll_output_to_group(&mut self, group: usize) {
        let Some(first) = self.output_model.as_ref().and_then(|model| {
            model
                .rows
                .get(model.group_first_row(group))
                .map(|_| model.group_first_row(group))
        }) else {
            return;
        };
        self.scroll_output_to_row(first);
    }

    fn scroll_output_to_row(&mut self, row: usize) {
        let total = self
            .output_model
            .as_ref()
            .map(|model| model.rows.len())
            .unwrap_or(0);
        if total == 0 {
            return;
        }
        let row = row.min(total - 1);
        let viewport = self.output_viewport_height();
        let store = self.output_metrics.borrow();
        let next = store
            .metrics
            .scroll_to_show(self.output_scroll_y, viewport, row);
        self.output_scroll_y = next;
        self.output_first_row = store.metrics.row_at_y(next).unwrap_or(0);
    }

    fn on_input_scroll(&mut self, side: usize, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(ROW_HEIGHT));
        let dx = delta.x.as_f32();
        let dy = delta.y.as_f32();
        if !self.word_wrap {
            if event.modifiers.shift {
                self.h_offset -= dy;
            } else if dx != 0.0 {
                self.h_offset -= dx;
            }
            let max_h = self.input_max_h_scroll(side);
            self.h_offset = self.h_offset.clamp(0.0, max_h);
        } else {
            self.h_offset = 0.0;
        }
        if !event.modifiers.shift {
            let viewport = self.input_viewport_height();
            let store = self.input_metrics.borrow();
            let next = store
                .metrics
                .clamp_scroll(self.input_scroll_y - dy, viewport);
            self.input_scroll_y = next;
            self.first_row = store.metrics.row_at_y(next).unwrap_or(0);
        }
        cx.notify();
    }

    fn on_output_scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(ROW_HEIGHT));
        let dx = delta.x.as_f32();
        let dy = delta.y.as_f32();
        if !self.word_wrap {
            if event.modifiers.shift {
                self.output_h_offset -= dy;
            } else if dx != 0.0 {
                self.output_h_offset -= dx;
            }
            let max_h = self.output_max_h_scroll();
            self.output_h_offset = self.output_h_offset.clamp(0.0, max_h);
        } else {
            self.output_h_offset = 0.0;
        }
        if !event.modifiers.shift {
            let viewport = self.output_viewport_height();
            let store = self.output_metrics.borrow();
            let next = store
                .metrics
                .clamp_scroll(self.output_scroll_y - dy, viewport);
            self.output_scroll_y = next;
            self.output_first_row = store.metrics.row_at_y(next).unwrap_or(0);
        }
        cx.notify();
    }

    fn select_row(&mut self, row: usize, shift: bool, cx: &mut Context<Self>) {
        if self.model.rows.is_empty() {
            return;
        }
        self.cancel_pending_advance();
        self.toast = None;
        self.text_selection = None;
        self.input_drag = None;
        let mut row = row.min(self.model.rows.len() - 1);
        if let Some(visible_row) = self
            .view_state
            .has_visible_rows()
            .then(|| self.view_state.nearest_visible_row(row))
            .flatten()
        {
            row = visible_row;
        }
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
        self.maybe_auto_copy_input(cx);
        if self.model.merge
            && let Some(group) = self.model.group_of_row(row)
        {
            self.current_group = Some(group);
            if let Some(model) = &self.output_model {
                let first = model.group_first_row(group);
                self.current_output_row = Some(first);
            }
            self.sync_editor_to_current_output_row();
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
        self.text_selection = None;
        self.input_drag = None;
        self.current_group = Some(group);
        let row = row.min(self.model.rows.len().saturating_sub(1));
        self.current_row = self.visible_target_for_row(row).unwrap_or(row);
        self.current_output_row = Some(out_row);
        self.sync_editor_to_current_output_row();
        self.scroll_to_row(self.current_row);
        self.scroll_output_to_group(group);
        let _ = cx;
    }

    /// Align the editor cursor with the selected output row (used by input
    /// navigation/click) without discarding undo history.
    fn sync_editor_to_current_output_row(&mut self) {
        let Some(row) = self.current_output_row else {
            return;
        };
        let Some(doc) = self.session.doc.as_ref() else {
            return;
        };
        let rows = crate::editor::flat_rows(doc);
        if rows.is_empty() {
            return;
        }
        let target = row.min(rows.len() - 1);
        self.editor.set_cursor(
            doc,
            EditorPos {
                row: target,
                col: 0,
            },
            false,
        );
    }

    fn on_input_click(
        &mut self,
        side: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_pane = side.min(2);
        self.focus.focus(window, cx);
        let Some(bounds) = self.input_bounds.borrow()[side] else {
            return;
        };
        if self.try_start_input_scroll_drag(side, bounds, event.position, cx) {
            return;
        }
        if self.model.rows.is_empty() {
            return;
        }
        self.inline_anchor = Some(InlinePointerAnchor {
            surface: InlineSurface::Input(side.min(2)),
            position: event.position,
        });
        let pos = self.input_pos_for_point(side, event.position, window, cx);
        let row = if let Some(pos) = pos {
            pos.row
        } else {
            let content_y = (event.position.y - bounds.origin.y).as_f32() + self.input_scroll_y;
            let metrics = self.input_metrics.borrow().metrics.clone();
            let Some(display_row) = metrics.row_at_y(content_y) else {
                return;
            };
            let Some(row) = self.model_row_at_display(display_row) else {
                return;
            };
            row
        };
        self.select_row(row, event.modifiers.shift, cx);
        self.input_drag = pos.map(|anchor| InputDrag {
            side,
            anchor,
            moved: false,
        });
        cx.notify();
    }

    fn input_pos_for_point(
        &self,
        side: usize,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<InputPos> {
        let side = side.min(2);
        let bounds = self.input_bounds.borrow()[side]?;
        if side >= self.session.inputs.len().min(3) {
            return None;
        }
        let rows = self.model.rows.len();
        if rows == 0 || !self.view_state.has_visible_rows() {
            return None;
        }
        let metrics = self.input_metrics.borrow().metrics.clone();
        let content_y = (position.y - bounds.origin.y).as_f32() + self.input_scroll_y;
        let display_row = metrics.row_at_y(content_y)?;
        let row = self.model_row_at_display(display_row)?;
        let line_idx = row_line(&self.model.rows[row], side)?;
        let line = self.lines[side].get(line_idx)?;
        let text_x = bounds.origin.x + px(paint::input_text_offset(self.show_line_numbers))
            - px(if self.word_wrap { 0.0 } else { self.h_offset });
        let rel_x = position.x - text_x;
        let family = self.ui_font_family(cx);
        let font_size = self.settings.font_size();
        let byte_col = if self.word_wrap {
            let wrap_width =
                paint::input_wrap_width(bounds.size.width.as_f32(), self.show_line_numbers);
            let rel_y = (content_y - metrics.row_top(display_row)).max(0.0);
            paint::wrapped_col_for_point(
                &family,
                font_size,
                line,
                px(wrap_width),
                rel_y,
                rel_x,
                window,
            )
        } else {
            paint::col_for_x(&family, font_size, line, rel_x, window)
        };
        let byte_col = clamp_col(line, byte_col);
        let col = line[..byte_col].chars().count();
        Some(InputPos { row, col })
    }

    fn output_pos_for_point(
        &self,
        position: gpui_kit::Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<EditorPos> {
        let bounds = (*self.output_bounds.borrow())?;
        let model = self.output_model.clone()?;
        if model.rows.is_empty() {
            return None;
        }
        let metrics = self.output_metrics.borrow().metrics.clone();
        let content_y = (position.y - bounds.origin.y).as_f32() + self.output_scroll_y;
        let row = metrics.row_at_y(content_y)?.min(model.rows.len() - 1);
        let rel_y_in_row = (content_y - metrics.row_top(row)).max(0.0);
        let rel_x = position.x
            - (bounds.origin.x + px(30.)
                - px(if self.word_wrap {
                    0.0
                } else {
                    self.output_h_offset
                }));
        let rows = self
            .session
            .doc
            .as_ref()
            .map(crate::editor::flat_rows)
            .unwrap_or_default();
        let text = self
            .session
            .doc
            .as_ref()
            .and_then(|doc| crate::editor::row_text(doc, &rows, row))
            .unwrap_or_default();
        let family = self.ui_font_family(cx);
        let font_size = self.settings.font_size();
        let col = if self.word_wrap {
            let wrap_width = paint::output_wrap_width(bounds.size.width.as_f32());
            paint::wrapped_col_for_point(
                &family,
                font_size,
                &text,
                px(wrap_width),
                rel_y_in_row,
                rel_x,
                window,
            )
        } else {
            paint::col_for_x(&family, font_size, &text, rel_x, window)
        };
        Some(EditorPos { row, col })
    }

    fn on_output_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let output_bounds = *self.output_bounds.borrow();
        if let Some(bounds) = output_bounds
            && self.try_start_output_scroll_drag(bounds, event.position, cx)
        {
            return;
        }
        let Some(pos) = self.output_pos_for_point(event.position, window, cx) else {
            return;
        };
        self.inline_anchor = Some(InlinePointerAnchor {
            surface: InlineSurface::Output,
            position: event.position,
        });
        self.cancel_pending_advance();
        self.toast = None;
        let extend = event.modifiers.shift;
        if let Some(doc) = self.session.doc.as_ref() {
            self.editor.set_cursor(doc, pos, extend);
        }
        self.maybe_auto_copy_output(cx);
        self.editor.dragging = true;
        self.output_focus.focus(window, cx);
        self.sync_cursor_to_output_row();
        if let Some(model) = self.output_model.clone()
            && let Some(row) = model.rows.get(pos.row)
        {
            self.current_output_row = Some(pos.row);
            self.current_group = Some(row.group);
            if let Some(group) = model.groups.get(row.group) {
                let input_row = group
                    .rows
                    .start
                    .min(self.model.rows.len().saturating_sub(1));
                self.current_row = self.visible_target_for_row(input_row).unwrap_or(input_row);
                self.scroll_to_row(self.current_row);
            }
        }
        self.scroll_output_to_row(pos.row);
        cx.notify();
    }

    fn on_output_drag(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor.dragging || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Some(pos) = self.output_pos_for_point(event.position, window, cx) else {
            return;
        };
        if let Some(doc) = self.session.doc.as_ref() {
            self.editor.set_cursor(doc, pos, true);
        }
        self.maybe_auto_copy_output(cx);
        self.sync_cursor_to_output_row();
        self.scroll_output_to_row(pos.row);
        cx.notify();
    }

    fn on_output_drag_end(&mut self, cx: &mut Context<Self>) {
        if self.editor.dragging {
            self.editor.dragging = false;
            cx.notify();
        }
    }

    fn on_overview_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let Some(bounds) = *self.overview_bounds.borrow() else {
            return;
        };
        let ratio = ((event.position.y - bounds.origin.y) / bounds.size.height).clamp(0.0, 1.0);
        let display_row = {
            let store = self.input_metrics.borrow();
            if store.metrics.row_count() == 0 {
                None
            } else {
                store
                    .metrics
                    .row_at_y(ratio * store.metrics.total_height())
                    .or(Some(0))
            }
        };
        let Some(display_row) = display_row else {
            return;
        };
        let Some(row) = self.model_row_at_display(display_row) else {
            return;
        };
        self.select_row(row, false, cx);
        self.scroll_to_row(row);
        cx.notify();
    }

    // ---- navigation ----

    fn nav_delta(&mut self, direction: i32, cx: &mut Context<Self>) {
        self.cancel_pending_advance();
        self.toast = None;
        if self.model.rows.is_empty() {
            return;
        }
        let target = if direction > 0 {
            self.view_state
                .delta_blocks
                .iter()
                .find(|block| block.start > self.current_row)
                .map(|block| block.start)
        } else {
            self.view_state
                .delta_blocks
                .iter()
                .rev()
                .find(|block| block.end <= self.current_row)
                .map(|block| block.start)
        };
        if let Some(row) = target {
            self.select_row(row, false, cx);
            self.scroll_to_row(row);
            cx.notify();
            return;
        }
        self.toast = Some(if direction > 0 {
            self.tr("已到最后一个差异")
        } else {
            self.tr("已到第一个差异")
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
            self.toast = Some(self.tr("没有更多冲突"));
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
        let Some(group) = self.current_group else {
            return;
        };
        self.choose_group(group, side, cx);
    }

    fn choose_group(&mut self, group: usize, side: Side, cx: &mut Context<Self>) {
        if self.modal_open() {
            return;
        }
        self.cancel_pending_advance();
        self.toast = None;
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
            None => self.toast = Some(self.tr("当前组没有可选择的差异")),
            Some(resolved) => {
                self.mark_unsaved();
                self.sync_models(cx);
                self.reset_editor_for_doc();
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
            self.toast = Some(self.tr("请输入正则表达式"));
            cx.notify();
            return;
        }
        if let Err(err) = rdiff_core::validate_regex(&pattern) {
            self.toast = Some(self.trf("正则无效：%{err}", &[("err", &err.to_string())]));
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
            self.toast = Some(self.tr("请先在输入窗格选择行范围（Shift+点击扩展）"));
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
                self.toast = Some(self.trf(
                    "所选范围不包含 %{label} 的行，请选择覆盖全部输入行的连续范围",
                    &[("label", label)],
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
        self.text_selection = None;
        self.input_drag = None;
        self.inline_anchor = None;
        if let Err(err) = self.session.compute(&self.manual_anchors) {
            self.toast = Some(err);
            cx.notify();
            return;
        }
        {
            let mut store = self.input_metrics.borrow_mut();
            store.data_version = store.data_version.wrapping_add(1);
            store.invalidate_widths();
        }
        if self.session.merge_active() {
            self.mark_unsaved();
        }
        self.sync_models(cx);
        self.pick_initial_selection();
        self.reset_editor_for_doc();
        cx.notify();
    }

    // ---- output editing ----

    fn reset_editor_for_doc(&mut self) {
        self.editor.reset(self.session.doc.as_ref());
    }

    fn focus_output_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_merge() || self.modal_open() {
            return;
        }
        self.cancel_pending_advance();
        self.output_focus.focus(window, cx);
        if let Some(doc) = self.session.doc.as_ref() {
            let rows = crate::editor::flat_rows(doc);
            if !rows.is_empty() {
                let target = self
                    .current_group
                    .and_then(|group| {
                        rows.iter()
                            .enumerate()
                            .find(|(_, row)| row.group == group && !row.conflict)
                            .map(|(idx, _)| idx)
                    })
                    .or(self.current_output_row)
                    .unwrap_or(0)
                    .min(rows.len() - 1);
                let len = crate::editor::row_text(doc, &rows, target)
                    .map(|text| text.len())
                    .unwrap_or(0);
                self.editor.set_cursor(
                    doc,
                    EditorPos {
                        row: target,
                        col: len,
                    },
                    false,
                );
            }
        }
        self.sync_cursor_to_output_row();
        self.scroll_output_to_row(self.editor.cursor.row);
        cx.notify();
    }

    fn sync_cursor_to_output_row(&mut self) {
        let Some(model) = self.output_model.clone() else {
            return;
        };
        if let Some(row) = model.rows.get(self.editor.cursor.row) {
            self.current_output_row = Some(self.editor.cursor.row);
            self.current_group = Some(row.group);
            if let Some(group) = model.groups.get(row.group) {
                let input_row = group
                    .rows
                    .start
                    .min(self.model.rows.len().saturating_sub(1));
                self.current_row = self.visible_target_for_row(input_row).unwrap_or(input_row);
            }
        }
    }

    fn after_editor_change(&mut self, cx: &mut Context<Self>) {
        self.mark_unsaved();
        self.sync_models(cx);
        if let Some(doc) = self.session.doc.as_ref() {
            self.editor.clamp(doc);
        }
        self.sync_cursor_to_output_row();
        self.scroll_output_to_row(self.editor.cursor.row);
        self.maybe_auto_copy_output(cx);
        cx.notify();
    }

    // ---- layout, wrapping and scrollbars ----

    fn toggle_word_wrap(&mut self, cx: &mut Context<Self>) {
        let input_top = self
            .input_metrics
            .borrow()
            .metrics
            .row_at_y(self.input_scroll_y)
            .unwrap_or(0);
        let output_top = self
            .output_metrics
            .borrow()
            .metrics
            .row_at_y(self.output_scroll_y)
            .unwrap_or(0);
        self.word_wrap = !self.word_wrap;
        self.settings.word_wrap = self.word_wrap;
        self.settings.save();
        self.h_offset = 0.0;
        self.output_h_offset = 0.0;
        {
            let mut store = self.input_metrics.borrow_mut();
            store.wrap = self.word_wrap;
            store.invalidate_widths();
        }
        let metrics = self.refresh_input_metrics();
        let top = input_top.min(metrics.row_count().saturating_sub(1));
        self.input_scroll_y = metrics.row_top(top);
        self.first_row = top;
        {
            let mut store = self.output_metrics.borrow_mut();
            store.wrap = self.word_wrap;
            store.invalidate();
            let rows = self
                .output_model
                .as_ref()
                .map(|model| model.rows.len())
                .unwrap_or(0);
            store.recompute_combined(rows);
            let metrics = store.metrics.clone();
            let top = output_top.min(metrics.row_count().saturating_sub(1));
            self.output_scroll_y = metrics.row_top(top);
            self.output_first_row = top;
        }
        cx.notify();
    }

    fn toggle_line_numbers(&mut self, cx: &mut Context<Self>) {
        self.show_line_numbers = !self.show_line_numbers;
        self.settings.show_line_numbers = self.show_line_numbers;
        self.settings.save();
        {
            let mut store = self.input_metrics.borrow_mut();
            store.show_line_numbers = self.show_line_numbers;
            store.invalidate_widths();
        }
        cx.notify();
    }

    fn set_split_orientation(&mut self, orientation: SplitOrientation, cx: &mut Context<Self>) {
        if self.settings.split_orientation == orientation {
            return;
        }
        self.settings.split_orientation = orientation;
        self.settings.save();
        self.input_metrics.borrow_mut().invalidate_widths();
        cx.notify();
    }

    fn toggle_pane_visibility(&mut self, side: usize, cx: &mut Context<Self>) {
        if side >= self.session.inputs.len() {
            return;
        }
        let top = self
            .input_metrics
            .borrow()
            .metrics
            .row_at_y(self.input_scroll_y)
            .unwrap_or(0);
        self.settings.toggle_pane_hidden(side);
        self.settings.save();
        let metrics = self.refresh_input_metrics();
        let top = top.min(metrics.row_count().saturating_sub(1));
        self.input_scroll_y = metrics.row_top(top);
        self.first_row = top;
        if self.settings.pane_is_hidden(self.active_pane)
            && let Some(next) =
                (0..self.session.inputs.len()).find(|side| !self.settings.pane_is_hidden(*side))
        {
            self.active_pane = next;
        }
        cx.notify();
    }

    fn reset_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.reset_layout_defaults();
        self.settings.save();
        self.input_metrics.borrow_mut().invalidate_widths();
        self.output_metrics.borrow_mut().invalidate();
        window.resize(gpui_kit::size(px(1320.), px(880.)));
        cx.notify();
    }

    fn try_start_input_scroll_drag(
        &mut self,
        side: usize,
        bounds: Bounds<Pixels>,
        position: gpui_kit::Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let side = side.min(2);
        let metrics = self.input_metrics.borrow().metrics.clone();
        if let Some(geom) =
            paint::vertical_scrollbar(bounds, metrics.total_height(), self.input_scroll_y)
            && point_in_bounds(geom.track, position)
        {
            let grab = if point_in_bounds(geom.thumb, position) {
                (position.y - geom.thumb.origin.y).as_f32()
            } else {
                geom.thumb.size.height.as_f32() / 2.0
            };
            self.scroll_drag = Some(ScrollDrag {
                kind: ScrollKind::InputV(side),
                grab,
                geom,
            });
            self.apply_scroll_drag(position, cx);
            return true;
        }
        if !self.word_wrap {
            let content_w = self.input_metrics.borrow().side_content_widths[side];
            if let Some(geom) = paint::horizontal_scrollbar(bounds, content_w, self.h_offset)
                && point_in_bounds(geom.track, position)
            {
                let grab = if point_in_bounds(geom.thumb, position) {
                    (position.x - geom.thumb.origin.x).as_f32()
                } else {
                    geom.thumb.size.width.as_f32() / 2.0
                };
                self.scroll_drag = Some(ScrollDrag {
                    kind: ScrollKind::InputH(side),
                    grab,
                    geom,
                });
                self.apply_scroll_drag(position, cx);
                return true;
            }
        }
        false
    }

    fn try_start_output_scroll_drag(
        &mut self,
        bounds: Bounds<Pixels>,
        position: gpui_kit::Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let metrics = self.output_metrics.borrow().metrics.clone();
        if let Some(geom) =
            paint::vertical_scrollbar(bounds, metrics.total_height(), self.output_scroll_y)
            && point_in_bounds(geom.track, position)
        {
            let grab = if point_in_bounds(geom.thumb, position) {
                (position.y - geom.thumb.origin.y).as_f32()
            } else {
                geom.thumb.size.height.as_f32() / 2.0
            };
            self.scroll_drag = Some(ScrollDrag {
                kind: ScrollKind::OutputV,
                grab,
                geom,
            });
            self.apply_scroll_drag(position, cx);
            return true;
        }
        if !self.word_wrap {
            let content_w = self.output_metrics.borrow().content_width;
            if let Some(geom) = paint::horizontal_scrollbar(bounds, content_w, self.output_h_offset)
                && point_in_bounds(geom.track, position)
            {
                let grab = if point_in_bounds(geom.thumb, position) {
                    (position.x - geom.thumb.origin.x).as_f32()
                } else {
                    geom.thumb.size.width.as_f32() / 2.0
                };
                self.scroll_drag = Some(ScrollDrag {
                    kind: ScrollKind::OutputH,
                    grab,
                    geom,
                });
                self.apply_scroll_drag(position, cx);
                return true;
            }
        }
        false
    }

    fn apply_scroll_drag(&mut self, position: gpui_kit::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(drag) = self.scroll_drag else {
            return;
        };
        match drag.kind {
            ScrollKind::InputV(_) | ScrollKind::OutputV => {
                let track_top = drag.geom.track.origin.y.as_f32();
                let track_len = drag.geom.track.size.height.as_f32();
                let thumb_len = drag.geom.thumb.size.height.as_f32();
                let travel = (track_len - thumb_len).max(0.001);
                let thumb_top = (position.y.as_f32() - track_top - drag.grab).clamp(0.0, travel);
                let scroll = (thumb_top / travel) * drag.geom.max_scroll;
                if drag.kind == ScrollKind::OutputV {
                    self.output_scroll_y = scroll;
                    self.output_first_row = self
                        .output_metrics
                        .borrow()
                        .metrics
                        .row_at_y(scroll)
                        .unwrap_or(0);
                } else {
                    self.input_scroll_y = scroll;
                    self.first_row = self
                        .input_metrics
                        .borrow()
                        .metrics
                        .row_at_y(scroll)
                        .unwrap_or(0);
                }
            }
            ScrollKind::InputH(_) => {
                let track_left = drag.geom.track.origin.x.as_f32();
                let track_len = drag.geom.track.size.width.as_f32();
                let thumb_len = drag.geom.thumb.size.width.as_f32();
                let travel = (track_len - thumb_len).max(0.001);
                let thumb_left = (position.x.as_f32() - track_left - drag.grab).clamp(0.0, travel);
                self.h_offset = (thumb_left / travel) * drag.geom.max_scroll;
            }
            ScrollKind::OutputH => {
                let track_left = drag.geom.track.origin.x.as_f32();
                let track_len = drag.geom.track.size.width.as_f32();
                let thumb_len = drag.geom.thumb.size.width.as_f32();
                let travel = (track_len - thumb_len).max(0.001);
                let thumb_left = (position.x.as_f32() - track_left - drag.grab).clamp(0.0, travel);
                self.output_h_offset = (thumb_left / travel) * drag.geom.max_scroll;
            }
        }
        cx.notify();
    }

    fn start_pane_split_drag(
        &mut self,
        left: usize,
        right: usize,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let horizontal = self.settings.split_orientation == SplitOrientation::SideBySide;
        let visible = self.visible_input_sides();
        let mut sizes = [None; 3];
        {
            let bounds = self.input_bounds.borrow();
            for side in 0..3 {
                if visible[side]
                    && let Some(b) = bounds[side]
                {
                    sizes[side] = Some(if horizontal {
                        b.size.width.as_f32()
                    } else {
                        b.size.height.as_f32()
                    });
                }
            }
        }
        let start = if horizontal {
            event.position.x.as_f32()
        } else {
            event.position.y.as_f32()
        };
        self.split_drag = Some(SplitDrag {
            kind: SplitKind::Panes { left, right },
            start,
            input_total: 0.0,
            output_total: 0.0,
            pane_sizes: sizes,
        });
        self.cancel_pending_advance();
        cx.notify();
    }

    fn start_vertical_split_drag(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        let out_total = self
            .output_bounds
            .borrow()
            .map(|b| b.size.height.as_f32() + 32.0)
            .unwrap_or(220.0);
        let in_total = {
            let bounds = self.input_bounds.borrow();
            let visible = self.visible_input_sides();
            let mut total = 0.0f32;
            let mut count = 0usize;
            if self.settings.split_orientation == SplitOrientation::SideBySide {
                for side in 0..3 {
                    if visible[side]
                        && let Some(b) = bounds[side]
                    {
                        total = b.size.height.as_f32() + 32.0;
                        break;
                    }
                }
            } else {
                for side in 0..3 {
                    if visible[side]
                        && let Some(b) = bounds[side]
                    {
                        total += b.size.height.as_f32() + 32.0;
                        count += 1;
                    }
                }
                if count > 1 {
                    total += 5.0 * (count as f32 - 1.0);
                }
            }
            if total > 1.0 { total } else { 500.0 }
        };
        self.split_drag = Some(SplitDrag {
            kind: SplitKind::Vertical,
            start: event.position.y.as_f32(),
            input_total: in_total,
            output_total: out_total,
            pane_sizes: [None; 3],
        });
        self.cancel_pending_advance();
        cx.notify();
    }

    fn drag_resize_cursor(&self) -> Option<CursorStyle> {
        let drag = self.split_drag.as_ref()?;
        Some(match drag.kind {
            SplitKind::Vertical => CursorStyle::ResizeRow,
            SplitKind::Panes { .. } => match self.settings.split_orientation {
                SplitOrientation::SideBySide => CursorStyle::ResizeColumn,
                SplitOrientation::Stacked => CursorStyle::ResizeRow,
            },
        })
    }

    fn on_root_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if let Some(drag) = self.split_drag.clone() {
            match drag.kind {
                SplitKind::Vertical => {
                    let delta = event.position.y.as_f32() - drag.start;
                    let total = (drag.input_total + drag.output_total).max(1.0);
                    let max_out = (total - 140.0).max(120.0);
                    let new_out = (drag.output_total - delta).clamp(120.0, max_out);
                    self.settings.layout_output_ratio = (new_out / total).clamp(0.12, 0.6);
                    cx.notify();
                }
                SplitKind::Panes { left, right } => {
                    let horizontal =
                        self.settings.split_orientation == SplitOrientation::SideBySide;
                    let coord = if horizontal {
                        event.position.x.as_f32()
                    } else {
                        event.position.y.as_f32()
                    };
                    let delta = coord - drag.start;
                    let mut sizes = drag.pane_sizes;
                    let left_size = sizes[left].unwrap_or(1.0);
                    let right_size = sizes[right].unwrap_or(1.0);
                    let pair = (left_size + right_size).max(2.0);
                    let new_left = (left_size + delta).clamp(60.0, pair - 60.0);
                    sizes[left] = Some(new_left);
                    sizes[right] = Some(pair - new_left);
                    let visible = self.visible_input_sides();
                    let total: f32 = sizes
                        .iter()
                        .enumerate()
                        .filter(|(side, _)| visible[*side])
                        .filter_map(|(_, size)| *size)
                        .sum();
                    if total > 0.0 {
                        let count = self.session.inputs.len().min(3);
                        let mut ratios: Vec<f32> = (0..count)
                            .map(|side| self.settings.pane_ratio(side))
                            .collect();
                        for side in 0..count {
                            if visible[side]
                                && let Some(size) = sizes[side]
                            {
                                ratios[side] = size / total;
                            }
                        }
                        self.settings.layout_pane_ratios = ratios;
                    }
                    cx.notify();
                }
            }
            return;
        }
        if self.scroll_drag.is_some() {
            self.apply_scroll_drag(event.position, cx);
            return;
        }
        if let Some(mut drag) = self.input_drag
            && let Some(pos) = self.input_pos_for_point(drag.side, event.position, window, cx)
            && (drag.moved || pos != drag.anchor)
        {
            if !drag.moved {
                drag.moved = true;
                self.selection = None;
                self.selection_anchor = None;
                self.last_auto_copy_input = None;
                self.cancel_pending_advance();
                self.toast = None;
            }
            self.input_drag = Some(drag);
            self.text_selection = Some(InputTextSelection {
                side: drag.side,
                anchor: drag.anchor,
                focus: pos,
            });
            self.active_pane = drag.side.min(2);
            cx.notify();
        }
    }

    fn on_root_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut saved = false;
        if self.split_drag.take().is_some() {
            self.settings.save();
            saved = true;
            cx.notify();
        }
        if self.scroll_drag.take().is_some() {
            cx.notify();
        }
        if self.input_drag.take().is_some() {
            if let Some(selection) = self.text_selection
                && selection.is_empty()
            {
                self.text_selection = None;
            }
            cx.notify();
        }
        if self.editor.dragging {
            self.editor.dragging = false;
            cx.notify();
        }
        let _ = saved;
    }

    fn on_root_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal_open()
            || self.output_focus.is_focused(window)
            || self.session.inputs.is_empty()
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return;
        }
        if self.view_state.visible_rows.is_empty() {
            return;
        }
        let last_display = self.view_state.visible_rows.len() - 1;
        let current_display = self
            .view_state
            .display_of(self.current_row)
            .unwrap_or_else(|| {
                self.view_state
                    .nearest_visible_row(self.current_row)
                    .and_then(|row| self.view_state.display_of(row))
                    .unwrap_or(0)
            }) as i64;
        let visible = self.input_visible_rows().max(1) as i64;
        let target_display = match key {
            "up" => (current_display - 1).max(0) as usize,
            "down" => (current_display + 1).min(last_display as i64) as usize,
            "pageup" => (current_display - visible).max(0) as usize,
            "pagedown" => (current_display + visible).min(last_display as i64) as usize,
            "home" => 0,
            "end" => last_display,
            _ => return,
        };
        let Some(target) = self.model_row_at_display(target_display) else {
            return;
        };
        self.select_row(target, false, cx);
        self.scroll_to_row(target);
        cx.stop_propagation();
        cx.notify();
    }

    fn jump_first_delta(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self
            .view_state
            .delta_blocks
            .first()
            .map(|block| block.start)
        else {
            self.toast = Some(self.tr("没有差异"));
            cx.notify();
            return;
        };
        self.select_row(row, false, cx);
        self.scroll_to_row(row);
        cx.notify();
    }

    fn jump_last_delta(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.view_state.delta_blocks.last().map(|block| block.start) else {
            self.toast = Some(self.tr("没有差异"));
            cx.notify();
            return;
        };
        self.select_row(row, false, cx);
        self.scroll_to_row(row);
        cx.notify();
    }

    fn jump_current_delta(&mut self, cx: &mut Context<Self>) {
        if self.model.rows.is_empty() {
            return;
        }
        let target = self
            .view_state
            .delta_blocks
            .iter()
            .find(|block| block.start <= self.current_row && self.current_row < block.end)
            .or_else(|| {
                self.view_state
                    .delta_blocks
                    .iter()
                    .find(|block| block.start > self.current_row)
            })
            .map(|block| block.start);
        let Some(row) = target else {
            self.toast = Some(self.tr("当前没有差异"));
            cx.notify();
            return;
        };
        self.select_row(row, false, cx);
        self.scroll_to_row(row);
        cx.notify();
    }

    // ---- find, split/join, auto-copy and export ----

    fn refresh_find_hits(&mut self) {
        if self.find_pattern.is_empty() {
            self.find_hits.clear();
            self.find_index = None;
            self.find_side_matches = std::array::from_fn(|_| Rc::new(Vec::new()));
            self.find_output_matches = Rc::new(Vec::new());
            return;
        }
        let side_lines: &[Vec<String>; 3] = self.lines.as_ref();
        let output_rows = self
            .output_model
            .as_ref()
            .map(|model| model.rows.len())
            .unwrap_or(0);
        let mut hits = crate::search::find_all(
            &self.find_pattern,
            self.find_case,
            side_lines,
            self.session.inputs.len(),
            &self.model.rows,
            self.output_model.as_deref(),
        );
        hits.retain(|hit| {
            matches!(hit.target, SearchTarget::Output)
                || self.view_state.display_of(hit.input_row).is_some()
        });
        let (mut side_hl, output_hl) =
            crate::search::collect_highlights(&hits, self.model.rows.len(), output_rows);
        self.find_side_matches = [
            Rc::new(std::mem::take(&mut side_hl[0])),
            Rc::new(std::mem::take(&mut side_hl[1])),
            Rc::new(std::mem::take(&mut side_hl[2])),
        ];
        self.find_output_matches = Rc::new(output_hl);
        let len = hits.len();
        self.find_hits = hits;
        if len == 0 {
            self.find_index = None;
        } else if self.find_index.is_none_or(|index| index >= len) {
            self.find_index = Some(0);
        }
    }

    fn on_find_pattern_changed(&mut self, value: &str, cx: &mut Context<Self>) {
        self.find_pattern = value.to_owned();
        self.refresh_find_hits();
        if self.find_open && !self.find_hits.is_empty() {
            let idx = self
                .find_hits
                .iter()
                .position(|hit| hit.input_row >= self.current_row)
                .unwrap_or(0);
            self.goto_find_hit(idx, cx);
        } else {
            cx.notify();
        }
    }

    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() {
            return;
        }
        self.find_open = true;
        self.cancel_pending_advance();
        if self._find_subscription.is_none() {
            let input_entity = self.find_input.clone();
            let press_enter = cx.subscribe(
                &input_entity,
                move |this, _input, event: &InputEvent, cx| {
                    if let InputEvent::PressEnter { secondary, shift } = event {
                        let direction = if *secondary || *shift { -1 } else { 1 };
                        this.find_next(direction, cx);
                    }
                },
            );
            // Observe instead of relying only on `InputEvent::Change`: observed
            // updates also fire for IME composition and `set_value`.
            let value_changed = cx.observe(&input_entity, |this, input, cx| {
                let value = input.read(cx).value().to_string();
                if value != this.find_pattern {
                    this.on_find_pattern_changed(&value, cx);
                }
            });
            self._find_subscription = Some(vec![press_enter, value_changed]);
        }
        let value = self.find_input.read(cx).value().to_string();
        self.find_pattern = value;
        self.refresh_find_hits();
        if !self.find_hits.is_empty() {
            let idx = self
                .find_hits
                .iter()
                .position(|hit| hit.input_row >= self.current_row)
                .unwrap_or(0);
            self.goto_find_hit(idx, cx);
        }
        self.find_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        self.find_pattern.clear();
        self.find_hits.clear();
        self.find_index = None;
        self.find_side_matches = std::array::from_fn(|_| Rc::new(Vec::new()));
        self.find_output_matches = Rc::new(Vec::new());
        self.focus.focus(window, cx);
        cx.notify();
    }

    // ---- settings panel ----

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_pending_advance();
        self.picker = None;
        self.open_modal = None;
        self.capturing_shortcut = None;
        self.settings_tab = SettingsTab::Appearance;
        let value = self.settings.regex_auto_merge.clone();
        self.settings_regex_input
            .update(cx, |state, cx| state.set_value(value, window, cx));
        self.modal = Some(Modal::Settings);
        cx.notify();
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.capturing_shortcut = None;
        self.modal = None;
        let value = self.settings.regex_auto_merge.clone();
        self.regex_input
            .update(cx, |state, cx| state.set_value(value, window, cx));
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn handle_captured_keystroke(
        &mut self,
        keystroke: &gpui_kit::Keystroke,
        cx: &mut Context<Self>,
    ) {
        let Some(action_id) = self.capturing_shortcut.clone() else {
            return;
        };
        let key = keystroke.key.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "control"
                | "ctrl"
                | "shift"
                | "alt"
                | "platform"
                | "cmd"
                | "super"
                | "win"
                | "function"
                | "fn"
        ) {
            return;
        }
        if key == "escape" && !keystroke.modifiers.modified() {
            self.capturing_shortcut = None;
            cx.notify();
            return;
        }
        let text = keystroke.unparse(cx.platform_info().os);
        if !crate::shortcuts::validate_keystroke(&text) {
            self.toast = Some(self.tr("快捷键无效，请重试"));
            cx.notify();
            return;
        }
        self.settings.shortcuts.insert(action_id, text.clone());
        self.settings.save();
        self.capturing_shortcut = None;
        self.toast = Some(self.trf("已设置快捷键 %{key}（重启后生效）", &[("key", &text)]));
        cx.notify();
    }

    fn set_theme_pref(&mut self, theme: ThemePref, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.theme = theme;
        self.settings.save();
        crate::ui::apply_theme(theme, window, cx);
        cx.notify();
    }

    fn apply_language_ui(
        &mut self,
        old: &str,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholders = [
            (
                self.regex_input.clone(),
                translate(new, "正则自动合并（整行匹配）"),
            ),
            (
                self.encoding_input.clone(),
                translate(new, "编码标签，如 gbk / shift_jis"),
            ),
            (
                self.language_filter_input.clone(),
                translate(new, "搜索语言…"),
            ),
            (
                self.find_input.clone(),
                translate(new, "查找文本（Ctrl+F）"),
            ),
            (
                self.settings_font_input.clone(),
                translate(new, "字体族（留空沿用主题字体）"),
            ),
            (
                self.settings_font_size_input.clone(),
                translate(new, "字号 8–18"),
            ),
            (
                self.settings_tab_size_input.clone(),
                translate(new, "Tab 宽度 1–16"),
            ),
            (
                self.settings_regex_input.clone(),
                translate(new, "正则自动合并（整行匹配）"),
            ),
        ];
        for (entity, placeholder) in placeholders {
            entity.update(cx, |state, cx| {
                state.set_placeholder(placeholder, window, cx);
            });
        }
        let old_name = translate(old, "剪贴板文本");
        let new_name = translate(new, "剪贴板文本");
        for slot in &mut self.session.inputs {
            if let InputOrigin::Memory { name } = &mut slot.origin
                && *name == old_name
            {
                *name = new_name.clone();
            }
        }
        self.sync_models(cx);
    }

    fn set_language(&mut self, language: &str, window: &mut Window, cx: &mut Context<Self>) {
        let old = self.settings.language.clone();
        let new = crate::settings::canonical_language(language);
        if old == new {
            return;
        }
        self.settings.language = new.clone();
        self.settings.save();
        self.apply_language_ui(&old, &new, window, cx);
        self.toast = Some(translate(&new, "界面语言已切换（立即生效）"));
        cx.notify();
    }

    fn reset_all_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let old_language = self.settings.language.clone();
        self.settings.reset_defaults();
        self.settings.save();
        let settings = self.settings.clone();
        self.settings_font_input.update(cx, |state, cx| {
            state.set_value(settings.font_family.clone(), window, cx)
        });
        self.settings_font_size_input.update(cx, |state, cx| {
            state.set_value(settings.font_size().to_string(), window, cx)
        });
        self.settings_tab_size_input.update(cx, |state, cx| {
            state.set_value(settings.tab_size.to_string(), window, cx)
        });
        self.settings_regex_input.update(cx, |state, cx| {
            state.set_value(settings.regex_auto_merge.clone(), window, cx)
        });
        self.regex_input.update(cx, |state, cx| {
            state.set_value(settings.regex_auto_merge.clone(), window, cx)
        });
        for (idx, key) in COLOR_KEYS.iter().enumerate() {
            let value = settings
                .custom_colors
                .get(*key)
                .cloned()
                .unwrap_or_default();
            self.settings_color_inputs[idx]
                .update(cx, |state, cx| state.set_value(value, window, cx));
        }
        self.show_whitespace_chars = settings.show_whitespace_chars;
        self.highlight_whitespace_delta = settings.highlight_whitespace_delta;
        self.auto_advance = settings.auto_advance;
        self.word_wrap = settings.word_wrap;
        self.show_line_numbers = settings.show_line_numbers;
        self.syntax_highlight = settings.syntax_highlight;
        self.view_mode = if settings.show_only_differences {
            DiffDisplayMode::ChangesOnly
        } else {
            DiffDisplayMode::All
        };
        self.context_lines = settings.context_lines.min(MAX_CONTEXT_LINES as u8);
        self.ignore_minor = settings.ignore_minor_differences;
        self.view_state = Rc::new(RowViewState::build(
            &self.model,
            self.view_mode,
            usize::from(self.context_lines),
            self.ignore_minor,
        ));
        if let Some(row) = self.visible_target_for_row(self.current_row) {
            self.current_row = row;
        }
        self.refresh_syntax(cx);
        self.capturing_shortcut = None;
        {
            let mut store = self.input_metrics.borrow_mut();
            store.wrap = self.word_wrap;
            store.show_line_numbers = self.show_line_numbers;
            store.invalidate_widths();
        }
        {
            let mut store = self.output_metrics.borrow_mut();
            store.wrap = self.word_wrap;
            store.invalidate();
        }
        let _ = self.refresh_input_metrics();
        let out_rows = self
            .output_model
            .as_ref()
            .map(|model| model.rows.len())
            .unwrap_or(0);
        self.output_metrics
            .borrow_mut()
            .recompute_combined(out_rows);
        crate::ui::apply_theme(self.settings.theme, window, cx);
        let new_language = self.settings.language.clone();
        self.apply_language_ui(&old_language, &new_language, window, cx);
        self.toast = Some(self.tr("已恢复默认设置"));
        cx.notify();
    }

    fn reset_shortcut(&mut self, action_id: &str, cx: &mut Context<Self>) {
        if self.settings.shortcuts.remove(action_id).is_some() {
            self.settings.save();
            self.capturing_shortcut = None;
            cx.notify();
        }
    }

    fn cycle_whitespace_default(&mut self, three_way: bool, cx: &mut Context<Self>) {
        if three_way {
            self.settings.white_space_3file_default =
                (self.settings.white_space_3file_default + 1) % 4;
        } else {
            self.settings.white_space_2file_default =
                (self.settings.white_space_2file_default + 1) % 3;
        }
        self.settings.save();
        cx.notify();
    }

    fn adjust_advance_delay(&mut self, delta: i64, cx: &mut Context<Self>) {
        let next = (self.settings.auto_advance_delay_ms.min(2000) as i64 + delta).clamp(0, 2000);
        self.settings.auto_advance_delay_ms = next as u64;
        self.settings.save();
        cx.notify();
    }

    fn clear_recent(&mut self, which: u8, cx: &mut Context<Self>) {
        if which == 0 || which == 1 {
            self.settings.recent_inputs.clear();
        }
        if which == 0 || which == 2 {
            self.settings.recent_outputs.clear();
        }
        self.settings.save();
        cx.notify();
    }

    fn toggle_diff_option_in_settings(
        &mut self,
        which: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.settings.clone();
        match which {
            0 => next.ignore_case = !next.ignore_case,
            1 => next.ignore_numbers = !next.ignore_numbers,
            _ => next.ignore_comments = !next.ignore_comments,
        }
        self.request(
            PendingAction::ApplyDiffOptions {
                settings: Box::new(next),
            },
            window,
            cx,
        );
    }

    fn toggle_find_case(&mut self, cx: &mut Context<Self>) {
        self.find_case = !self.find_case;
        self.refresh_find_hits();
        if self.find_open && !self.find_hits.is_empty() {
            let idx = self
                .find_hits
                .iter()
                .position(|hit| hit.input_row >= self.current_row)
                .unwrap_or(0);
            self.goto_find_hit(idx, cx);
        } else {
            cx.notify();
        }
    }

    fn find_next(&mut self, direction: i32, cx: &mut Context<Self>) {
        if !self.find_open || self.find_pattern.is_empty() {
            return;
        }
        if self.find_hits.is_empty() {
            self.refresh_find_hits();
        }
        let len = self.find_hits.len();
        if len == 0 {
            self.toast = Some(self.tr("未找到匹配"));
            cx.notify();
            return;
        }
        let index = match self.find_index {
            Some(current) if direction >= 0 => (current + 1) % len,
            Some(current) => (current + len - 1) % len,
            None => 0,
        };
        self.goto_find_hit(index, cx);
    }

    fn goto_find_hit(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(hit) = self.find_hits.get(index).cloned() else {
            return;
        };
        self.find_index = Some(index);
        self.toast = None;
        self.select_row(hit.input_row, false, cx);
        match hit.target {
            SearchTarget::Input(side) => {
                self.active_pane = side.min(2);
            }
            SearchTarget::Output => {
                if let Some(out_row) = hit.output_row
                    && let Some(model) = self.output_model.clone()
                    && let Some(row) = model.rows.get(out_row)
                {
                    self.current_output_row = Some(out_row);
                    self.current_group = Some(row.group);
                    self.scroll_output_to_row(out_row);
                }
            }
        }
        self.scroll_to_row(hit.input_row);
        cx.notify();
    }

    fn selected_row_bounds(&self) -> Option<(usize, usize)> {
        self.selection
            .filter(|(start, end)| end > start)
            .map(|(start, end)| (start, end - 1))
    }

    fn split_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let Some((first_row, last_row)) = self.selected_row_bounds() else {
            self.toast = Some(self.tr("请先在输入窗格选择行范围"));
            cx.notify();
            return;
        };
        self.request(
            PendingAction::SplitDiff {
                first_row,
                last_row,
            },
            window,
            cx,
        );
    }

    fn join_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let Some((first_row, last_row)) = self.selected_row_bounds() else {
            self.toast = Some(self.tr("请先在输入窗格选择行范围"));
            cx.notify();
            return;
        };
        self.request(
            PendingAction::JoinDiff {
                first_row,
                last_row,
            },
            window,
            cx,
        );
    }

    fn visible_input_rows_text(&self, side: usize, start: usize, end: usize) -> String {
        let mut lines = Vec::new();
        for row in self.view_state.visible_rows_in(start, end) {
            if let Some(line_idx) = row_line(&self.model.rows[row], side)
                && let Some(line) = self.lines.get(side).and_then(|lines| lines.get(line_idx))
            {
                lines.push(line.as_str());
            }
        }
        lines.join("\n")
    }

    fn visible_input_selection_text(&self, selection: InputTextSelection) -> String {
        let side = selection.side;
        if side >= 3 {
            return String::new();
        }
        let (start, end) = selection.bounds();
        let mut output = String::new();
        let mut first = true;
        for row in self
            .view_state
            .visible_rows_in(start.row, end.row.saturating_add(1))
        {
            let Some(line_idx) = row_line(&self.model.rows[row], side) else {
                continue;
            };
            let Some(line) = self.lines.get(side).and_then(|lines| lines.get(line_idx)) else {
                continue;
            };
            let chars: Vec<char> = line.chars().collect();
            let from = if row == start.row {
                start.col.min(chars.len())
            } else {
                0
            };
            let to = if row == end.row {
                end.col.min(chars.len())
            } else {
                chars.len()
            };
            if !first {
                output.push('\n');
            }
            output.extend(chars[from..to.max(from)].iter());
            first = false;
        }
        output
    }

    fn copy_input(&mut self, cx: &mut Context<Self>) {
        if self.modal_open() || self.session.inputs.is_empty() {
            return;
        }
        let side = self.active_pane.min(2);
        let text = self
            .text_selection
            .map(|selection| self.visible_input_selection_text(selection))
            .filter(|text| !text.is_empty())
            .or_else(|| {
                self.selection
                    .map(|(start, end)| self.visible_input_rows_text(side, start, end))
                    .filter(|text| !text.is_empty())
            })
            .or_else(|| {
                let row = self.current_row;
                let text = self.visible_input_rows_text(side, row, row.saturating_add(1));
                (!text.is_empty()).then_some(text)
            });
        match text {
            Some(text) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                self.toast = Some(self.tr("已复制选中文本"));
            }
            None => {
                self.toast = Some(self.tr("请先选择要复制的文本"));
            }
        }
        cx.notify();
    }

    fn input_selection_clipboard_text(&self, start: usize, end: usize) -> String {
        let roles = ["A", "B", "C"];
        let mut sections = Vec::new();
        for (side, role) in roles
            .iter()
            .enumerate()
            .take(self.session.inputs.len().min(3))
        {
            let mut lines = Vec::new();
            for row in self.view_state.visible_rows_in(start, end) {
                if let Some(line_idx) = row_line(&self.model.rows[row], side)
                    && let Some(line) = self.lines.get(side).and_then(|lines| lines.get(line_idx))
                {
                    lines.push(line.as_str());
                }
            }
            if !lines.is_empty() {
                sections.push(format!("{role}:\n{}", lines.join("\n")));
            }
        }
        sections.join("\n\n")
    }

    fn maybe_auto_copy_input(&mut self, cx: &mut Context<Self>) {
        if !self.settings.auto_copy_selection {
            self.last_auto_copy_input = None;
            return;
        }
        let Some((start, end)) = self.selection else {
            self.last_auto_copy_input = None;
            return;
        };
        if end <= start || self.last_auto_copy_input == Some((start, end)) {
            return;
        }
        let text = self.input_selection_clipboard_text(start, end);
        self.last_auto_copy_input = Some((start, end));
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn maybe_auto_copy_output(&mut self, cx: &mut Context<Self>) {
        if !self.settings.auto_copy_selection {
            self.last_auto_copy_output = None;
            return;
        }
        let selection = self
            .editor
            .has_selection()
            .then(|| self.editor.selection_bounds());
        if selection == self.last_auto_copy_output {
            return;
        }
        self.last_auto_copy_output = selection;
        if selection.is_none() {
            return;
        }
        if let Some(text) = self
            .session
            .doc
            .as_ref()
            .and_then(|doc| self.editor.selected_text(doc))
        {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn export_html(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        match crate::export::write_html_report_for(&self.session, None, &self.settings.language) {
            Ok(path) => {
                let open_error = crate::export::open_in_browser(&path).err();
                let path_text = path.display().to_string();
                self.toast = Some(match open_error {
                    Some(err) => self.trf(
                        "已生成对照 HTML（打开浏览器失败：%{err}）：%{path}",
                        &[("err", &err.to_string()), ("path", &path_text)],
                    ),
                    None => self.trf(
                        "已生成对照 HTML 并在浏览器打开：%{path}",
                        &[("path", &path_text)],
                    ),
                });
            }
            Err(err) => {
                self.toast =
                    Some(self.trf("生成对照 HTML 失败：%{err}", &[("err", &err.to_string())]))
            }
        }
        cx.notify();
    }

    fn apply_editor_result(&mut self, result: Result<bool, EditorError>, cx: &mut Context<Self>) {
        match result {
            Ok(true) => self.after_editor_change(cx),
            Ok(false) => {
                self.sync_cursor_to_output_row();
                self.scroll_output_to_row(self.editor.cursor.row);
                self.maybe_auto_copy_output(cx);
                cx.notify();
            }
            Err(EditorError::ReadOnly) => {
                self.toast = Some(self.tr("冲突占位行只读，请先采用 A/B/C"));
                cx.notify();
            }
        }
    }

    fn output_tab(&mut self, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let width = self.settings.tab_size.max(1) as usize;
        let text = if self.settings.replace_tabs {
            let line = self
                .session
                .doc
                .as_ref()
                .and_then(|doc| self.editor.current_row_text(doc))
                .unwrap_or_default();
            let col = clamp_col(&line, self.editor.cursor.col);
            let used = visual_column(&line[..col], width);
            " ".repeat(width - used % width)
        } else {
            "\t".to_owned()
        };
        let result = match self.session.doc.as_mut() {
            Some(doc) => self.editor.insert_text(doc, &text),
            None => return,
        };
        self.apply_editor_result(result, cx);
    }

    fn on_output_key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt || key == "escape" {
            return;
        }
        let extend = modifiers.shift;
        let key_char = event.keystroke.key_char.clone();
        let Some(doc) = self.session.doc.as_mut() else {
            return;
        };
        let result = match key {
            "enter" => {
                let indent = if self.settings.auto_indentation {
                    let text = self.editor.current_row_text(doc).unwrap_or_default();
                    let col = clamp_col(&text, self.editor.cursor.col);
                    text[..col]
                        .chars()
                        .take_while(|ch| *ch == ' ' || *ch == '\t')
                        .collect::<String>()
                } else {
                    String::new()
                };
                self.editor.insert_newline_with_indent(doc, &indent)
            }
            "backspace" => self.editor.backspace(doc),
            "delete" => self.editor.delete(doc),
            "left" => {
                self.editor.move_left(doc, extend);
                Ok(false)
            }
            "right" => {
                self.editor.move_right(doc, extend);
                Ok(false)
            }
            "up" => {
                self.editor.move_vertical(doc, false, extend);
                Ok(false)
            }
            "down" => {
                self.editor.move_vertical(doc, true, extend);
                Ok(false)
            }
            "home" => {
                self.editor.move_home(doc, extend);
                Ok(false)
            }
            "end" => {
                self.editor.move_end(doc, extend);
                Ok(false)
            }
            "tab" => {
                let text = if self.settings.replace_tabs {
                    let width = self.settings.tab_size.max(1) as usize;
                    let line = self.editor.current_row_text(doc).unwrap_or_default();
                    let col = clamp_col(&line, self.editor.cursor.col);
                    let used = visual_column(&line[..col], width);
                    " ".repeat(width - used % width)
                } else {
                    "\t".to_owned()
                };
                self.editor.insert_text(doc, &text)
            }
            _ => {
                if let Some(ch) = key_char.as_deref() {
                    if ch.chars().any(|c| !c.is_control()) {
                        self.editor.insert_text(doc, ch)
                    } else {
                        Ok(false)
                    }
                } else if key.chars().count() == 1
                    && !key.chars().next().is_some_and(char::is_control)
                {
                    let text = if modifiers.shift {
                        key.to_ascii_uppercase()
                    } else {
                        key.to_owned()
                    };
                    self.editor.insert_text(doc, &text)
                } else {
                    Ok(false)
                }
            }
        };
        self.apply_editor_result(result, cx);
    }

    fn output_select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        self.output_focus.focus(window, cx);
        if let Some(doc) = self.session.doc.as_ref() {
            self.editor.select_all(doc);
        }
        self.maybe_auto_copy_output(cx);
        cx.notify();
    }

    fn output_copy(&mut self, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let Some(doc) = self.session.doc.as_ref() else {
            return;
        };
        let text = self
            .editor
            .selected_text(doc)
            .or_else(|| self.editor.current_row_text(doc));
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.toast = Some(self.tr("已复制输出文本"));
            cx.notify();
        }
    }

    fn output_cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let text = self
            .session
            .doc
            .as_ref()
            .and_then(|doc| self.editor.selected_text(doc));
        let Some(text) = text else {
            self.toast = Some(self.tr("请先选择要剪切的文本"));
            cx.notify();
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.output_focus.focus(window, cx);
        let result = match self.session.doc.as_mut() {
            Some(doc) => self.editor.delete_selection(doc),
            None => return,
        };
        self.apply_editor_result(result, cx);
    }

    fn output_paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            self.toast = Some(self.tr("剪贴板没有可粘贴的文本"));
            cx.notify();
            return;
        };
        self.output_focus.focus(window, cx);
        let result = match self.session.doc.as_mut() {
            Some(doc) => self.editor.insert_text(doc, &text),
            None => return,
        };
        self.apply_editor_result(result, cx);
    }

    fn output_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        self.output_focus.focus(window, cx);
        let changed = match self.session.doc.as_mut() {
            Some(doc) => self.editor.undo(doc),
            None => false,
        };
        if changed {
            self.after_editor_change(cx);
        } else {
            cx.notify();
        }
    }

    fn output_redo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        self.output_focus.focus(window, cx);
        let changed = match self.session.doc.as_mut() {
            Some(doc) => self.editor.redo(doc),
            None => false,
        };
        if changed {
            self.after_editor_change(cx);
        } else {
            cx.notify();
        }
    }

    fn output_insert_line_below(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        self.output_focus.focus(window, cx);
        let result = match self.session.doc.as_mut() {
            Some(doc) => self.editor.insert_line_below(doc),
            None => return,
        };
        self.apply_editor_result(result, cx);
    }

    fn output_delete_current_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open() || !self.is_merge() {
            return;
        }
        self.output_focus.focus(window, cx);
        let result = match self.session.doc.as_mut() {
            Some(doc) => self.editor.delete_current_line(doc),
            None => return,
        };
        self.apply_editor_result(result, cx);
    }

    fn on_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_pending_advance();
        if self.picker.is_some() {
            self.picker = None;
            cx.notify();
            return;
        }
        if self.open_modal.is_some() {
            self.open_modal = None;
            cx.notify();
        } else if self.modal.is_some() {
            self.modal = None;
            cx.notify();
        } else if self.find_open {
            self.close_find(window, cx);
        } else if self.output_focus.is_focused(window) {
            self.editor.collapse_selection();
            self.focus.focus(window, cx);
            cx.notify();
        }
    }

    fn copy_current_line(&mut self, cx: &mut Context<Self>) {
        let text = {
            let Some(model) = &self.output_model else {
                return;
            };
            let Some(row_idx) = self.current_output_row else {
                self.toast = Some(self.tr("请先在输出窗格选择一行"));
                cx.notify();
                return;
            };
            model.rows.get(row_idx).map(|row| row.text.clone())
        };
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.toast = Some(self.tr("已复制当前输出行"));
            cx.notify();
        }
    }

    // ---- saving & closing ----

    fn write_output_to(&mut self, path: &Path, cx: &mut Context<Self>) -> bool {
        let result =
            crate::engine::write_output(path, &self.session, self.settings.create_backup_files);
        match result {
            Ok(()) => {
                self.session.output = Some(path.to_path_buf());
                self.settings.remember_output(path);
                self.settings.save();
                self.saved_ok.set(true);
                self.toast =
                    Some(self.trf("已保存到 %{path}", &[("path", &path.display().to_string())]));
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
        if !self.is_merge()
            || self.capturing_shortcut.is_some()
            || matches!(self.modal, Some(Modal::Settings))
        {
            return;
        }
        match self.session.output.clone() {
            Some(path) => self.save_to(path, close_after, cx),
            None => self.save_as_with(close_after, cx),
        }
    }

    fn save_as_with(&mut self, close_after: bool, cx: &mut Context<Self>) {
        if !self.is_merge()
            || self.capturing_shortcut.is_some()
            || matches!(self.modal, Some(Modal::Settings))
        {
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

    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let viewport = window.viewport_size();
        let width = viewport.width.as_f32();
        let height = viewport.height.as_f32();
        if width >= 800.0 && height >= 500.0 {
            self.settings.window_width = width;
            self.settings.window_height = height;
            self.settings.save();
        }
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
        style::choice_button(
            Button::new(id.to_owned())
                .small()
                .ghost()
                .label(label.to_owned()),
            selected,
        )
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
        style::choice_button(
            Button::new(id.to_owned())
                .small()
                .ghost()
                .label(label.to_owned()),
            selected,
        )
        .on_click(move |_, window, cx| {
            entity.update(cx, |app, cx| {
                app.set_output_line_ending(choice, window, cx);
                cx.notify();
            });
        })
    }

    /// Language picker popover: auto detection, plain text, or a searchable
    /// list of languages for one input pane / the merge output.
    fn render_language_picker(&self, target: LanguageTarget, cx: &mut Context<Self>) -> Popover {
        let picker_value = match target {
            LanguageTarget::Input(side) => Picker::LanguageInput(side),
            LanguageTarget::Output => Picker::LanguageOutput,
        };
        let is_open = self.picker == Some(picker_value);
        let override_choice = match target {
            LanguageTarget::Input(side) => self
                .session
                .language_overrides
                .get(side)
                .and_then(|choice| choice.clone()),
            LanguageTarget::Output => self.session.output_language_override.clone(),
        };
        let detected = match target {
            LanguageTarget::Input(side) => self.session.input_detected_language(side),
            LanguageTarget::Output => self.session.output_detected_language(),
        };
        let tooltip = match override_choice.as_deref() {
            Some(choice) if choice.eq_ignore_ascii_case(syntax::PLAIN_LANGUAGE) => {
                self.tr("语法: 纯文本")
            }
            Some(choice) => self.trf("语法: %{name}", &[("name", choice)]),
            None => match detected.as_deref() {
                Some(name) => self.trf("语法: 自动 (%{name})", &[("name", name)]),
                None => self.tr("语法: 自动 (纯文本)"),
            },
        };
        let (trigger_id, popover_id, id_prefix) = match target {
            LanguageTarget::Input(side) => (
                format!("pane-language-{side}"),
                format!("language-picker-{side}"),
                format!("pane-language-{side}"),
            ),
            LanguageTarget::Output => (
                "output-language-btn".to_owned(),
                "language-picker-output".to_owned(),
                "output-language".to_owned(),
            ),
        };
        let fg = cx.theme().foreground;
        let selected_fg = cx.theme().primary_foreground;
        let muted = cx.theme().muted_foreground;
        let dark = cx.theme().is_dark();
        let (active_glyph, active_label) = match override_choice.as_deref() {
            Some(choice) if choice.eq_ignore_ascii_case(syntax::PLAIN_LANGUAGE) => {
                (language_icon::for_plain(), self.tr("纯文本"))
            }
            Some(choice) => (language_icon::for_language(choice), choice.to_owned()),
            None => match detected.as_deref() {
                Some(name) => (language_icon::for_language(name), name.to_owned()),
                None => (language_icon::for_unknown(), self.tr("纯文本")),
            },
        };
        let trigger = Button::new(trigger_id)
            .small()
            .ghost()
            .h(px(22.))
            .px_1()
            .flex_none()
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .child(language_icon::render(
                        active_glyph,
                        false,
                        dark,
                        selected_fg,
                        muted,
                    ))
                    .child(
                        div()
                            .max_w(px(48.))
                            .truncate()
                            .text_xs()
                            .text_color(fg)
                            .child(active_label),
                    ),
            )
            .accessibility_label(tooltip.clone())
            .tooltip(tooltip);
        let entity = cx.entity();
        let open_entity = entity.clone();
        let filter_entity = self.language_filter_input.clone();
        let open_filter_entity = filter_entity.clone();
        let query = filter_entity.read(cx).value().to_string();
        let auto_label = match detected.as_deref() {
            Some(name) => self.trf("自动检测（%{name}）", &[("name", name)]),
            None => self.tr("自动检测"),
        };
        let plain_label = self.tr("纯文本");
        let empty_label = self.tr("未找到匹配的语言");
        let auto_id = format!("{id_prefix}-auto");
        let plain_id = format!("{id_prefix}-plain");
        let list_id = format!("{id_prefix}-list");

        Popover::new(popover_id)
            .open(is_open)
            .on_open_change(move |&now_open, window, cx: &mut App| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(picker_value);
                        app.toast = None;
                        let input = open_filter_entity.clone();
                        input.update(cx, |state, cx| state.set_value("", window, cx));
                        cx.notify();
                    } else if app.picker == Some(picker_value) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                        cx.notify();
                    }
                });
            })
            .trigger(trigger)
            .content(move |_state, _window, cx| {
                let mut menu = v_flex().w(px(250.)).gap_1().child(
                    Input::new(&filter_entity).w_full().prefix(style::icon(
                        style::icons::SEARCH,
                        muted,
                        14.,
                    )),
                );
                let is_auto = override_choice.is_none();
                let is_plain = override_choice
                    .as_deref()
                    .is_some_and(|choice| choice.eq_ignore_ascii_case(syntax::PLAIN_LANGUAGE));
                let auto_entity = entity.clone();
                menu = menu.child(
                    language_option_button(
                        auto_id.clone(),
                        auto_label.clone(),
                        language_icon::for_auto(),
                        LanguageOptionColors {
                            selected: is_auto,
                            dark,
                            fg,
                            selected_fg,
                            muted,
                        },
                    )
                    .on_click(move |_, window, cx| {
                        auto_entity.update(cx, |app, cx| {
                            match target {
                                LanguageTarget::Input(side) => {
                                    app.session.set_input_language_override(side, None)
                                }
                                LanguageTarget::Output => {
                                    app.session.set_output_language_override(None)
                                }
                            }
                            app.picker = None;
                            app.focus.focus(window, cx);
                            app.refresh_syntax_async(cx);
                            cx.notify();
                        });
                    }),
                );
                let plain_entity = entity.clone();
                menu = menu.child(
                    language_option_button(
                        plain_id.clone(),
                        plain_label.clone(),
                        language_icon::for_plain(),
                        LanguageOptionColors {
                            selected: is_plain,
                            dark,
                            fg,
                            selected_fg,
                            muted,
                        },
                    )
                    .on_click(move |_, window, cx| {
                        plain_entity.update(cx, |app, cx| {
                            let choice = Some(syntax::PLAIN_LANGUAGE.to_owned());
                            match target {
                                LanguageTarget::Input(side) => {
                                    app.session.set_input_language_override(side, choice)
                                }
                                LanguageTarget::Output => {
                                    app.session.set_output_language_override(choice)
                                }
                            }
                            app.picker = None;
                            app.focus.focus(window, cx);
                            app.refresh_syntax_async(cx);
                            cx.notify();
                        });
                    }),
                );
                menu = menu.child(div().h(px(1.)).w_full().bg(cx.theme().border));
                let mut list = v_flex().gap_1();
                let mut matches = 0usize;
                for info in syntax::supported_languages()
                    .iter()
                    .filter(|info| syntax::language_matches(info, &query))
                {
                    matches += 1;
                    let selected = override_choice
                        .as_deref()
                        .is_some_and(|choice| choice.eq_ignore_ascii_case(&info.name));
                    let item_entity = entity.clone();
                    let language = info.name.clone();
                    let glyph = language_icon::for_language(&language);
                    let item_id = format!("{id_prefix}-option-{}", language_slug(&language));
                    list = list.child(
                        language_option_button(
                            item_id,
                            language.clone(),
                            glyph,
                            LanguageOptionColors {
                                selected,
                                dark,
                                fg,
                                selected_fg,
                                muted,
                            },
                        )
                        .on_click(move |_, window, cx| {
                            let language = language.clone();
                            item_entity.update(cx, |app, cx| {
                                match target {
                                    LanguageTarget::Input(side) => app
                                        .session
                                        .set_input_language_override(side, Some(language)),
                                    LanguageTarget::Output => {
                                        app.session.set_output_language_override(Some(language))
                                    }
                                }
                                app.picker = None;
                                app.focus.focus(window, cx);
                                app.refresh_syntax_async(cx);
                                cx.notify();
                            });
                        }),
                    );
                }
                if matches == 0 {
                    list = list.child(
                        div()
                            .px_2()
                            .py_3()
                            .text_xs()
                            .text_color(muted)
                            .child(empty_label.clone()),
                    );
                }
                menu.child(
                    div()
                        .id(list_id.clone())
                        .max_h(px(240.))
                        .overflow_y_scroll()
                        .child(list),
                )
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
        let manual_label = self.tr("手动");
        let auto_label = self.tr("自动");
        let trigger_label = match current {
            Some((encoding, manual)) => format!(
                "{}·{}",
                encoding.label(),
                if manual { manual_label } else { auto_label }
            ),
            None => "—".to_owned(),
        };
        let input_heading = self.tr("输入编码（重新解码当前文件）");
        let auto_detect = self.tr("自动检测");
        let apply_label = self.tr("应用");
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
                    .h(px(24.))
                    .label(trigger_label)
                    .dropdown_caret(true),
            )
            .content(move |_state, _window, cx| {
                let mut menu = v_flex()
                    .w(px(230.))
                    .gap_1()
                    .child(div().text_xs().font_medium().child(input_heading.clone()));
                let manual = current.map(|(_, manual)| manual).unwrap_or(false);
                let current_encoding = current.map(|(encoding, _)| encoding);
                let auto_entity = entity.clone();
                menu = menu.child(
                    style::choice_button(
                        Button::new(format!("pane-encoding-auto-{side}"))
                            .small()
                            .ghost()
                            .label(auto_detect.clone()),
                        !manual,
                    )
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
                        style::choice_button(
                            Button::new(encoding_label_id(
                                &format!("pane-encoding-{side}-"),
                                label,
                            ))
                            .small()
                            .ghost()
                            .label(label),
                            selected,
                        )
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
                                    .label(apply_label.clone())
                                    .on_click(move |_, window, cx| {
                                        let raw = input_for_click.read(cx).value().to_string();
                                        apply_entity.update(cx, |app, cx| {
                                            let Some(encoding) = TextEncoding::from_label(&raw)
                                            else {
                                                app.toast = Some(app.trf(
                                                    "无法识别的编码标签：%{raw}",
                                                    &[("raw", &raw)],
                                                ));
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
        let trigger_label = self.session.output_settings.encoding.label().to_owned();
        let heading = self.tr("输出编码");
        let auto_label = self.tr("自动（沿用 A）");
        let from_labels = [self.tr("来自 A"), self.tr("来自 B"), self.tr("来自 C")];
        let apply_label = self.tr("应用");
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
                    .h(px(24.))
                    .label(trigger_label)
                    .dropdown_caret(true)
                    .tooltip(heading.clone()),
            )
            .content(move |_state, _window, cx| {
                let mut menu = v_flex()
                    .w(px(240.))
                    .gap_1()
                    .child(div().text_xs().font_medium().child(heading.clone()));
                menu = menu.child(Self::output_encoding_choice_button(
                    entity.clone(),
                    "output-encoding-auto",
                    &auto_label,
                    OutputEncodingChoice::Auto,
                    choice == OutputEncodingChoice::Auto,
                ));
                for (idx, name) in from_labels.iter().enumerate() {
                    if idx >= input_count {
                        continue;
                    }
                    let id = format!("output-encoding-{}", ["a", "b", "c"][idx]);
                    menu = menu.child(Self::output_encoding_choice_button(
                        entity.clone(),
                        &id,
                        name.as_str(),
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
                                    .label(apply_label.clone())
                                    .on_click(move |_, window, cx| {
                                        let raw = input_for_click.read(cx).value().to_string();
                                        apply_entity.update(cx, |app, cx| {
                                            let Some(encoding) = TextEncoding::from_label(&raw)
                                            else {
                                                app.toast = Some(app.trf(
                                                    "无法识别的编码标签：%{raw}",
                                                    &[("raw", &raw)],
                                                ));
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
        let auto_word = self.tr("自动");
        let trigger_label = match choice {
            LineEndingChoice::Auto => format!(
                "{auto_word}({})",
                self.session.output_settings.line_ending.label()
            ),
            explicit => explicit.label().to_owned(),
        };
        let heading = self.tr("输出行尾");
        let auto_by_input = self.tr("自动（按输入）");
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
                    .h(px(24.))
                    .label(trigger_label)
                    .dropdown_caret(true)
                    .tooltip(heading.clone()),
            )
            .content(move |_state, _window, _cx| {
                let mut menu = v_flex()
                    .w(px(180.))
                    .gap_1()
                    .child(div().text_xs().font_medium().child(heading.clone()));
                for (label, id, target) in [
                    (
                        auto_by_input.as_str(),
                        "output-le-auto",
                        LineEndingChoice::Auto,
                    ),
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

    fn mode_badge(&self) -> &'static str {
        if self.session.is_binary {
            "BIN"
        } else if self.is_merge() {
            "MERGE"
        } else {
            "DIFF"
        }
    }

    fn theme_label(&self) -> String {
        match self.settings.theme {
            ThemePref::System => self.tr("主题: 系统"),
            ThemePref::Light => self.tr("主题: 亮"),
            ThemePref::Dark => self.tr("主题: 暗"),
        }
    }

    fn render_title_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mode_badge = self.mode_badge();
        let subtitle = if self.is_merge() {
            if let Some(output) = &self.session.output {
                output.display().to_string()
            } else {
                self.tr("输出未保存")
            }
        } else if self.session.inputs.is_empty() {
            self.tr("未打开文件")
        } else {
            self.session.pane_labels().join(" ↔ ")
        };
        let dirty = self.is_merge() && !self.saved_ok.get();
        let theme_icon = match self.settings.theme {
            ThemePref::System => style::icons::THEME_SYSTEM,
            ThemePref::Light => style::icons::THEME_LIGHT,
            ThemePref::Dark => style::icons::THEME_DARK,
        };
        let theme_tooltip = self.theme_label();
        let settings_tooltip = format!("{} (Ctrl+,)", self.tr("设置…"));
        TitleBar::new()
            .h(px(style::TITLE_BAR_HEIGHT))
            .bg(cx.theme().background)
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .size_full()
                    .px_3()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .size(px(24.))
                            .rounded_md()
                            .bg(style::tint(cx.theme().primary, 0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::brand_mark(16., cx.theme().primary)),
                    )
                    .child(div().text_sm().font_medium().child("rdiff"))
                    .child(style::pill(
                        mode_badge,
                        cx.theme().primary,
                        style::tint(cx.theme().primary, 0.12),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle),
                    )
                    .when(dirty, |this| {
                        this.child(
                            h_flex()
                                .h(px(20.))
                                .px_2()
                                .rounded_full()
                                .gap_1()
                                .items_center()
                                .bg(style::tint(cx.theme().warning, 0.14))
                                .text_color(cx.theme().warning)
                                .text_xs()
                                .child(div().size(px(6.)).rounded_full().bg(cx.theme().warning))
                                .child(self.tr("未保存")),
                        )
                    })
                    .child(
                        // TitleBar puts a WindowControlArea::Drag hitbox behind its children;
                        // occluding this group keeps Windows caption hit-testing from
                        // swallowing clicks on the two action buttons.
                        h_flex()
                            .id("titlebar-actions")
                            .occlude()
                            .gap_2()
                            .items_center()
                            .child(
                                style::icon_button("theme-btn", theme_icon, theme_tooltip)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.toggle_theme(window, cx)
                                    })),
                            )
                            .child(
                                style::icon_button(
                                    "settings-btn",
                                    style::icons::SETTINGS,
                                    settings_tooltip,
                                )
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.open_settings(window, cx)
                                    }),
                                ),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn key_hint(&self, action_id: &str) -> String {
        display_keystroke(&crate::shortcuts::effective_keystroke(
            action_id,
            &self.settings.shortcuts,
        ))
    }

    fn render_delta_menu(&self, cx: &mut Context<Self>) -> Popover {
        let is_open = self.picker == Some(Picker::DeltaMenu);
        let has_diff_rows = !self.view_state.delta_blocks.is_empty();
        let total = self.view_state.delta_blocks.len();
        let current = self
            .view_state
            .delta_blocks
            .iter()
            .filter(|block| block.start <= self.current_row)
            .count();
        let delta_label = format!("{current}/{total}");
        let delta_tooltip = self.tr("差异跳转与颜色图例");
        let first_label = self.tr("首个差异");
        let current_label = self.tr("当前差异");
        let last_label = self.tr("末个差异");
        let first_key = self.key_hint("first_delta");
        let current_key = self.key_hint("current_delta");
        let last_key = self.key_hint("last_delta");
        let legend_title = self.tr("差异颜色");
        let legend_added = self.tr("新增");
        let legend_removed = self.tr("减少");
        let legend_modified = self.tr("更改");
        let legend_moved = self.tr("移动");
        let legend_whitespace = self.tr("空白差异");
        let legend_conflict = self.tr("未解决冲突");
        let legend_inline = self.tr("行内变化：强背景 + 下划线");
        let legend_marker = self.tr("竖线：纯插入/删除位置");
        let legend_priority = self.tr("冲突色优先于行类型色");
        let legend_pair = self.tr("移动块配对行同步高亮，概览条显示连线");
        let entity = cx.entity();
        let open_entity = entity.clone();
        let first_entity = entity.clone();
        let current_entity = entity.clone();
        let last_entity = entity.clone();
        Popover::new("delta-menu-popover")
            .open(is_open)
            .anchor(Anchor::TopRight)
            .on_open_change(move |&now_open, window, cx| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(Picker::DeltaMenu);
                        app.toast = None;
                    } else if app.picker == Some(Picker::DeltaMenu) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                    }
                    cx.notify();
                });
            })
            .trigger(
                Button::new("delta-menu-btn")
                    .small()
                    .ghost()
                    .h(px(28.))
                    .label(delta_label)
                    .dropdown_caret(true)
                    .tooltip(delta_tooltip),
            )
            .content(move |_state, _window, cx| {
                let fg = cx.theme().foreground;
                let muted = cx.theme().muted_foreground;
                let first_row = style::menu_item(
                    fg,
                    muted,
                    "first-delta-btn",
                    style::icons::PREV_DELTA,
                    first_label.clone(),
                    Some(first_key.clone().into()),
                    !has_diff_rows,
                );
                let first_row = if has_diff_rows {
                    let entity = first_entity.clone();
                    first_row.on_click(move |_, window, cx| {
                        entity.update(cx, |app, cx| {
                            app.picker = None;
                            app.focus.focus(window, cx);
                            app.jump_first_delta(cx);
                            cx.notify();
                        });
                    })
                } else {
                    first_row
                };
                let click_entity = current_entity.clone();
                let current_row = style::menu_item(
                    fg,
                    muted,
                    "current-delta-btn",
                    style::icons::CURRENT_DELTA,
                    current_label.clone(),
                    Some(current_key.clone().into()),
                    false,
                )
                .on_click(move |_, window, cx| {
                    click_entity.update(cx, |app, cx| {
                        app.picker = None;
                        app.focus.focus(window, cx);
                        app.jump_current_delta(cx);
                        cx.notify();
                    });
                });
                let last_row = style::menu_item(
                    fg,
                    muted,
                    "last-delta-btn",
                    style::icons::NEXT_DELTA,
                    last_label.clone(),
                    Some(last_key.clone().into()),
                    !has_diff_rows,
                );
                let last_row = if has_diff_rows {
                    let entity = last_entity.clone();
                    last_row.on_click(move |_, window, cx| {
                        entity.update(cx, |app, cx| {
                            app.picker = None;
                            app.focus.focus(window, cx);
                            app.jump_last_delta(cx);
                            cx.notify();
                        });
                    })
                } else {
                    last_row
                };
                let dark = cx.theme().mode.is_dark();
                let kinds = crate::ui::paint::DiffKindPalette::for_mode(dark);
                let fine = crate::ui::paint::FineHighlightPalette::for_mode(dark).modified;
                let danger = cx.theme().danger;
                let chip = |label: String, tint: crate::ui::paint::DiffKindTint| {
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            div()
                                .size(px(10.))
                                .rounded(px(2.))
                                .bg(tint.bg)
                                .border_1()
                                .border_color(tint.accent),
                        )
                        .child(div().text_xs().text_color(muted).child(label))
                        .into_any_element()
                };
                let legend = v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(legend_title.clone()),
                    )
                    .child(h_flex().flex_wrap().gap_x_2().gap_y_1().children([
                        chip(legend_added.clone(), kinds.added),
                        chip(legend_removed.clone(), kinds.removed),
                        chip(legend_modified.clone(), kinds.modified),
                        chip(legend_moved.clone(), kinds.moved),
                        chip(legend_whitespace.clone(), kinds.whitespace),
                        chip(
                            legend_conflict.clone(),
                            crate::ui::paint::DiffKindTint {
                                accent: danger,
                                bg: style::tint(danger, 0.16),
                            },
                        ),
                    ]))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .px_1()
                                    .rounded(px(2.))
                                    .bg(fine.bg)
                                    .border_b_2()
                                    .border_color(fine.underline)
                                    .child(div().text_xs().text_color(fine.fg).child("abc")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(legend_inline.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .w(px(2.))
                                    .h(px(12.))
                                    .rounded(px(1.))
                                    .bg(fine.underline),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(legend_marker.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().w(px(8.)).h(px(8.)).rounded(px(4.)).bg(danger))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(legend_priority.clone()),
                            ),
                    )
                    .child(div().text_xs().text_color(muted).child(legend_pair.clone()));
                v_flex()
                    .w(px(248.))
                    .gap_1()
                    .child(first_row)
                    .child(current_row)
                    .child(last_row)
                    .child(div().h(px(1.)).my(px(2.)).bg(cx.theme().border))
                    .child(legend)
            })
    }

    fn set_view_mode(&mut self, mode: DiffDisplayMode, cx: &mut Context<Self>) {
        if self.view_mode == mode {
            return;
        }
        self.view_mode = mode;
        self.settings.show_only_differences = mode == DiffDisplayMode::ChangesOnly;
        self.settings.save();
        self.rebuild_view_state(cx);
    }

    fn adjust_context_lines(&mut self, delta: i8, cx: &mut Context<Self>) {
        let next = (i16::from(self.context_lines) + i16::from(delta))
            .clamp(0, MAX_CONTEXT_LINES as i16) as u8;
        if next == self.context_lines {
            return;
        }
        self.context_lines = next;
        self.settings.context_lines = next;
        self.settings.save();
        self.rebuild_view_state(cx);
    }

    fn toggle_ignore_minor(&mut self, cx: &mut Context<Self>) {
        self.ignore_minor = !self.ignore_minor;
        self.settings.ignore_minor_differences = self.ignore_minor;
        self.settings.save();
        self.rebuild_view_state(cx);
    }

    fn set_fine_diff_mode(&mut self, mode: FineDiffMode, cx: &mut Context<Self>) {
        if self.settings.fine_diff_mode == mode {
            return;
        }
        self.settings.fine_diff_mode = mode;
        self.settings.save();
        cx.notify();
    }

    fn toggle_minor_differences_blue(&mut self, cx: &mut Context<Self>) {
        self.settings.minor_differences_blue = !self.settings.minor_differences_blue;
        self.settings.save();
        cx.notify();
    }

    fn toggle_smart_line_pairing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        next.smart_line_pairing = !next.smart_line_pairing;
        self.request(
            PendingAction::ApplyDiffOptions {
                settings: Box::new(next),
            },
            window,
            cx,
        );
    }

    fn expand_gap(&mut self, gap: std::ops::Range<usize>, cx: &mut Context<Self>) {
        if !self.expanded_gaps.iter().any(|existing| existing == &gap) {
            self.expanded_gaps.push(gap);
        }
        self.rebuild_view_state(cx);
    }

    fn collapse_gap(&mut self, gap: std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.expanded_gaps.retain(|existing| existing != &gap);
        self.rebuild_view_state(cx);
    }

    fn rebuild_view_state(&mut self, cx: &mut Context<Self>) {
        if self.view_mode == DiffDisplayMode::All {
            self.expanded_gaps.clear();
        } else {
            let row_count = self.model.rows.len();
            self.expanded_gaps
                .retain(|gap| gap.start < gap.end && gap.end <= row_count);
        }
        self.view_state = Rc::new(RowViewState::build_with_expanded(
            &self.model,
            self.view_mode,
            usize::from(self.context_lines),
            self.ignore_minor,
            &self.expanded_gaps,
        ));
        self.selection = None;
        self.selection_anchor = None;
        self.text_selection = None;
        self.input_drag = None;
        if self.view_state.visible_rows.is_empty() {
            self.current_row = 0;
            self.input_scroll_y = 0.0;
            self.first_row = 0;
            let _ = self.refresh_input_metrics();
            if !self.find_pattern.is_empty() {
                self.refresh_find_hits();
            }
            cx.notify();
            return;
        }
        if let Some(row) = self.visible_target_for_row(self.current_row) {
            self.current_row = row;
        }
        let metrics = self.refresh_input_metrics();
        let viewport = self.input_viewport_height();
        if let Some(display_row) = self.view_state.display_of(self.current_row) {
            self.input_scroll_y =
                metrics.scroll_to_show(self.input_scroll_y, viewport, display_row);
        }
        self.input_scroll_y = metrics.clamp_scroll(self.input_scroll_y, viewport);
        self.first_row = metrics.row_at_y(self.input_scroll_y).unwrap_or(0);
        if !self.find_pattern.is_empty() {
            self.refresh_find_hits();
        }
        cx.notify();
    }

    fn render_view_menu(&mut self, cx: &mut Context<Self>) -> Popover {
        let is_open = self.picker == Some(Picker::ViewMenu);
        let view_tooltip = self.tr("视图");
        let range_label = self.tr("显示范围");
        let all_label = self.tr("全部内容");
        let changes_label = self.tr("仅差异");
        let context_label = self.tr("上下文行数");
        let context_hint = self.tr("仅差异模式生效");
        let minor_label = self.tr("忽略次要差异");
        let fine_label = self.tr("行内差异");
        let fine_chars = self.tr("字符");
        let fine_words = self.tr("词");
        let fine_off = self.tr("无");
        let minor_blue_label = self.tr("次要差异蓝色显示");
        let smart_label = self.tr("智能行配对");
        let minus_tooltip = self.tr("减少上下文行数");
        let plus_tooltip = self.tr("增加上下文行数");
        let context_value = self.trf("%{count} 行", &[("count", &self.context_lines.to_string())]);
        let view_mode = self.view_mode;
        let ignore_minor = self.ignore_minor;
        let context_lines = self.context_lines;
        let fine_mode = self.settings.fine_diff_mode;
        let minor_blue = self.settings.minor_differences_blue;
        let smart_pairing = self.settings.smart_line_pairing;
        let hidden_gap_rows: Vec<(std::ops::Range<usize>, String)> =
            if self.view_mode == DiffDisplayMode::ChangesOnly {
                self.view_state
                    .hidden_gaps
                    .iter()
                    .map(|gap| {
                        (
                            gap.clone(),
                            self.trf(
                                "第 %{start}–%{end} 行未显示",
                                &[
                                    ("start", &(gap.start + 1).to_string()),
                                    ("end", &gap.end.to_string()),
                                ],
                            ),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let expanded_gap_rows: Vec<(std::ops::Range<usize>, String)> =
            if self.view_mode == DiffDisplayMode::ChangesOnly {
                self.expanded_gaps
                    .iter()
                    .map(|gap| {
                        (
                            gap.clone(),
                            self.trf(
                                "已展开第 %{start}–%{end} 行",
                                &[
                                    ("start", &(gap.start + 1).to_string()),
                                    ("end", &gap.end.to_string()),
                                ],
                            ),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let hidden_gap_title = self.tr("未显示的区间");
        let expanded_gap_title = self.tr("已展开的区间");
        let expand_label = self.tr("展开");
        let collapse_label = self.tr("收起");
        let entity = cx.entity();
        let open_entity = entity.clone();
        Popover::new("view-menu-popover")
            .open(is_open)
            .anchor(Anchor::TopRight)
            .on_open_change(move |&now_open, window, cx| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(Picker::ViewMenu);
                        app.toast = None;
                    } else if app.picker == Some(Picker::ViewMenu) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                    }
                    cx.notify();
                });
            })
            .trigger(style::choice_button(
                style::icon_button("view-menu-btn", style::icons::VIEW, view_tooltip),
                view_mode == DiffDisplayMode::ChangesOnly || ignore_minor,
            ))
            .content(move |_state, _window, cx| {
                let fg = cx.theme().foreground;
                let muted = cx.theme().muted_foreground;
                let fine_chars_entity = entity.clone();
                let fine_words_entity = entity.clone();
                let fine_off_entity = entity.clone();
                let minor_blue_entity = entity.clone();
                let smart_entity = entity.clone();
                let all_entity = entity.clone();
                let changes_entity = entity.clone();
                let minus_entity = entity.clone();
                let plus_entity = entity.clone();
                let minor_entity = entity.clone();
                let all_btn = style::choice_button(
                    Button::new("view-mode-all-btn")
                        .small()
                        .ghost()
                        .h(px(28.))
                        .label(all_label.clone()),
                    view_mode == DiffDisplayMode::All,
                )
                .on_click(move |_, _, cx| {
                    all_entity.update(cx, |app, cx| app.set_view_mode(DiffDisplayMode::All, cx))
                });
                let changes_btn = style::choice_button(
                    Button::new("view-mode-changes-btn")
                        .small()
                        .ghost()
                        .h(px(28.))
                        .label(changes_label.clone()),
                    view_mode == DiffDisplayMode::ChangesOnly,
                )
                .on_click(move |_, _, cx| {
                    changes_entity.update(cx, |app, cx| {
                        app.set_view_mode(DiffDisplayMode::ChangesOnly, cx)
                    })
                });
                let minus = style::icon_button(
                    "view-context-minus-btn",
                    style::icons::MINUS,
                    minus_tooltip.clone(),
                )
                .disabled(context_lines == 0)
                .on_click(move |_, _, cx| {
                    minus_entity.update(cx, |app, cx| app.adjust_context_lines(-1, cx))
                });
                let plus = style::icon_button(
                    "view-context-plus-btn",
                    style::icons::PLUS,
                    plus_tooltip.clone(),
                )
                .disabled(context_lines >= MAX_CONTEXT_LINES as u8)
                .on_click(move |_, _, cx| {
                    plus_entity.update(cx, |app, cx| app.adjust_context_lines(1, cx))
                });
                let minor_switch = Switch::new("view-ignore-minor-btn")
                    .small()
                    .checked(ignore_minor)
                    .accessibility_label(minor_label.clone())
                    .on_click(move |_, _, cx| {
                        minor_entity.update(cx, |app, cx| app.toggle_ignore_minor(cx))
                    });
                let fine_chars_btn = style::choice_button(
                    Button::new("view-fine-char-btn")
                        .small()
                        .ghost()
                        .h(px(26.))
                        .label(fine_chars.clone()),
                    fine_mode == FineDiffMode::Characters,
                )
                .on_click(move |_, _, cx| {
                    fine_chars_entity.update(cx, |app, cx| {
                        app.set_fine_diff_mode(FineDiffMode::Characters, cx)
                    })
                });
                let fine_words_btn = style::choice_button(
                    Button::new("view-fine-word-btn")
                        .small()
                        .ghost()
                        .h(px(26.))
                        .label(fine_words.clone()),
                    fine_mode == FineDiffMode::Words,
                )
                .on_click(move |_, _, cx| {
                    fine_words_entity.update(cx, |app, cx| {
                        app.set_fine_diff_mode(FineDiffMode::Words, cx)
                    })
                });
                let fine_off_btn = style::choice_button(
                    Button::new("view-fine-off-btn")
                        .small()
                        .ghost()
                        .h(px(26.))
                        .label(fine_off.clone()),
                    fine_mode == FineDiffMode::Off,
                )
                .on_click(move |_, _, cx| {
                    fine_off_entity
                        .update(cx, |app, cx| app.set_fine_diff_mode(FineDiffMode::Off, cx))
                });
                let minor_blue_switch = Switch::new("view-minor-blue-btn")
                    .small()
                    .checked(minor_blue)
                    .accessibility_label(minor_blue_label.clone())
                    .on_click(move |_, _, cx| {
                        minor_blue_entity
                            .update(cx, |app, cx| app.toggle_minor_differences_blue(cx))
                    });
                let smart_switch = Switch::new("view-smart-pairing-btn")
                    .small()
                    .checked(smart_pairing)
                    .accessibility_label(smart_label.clone())
                    .on_click(move |_, window, cx| {
                        smart_entity.update(cx, |app, cx| app.toggle_smart_line_pairing(window, cx))
                    });
                let mut content = v_flex()
                    .w(px(280.))
                    .gap_2()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().text_color(muted).child(range_label.clone()))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(all_btn.flex_1())
                                    .child(changes_btn.flex_1()),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(context_label.clone()),
                            )
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(minus)
                                    .child(h_flex().flex_1().justify_center().child(
                                        div().text_xs().text_color(fg).child(context_value.clone()),
                                    ))
                                    .child(plus),
                            ),
                    );
                if view_mode == DiffDisplayMode::All {
                    content = content.child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(context_hint.clone()),
                    );
                }
                content = content
                    .child(
                        v_flex()
                            .gap_1()
                            .child(div().text_xs().text_color(muted).child(fine_label.clone()))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .child(fine_chars_btn.flex_1())
                                    .child(fine_words_btn.flex_1())
                                    .child(fine_off_btn.flex_1()),
                            ),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(fg)
                                    .child(minor_label.clone()),
                            )
                            .child(minor_switch),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(fg)
                                    .child(minor_blue_label.clone()),
                            )
                            .child(minor_blue_switch),
                    )
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .text_color(fg)
                                    .child(smart_label.clone()),
                            )
                            .child(smart_switch),
                    );
                if !expanded_gap_rows.is_empty() {
                    let mut list = v_flex().gap_1().child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(expanded_gap_title.clone()),
                    );
                    for (gap, label) in expanded_gap_rows.clone() {
                        let e = entity.clone();
                        list = list.child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(div().flex_1().text_xs().text_color(fg).child(label))
                                .child(
                                    Button::new(format!("view-gap-collapse-{}", gap.start))
                                        .small()
                                        .ghost()
                                        .h(px(22.))
                                        .label(collapse_label.clone())
                                        .on_click(move |_, _, cx| {
                                            let gap = gap.clone();
                                            e.update(cx, |app, cx| app.collapse_gap(gap, cx));
                                        }),
                                ),
                        );
                    }
                    content = content.child(list);
                }
                if !hidden_gap_rows.is_empty() {
                    let mut list = v_flex().gap_1().child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(hidden_gap_title.clone()),
                    );
                    for (gap, label) in hidden_gap_rows.clone() {
                        let e = entity.clone();
                        list = list.child(
                            h_flex()
                                .items_center()
                                .gap_1()
                                .child(div().flex_1().text_xs().text_color(fg).child(label))
                                .child(
                                    Button::new(format!("view-gap-expand-{}", gap.start))
                                        .small()
                                        .ghost()
                                        .h(px(22.))
                                        .label(expand_label.clone())
                                        .on_click(move |_, _, cx| {
                                            let gap = gap.clone();
                                            e.update(cx, |app, cx| app.expand_gap(gap, cx));
                                        }),
                                ),
                        );
                    }
                    content = content.child(list);
                }
                content
            })
    }

    fn render_more_menu(&self, cx: &mut Context<Self>) -> Popover {
        let is_open = self.picker == Some(Picker::MoreMenu);
        let merge = self.is_merge();
        let unsolved = self
            .output_model
            .as_ref()
            .map(|model| model.unsolved)
            .unwrap_or(0);
        let has_selection = self.selection.is_some();
        let anchor_count = self.manual_anchors.len();
        let save_as_label = self.tr("另存为");
        let save_as_key = self.key_hint("save_as");
        let manual_add_label = self.tr("添加手动对齐");
        let manual_clear_label = self.trf(
            "清除手动对齐 (%{count})",
            &[("count", &anchor_count.to_string())],
        );
        let tooltip = self.tr("更多操作");
        let entity = cx.entity();
        let open_entity = entity.clone();
        let save_as_entity = entity.clone();
        let manual_add_entity = entity.clone();
        let manual_clear_entity = entity;
        Popover::new("more-menu-popover")
            .open(is_open)
            .anchor(Anchor::TopRight)
            .on_open_change(move |&now_open, window, cx| {
                open_entity.update(cx, |app, cx| {
                    if now_open {
                        app.cancel_pending_advance();
                        app.picker = Some(Picker::MoreMenu);
                        app.toast = None;
                    } else if app.picker == Some(Picker::MoreMenu) {
                        app.picker = None;
                        app.focus.focus(window, cx);
                    }
                    cx.notify();
                });
            })
            .trigger(style::icon_button(
                "more-menu-btn",
                style::icons::MORE,
                tooltip,
            ))
            .content(move |_state, _window, cx| {
                let fg = cx.theme().foreground;
                let muted = cx.theme().muted_foreground;
                let border = cx.theme().border;
                let mut menu = v_flex().w(px(224.)).gap_1();
                if merge {
                    let row = style::menu_item(
                        fg,
                        muted,
                        "save-as-btn",
                        style::icons::SAVE_AS,
                        save_as_label.clone(),
                        Some(save_as_key.clone().into()),
                        unsolved > 0,
                    );
                    let row = if unsolved > 0 {
                        row
                    } else {
                        let entity = save_as_entity.clone();
                        row.on_click(move |_, window, cx| {
                            entity.update(cx, |app, cx| {
                                app.picker = None;
                                app.focus.focus(window, cx);
                                app.save_as(cx);
                                cx.notify();
                            });
                        })
                    };
                    menu = menu.child(row).child(div().h(px(1.)).bg(border));
                }
                let add_row = style::menu_item(
                    fg,
                    muted,
                    "manual-add-btn",
                    style::icons::MANUAL_ADD,
                    manual_add_label.clone(),
                    None,
                    !has_selection,
                );
                let add_row = if has_selection {
                    let entity = manual_add_entity.clone();
                    add_row.on_click(move |_, window, cx| {
                        entity.update(cx, |app, cx| {
                            app.picker = None;
                            app.focus.focus(window, cx);
                            app.add_manual_anchor(window, cx);
                            cx.notify();
                        });
                    })
                } else {
                    add_row
                };
                let clear_row = style::menu_item(
                    fg,
                    muted,
                    "manual-clear-btn",
                    style::icons::MANUAL_CLEAR,
                    manual_clear_label.clone(),
                    None,
                    anchor_count == 0,
                );
                let clear_row = if anchor_count > 0 {
                    let entity = manual_clear_entity.clone();
                    clear_row.on_click(move |_, window, cx| {
                        entity.update(cx, |app, cx| {
                            app.picker = None;
                            app.focus.focus(window, cx);
                            app.clear_manual_anchors(window, cx);
                            cx.notify();
                        });
                    })
                } else {
                    clear_row
                };
                menu.child(add_row).child(clear_row)
            })
    }

    fn render_command_bar(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let merge = self.is_merge();
        let unsolved = self
            .output_model
            .as_ref()
            .map(|model| model.unsolved)
            .unwrap_or(0);
        let has_diff_rows = self.model.changed.iter().any(|changed| *changed)
            || self.model.conflict.iter().any(|conflict| *conflict);
        let open_label = self.tr("打开…");
        let paste_tooltip = format!("{} ({})", self.tr("粘贴输入"), self.key_hint("paste_input"));
        let reload_tooltip = format!("{} ({})", self.tr("重载"), self.key_hint("reload"));
        let merge_tooltip = self.tr("合并视图");
        let prev_tooltip = format!(
            "{} ({})",
            self.tr("上一个差异"),
            self.key_hint("prev_delta")
        );
        let next_tooltip = format!(
            "{} ({})",
            self.tr("下一个差异"),
            self.key_hint("next_delta")
        );
        let find_tooltip = format!("{} ({})", self.tr("查找"), self.key_hint("open_find"));
        let whitespace_tooltip = self.tr("显示空白");
        let options_tooltip = self.tr("选项…");
        let delta_menu = self.render_delta_menu(cx);
        let view_menu = self.render_view_menu(cx);
        let more_menu = self.render_more_menu(cx);
        let mut bar = h_flex()
            .h(px(style::COMMAND_BAR_HEIGHT))
            .flex_none()
            .px_3()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                Button::new("open-btn")
                    .small()
                    .outline()
                    .h(px(28.))
                    .icon(style::icons::OPEN)
                    .label(open_label.clone())
                    .tooltip(format!("{open_label} ({})", self.key_hint("open")))
                    .on_click(cx.listener(|this, _, _window, cx| this.open_open_modal(cx))),
            );
        if merge {
            let save_label = if self.saved_ok.get() {
                self.tr("保存")
            } else {
                self.tr("保存*")
            };
            let save_tooltip = format!("{save_label} ({})", self.key_hint("save"));
            bar = bar.child(
                Button::new("save-btn")
                    .small()
                    .primary()
                    .h(px(28.))
                    .icon(style::icons::SAVE)
                    .label(save_label)
                    .tooltip(save_tooltip)
                    .disabled(unsolved > 0)
                    .on_click(cx.listener(|this, _, _window, cx| this.save(cx))),
            );
        }
        bar = bar
            .child(
                style::icon_button("paste-input-btn", style::icons::PASTE, paste_tooltip).on_click(
                    cx.listener(|this, _, window, cx| this.paste_into_pane(None, window, cx)),
                ),
            )
            .when(self.session.has_file_inputs(), |this| {
                this.child(
                    style::icon_button("reload-btn", style::icons::RELOAD, reload_tooltip)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.reload_inputs(window, cx)),
                        ),
                )
            });
        if self.session.inputs.len() >= 2 && !self.session.is_binary {
            bar = bar.child(
                style::choice_button(
                    Button::new("merge-toggle-btn")
                        .small()
                        .ghost()
                        .h(px(28.))
                        .icon(style::icons::MERGE)
                        .label(merge_tooltip.clone())
                        .tooltip(merge_tooltip),
                    self.session.merge,
                )
                .on_click(cx.listener(|this, _, window, cx| this.toggle_merge_mode(window, cx))),
            );
        }
        bar =
            bar.child(style::divider_v(cx))
                .child(
                    style::icon_button("prev-delta-btn", style::icons::PREV_DELTA, prev_tooltip)
                        .on_click(cx.listener(|this, _, _window, cx| this.nav_delta(-1, cx))),
                )
                .child(
                    style::icon_button("next-delta-btn", style::icons::NEXT_DELTA, next_tooltip)
                        .disabled(!has_diff_rows)
                        .on_click(cx.listener(|this, _, _window, cx| this.nav_delta(1, cx))),
                )
                .child(delta_menu)
                .child(
                    style::icon_button("find-btn", style::icons::SEARCH, find_tooltip)
                        .on_click(cx.listener(|this, _, window, cx| this.open_find(window, cx))),
                )
                .child(view_menu)
                .child(div().flex_1())
                .child(style::divider_v(cx))
                .child(
                    style::choice_button(
                        style::icon_button(
                            "whitespace-btn",
                            style::icons::WHITESPACE,
                            whitespace_tooltip,
                        ),
                        self.show_whitespace_chars,
                    )
                    .on_click(cx.listener(|this, _, _window, cx| this.toggle_whitespace(cx))),
                )
                .child(
                    style::icon_button("options-btn", style::icons::OPTIONS, options_tooltip)
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.modal = Some(Modal::Options);
                            cx.notify();
                        })),
                )
                .child(more_menu);
        bar.into_any_element()
    }

    fn render_unsolved_nav_buttons(
        &mut self,
        prefix: &str,
        unsolved: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let prev_label = self.tr("上一个未解决冲突");
        let next_label = self.tr("下一个未解决冲突");
        let prev_tooltip = format!("{prev_label} ({})", self.key_hint("prev_unsolved"));
        let next_tooltip = format!("{next_label} ({})", self.key_hint("next_unsolved"));
        h_flex()
            .items_center()
            .gap_1()
            .child(
                style::icon_button(
                    format!("{prefix}-prev-unsolved-btn"),
                    style::icons::PREV_UNSOLVED,
                    prev_tooltip,
                )
                .disabled(unsolved == 0)
                .on_click(cx.listener(|this, _, _window, cx| this.nav_group(-1, true, cx))),
            )
            .child(
                style::icon_button(
                    format!("{prefix}-next-unsolved-btn"),
                    style::icons::NEXT_UNSOLVED,
                    next_tooltip,
                )
                .disabled(unsolved == 0)
                .on_click(cx.listener(|this, _, _window, cx| this.nav_group(1, true, cx))),
            )
    }

    fn input_inline_bar_placement(&self, side: usize) -> Option<InlineBarPlacement> {
        let side = side.min(2);
        let group = self.current_group?;
        let model = self.output_model.as_ref()?;
        let meta = model.groups.get(group)?;
        if meta.kind == GroupKind::Stable {
            return None;
        }
        let bounds = self.input_bounds.borrow()[side];
        let width = bounds.map(|b| b.size.width.as_f32()).unwrap_or(600.0);
        let height = bounds
            .map(|b| b.size.height.as_f32())
            .filter(|height| *height > 1.0)
            .unwrap_or_else(|| self.input_viewport_height());
        let pointer = bounds.and_then(|bounds| {
            let anchor = self.inline_anchor?;
            (anchor.surface == InlineSurface::Input(side)).then(|| {
                (
                    (anchor.position.x - bounds.origin.x).as_f32(),
                    (anchor.position.y - bounds.origin.y).as_f32(),
                )
            })
        });
        let mut display_range: Option<(usize, usize)> = None;
        for model_row in self
            .view_state
            .visible_rows_in(meta.rows.start, meta.rows.end)
        {
            let display_row = self.view_state.display_of(model_row)?;
            display_range = Some(match display_range {
                Some((start, end)) => (start.min(display_row), end.max(display_row + 1)),
                None => (display_row, display_row + 1),
            });
        }
        let (start, end) = display_range?;
        let metrics = self.input_metrics.borrow().metrics.clone();
        inline_conflict_bar_placement(
            &metrics,
            &(start..end),
            metrics.row_count(),
            self.input_scroll_y,
            width,
            height,
            pointer,
            paint::input_text_offset(self.show_line_numbers) + 24.0,
        )
    }

    fn output_inline_bar_placement(&self) -> Option<InlineBarPlacement> {
        let group = self.current_group?;
        let model = self.output_model.as_ref()?;
        let meta = model.groups.get(group)?;
        if meta.kind == GroupKind::Stable {
            return None;
        }
        let rows = model.group_rows.get(group)?;
        let bounds = *self.output_bounds.borrow();
        let width = bounds.map(|b| b.size.width.as_f32()).unwrap_or(800.0);
        let height = bounds
            .map(|b| b.size.height.as_f32())
            .filter(|height| *height > 1.0)
            .unwrap_or_else(|| self.output_viewport_height());
        let pointer = bounds.and_then(|bounds| {
            let anchor = self.inline_anchor?;
            (anchor.surface == InlineSurface::Output).then(|| {
                (
                    (anchor.position.x - bounds.origin.x).as_f32(),
                    (anchor.position.y - bounds.origin.y).as_f32(),
                )
            })
        });
        let metrics = self.output_metrics.borrow().metrics.clone();
        inline_conflict_bar_placement(
            &metrics,
            rows,
            model.rows.len(),
            self.output_scroll_y,
            width,
            height,
            pointer,
            30.0 + 24.0,
        )
    }

    fn render_inline_conflict_bar(
        &mut self,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.modal_open() {
            return None;
        }
        let (unsolved, chosen, unresolved) = {
            let model = self.output_model.as_ref()?;
            let group = self.current_group?;
            let meta = model.groups.get(group)?;
            if meta.kind == GroupKind::Stable {
                return None;
            }
            (
                model.unsolved,
                meta.chosen.clone(),
                meta.is_unresolved_conflict(),
            )
        };
        let three_way = self.is_three_way();
        let border = if unresolved {
            cx.theme().danger
        } else {
            cx.theme().border
        };
        let mut bar = h_flex()
            .id("conflict-inline-bar")
            .w(px(width))
            .flex_none()
            .items_center()
            .gap_1()
            .px_1p5()
            .py_1()
            .rounded_lg()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(border)
            .shadow_md()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                }),
            )
            .child(self.render_unsolved_nav_buttons("inline", unsolved, cx))
            .child(style::divider_v(cx));
        for (idx, side) in [Side::A, Side::B, Side::C].into_iter().enumerate() {
            if idx == 2 && !three_way {
                continue;
            }
            let label = self.trf("采用 %{side}", &[("side", side.label())]);
            let key_id = match side {
                Side::A => "choose_a",
                Side::B => "choose_b",
                Side::C => "choose_c",
            };
            let tooltip = format!("{label} ({})", self.key_hint(key_id));
            let button = style::choice_button(
                Button::new(format!("inline-choose-{}-btn", side.label()))
                    .small()
                    .ghost()
                    .flex_1()
                    .h(px(24.))
                    .label(label.clone())
                    .tooltip(tooltip.clone())
                    .accessibility_label(tooltip),
                chosen.contains(&side),
            )
            .on_click(cx.listener(move |this, _, _window, cx| {
                if let Some(group) = this.current_group {
                    this.choose_group(group, side, cx);
                }
            }));
            bar = bar.child(button);
        }
        Some(bar.into_any_element())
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

        let unsolved_fg = if unsolved > 0 {
            cx.theme().danger
        } else {
            cx.theme().success
        };
        let unsolved_bg = if unsolved > 0 {
            style::tint(cx.theme().danger, 0.14)
        } else {
            style::tint(cx.theme().success, 0.14)
        };
        let muted = cx.theme().muted_foreground;
        let muted_bg = style::tint(muted, 0.08);
        let warning = cx.theme().warning;
        let warning_bg = style::tint(warning, 0.12);

        let mut stats = h_flex()
            .items_center()
            .gap_1()
            .child(style::pill(
                self.trf("未解决冲突 %{count}", &[("count", &unsolved.to_string())]),
                unsolved_fg,
                unsolved_bg,
            ))
            .child(self.render_unsolved_nav_buttons("merge", unsolved, cx));
        stats = stats
            .child(style::pill(
                self.trf("已解决 %{count}", &[("count", &solved.to_string())]),
                muted,
                muted_bg,
            ))
            .child(style::pill(
                self.trf("空白冲突 %{count}", &[("count", &whitespace.to_string())]),
                warning,
                warning_bg,
            ));

        let mut choices = h_flex()
            .items_center()
            .gap_1()
            .child(div().text_xs().text_color(muted).child(self.tr("当前组:")));
        for (idx, side) in [Side::A, Side::B, Side::C].into_iter().enumerate() {
            if idx == 2 && !three_way {
                continue;
            }
            let label = self.trf("采用 %{side}", &[("side", side.label())]);
            let key_id = match side {
                Side::A => "choose_a",
                Side::B => "choose_b",
                Side::C => "choose_c",
            };
            let tooltip = format!("{label} ({})", self.key_hint(key_id));
            choices = choices.child(
                style::choice_button(
                    Button::new(format!("choose-{}-btn", side.label()))
                        .small()
                        .ghost()
                        .h(px(26.))
                        .label(label)
                        .tooltip(tooltip),
                    chosen.contains(&side),
                )
                .disabled(!selectable)
                .on_click(cx.listener(move |this, _, _window, cx| this.choose_current(side, cx))),
            );
        }

        let global_label = self.tr("全局选择…");
        let auto_solve_label = self.tr("自动解决");
        let auto_solve_tooltip = format!("{auto_solve_label} ({})", self.key_hint("auto_solve"));
        let split_label = self.tr("拆分差异");
        let join_label = self.tr("合并差异");
        let conflicts_label = self.tr("全部设为冲突");
        let auto_advance_label = self.tr("自动前进");
        let regex_label = self.tr("应用正则");
        let regex_tooltip = regex_label.clone();
        let auto_advance = style::choice_button(
            style::label_button(
                "auto-advance-btn",
                style::icons::AUTO_ADVANCE,
                auto_advance_label.clone(),
                auto_advance_label,
            ),
            self.auto_advance,
        )
        .on_click(cx.listener(|this, _, _window, cx| this.toggle_auto_advance(cx)));
        let tools = h_flex()
            .items_center()
            .gap_1()
            .child(
                style::label_button(
                    "global-menu-btn",
                    style::icons::GLOBAL,
                    global_label.clone(),
                    global_label,
                )
                .on_click(cx.listener(|this, _, _window, cx| {
                    this.modal = Some(Modal::GlobalMenu);
                    cx.notify();
                })),
            )
            .child(
                style::label_button(
                    "auto-solve-btn",
                    style::icons::AUTO_SOLVE,
                    auto_solve_label,
                    auto_solve_tooltip,
                )
                .on_click(cx.listener(|this, _, window, cx| this.reset_auto(window, cx))),
            )
            .child(
                style::label_button(
                    "split-diff-btn",
                    style::icons::SPLIT,
                    split_label.clone(),
                    split_label,
                )
                .on_click(cx.listener(|this, _, window, cx| this.split_diff(window, cx))),
            )
            .child(
                style::label_button(
                    "join-diff-btn",
                    style::icons::JOIN,
                    join_label.clone(),
                    join_label,
                )
                .on_click(cx.listener(|this, _, window, cx| this.join_diff(window, cx))),
            )
            .child(
                style::label_button(
                    "deltas-to-conflicts-btn",
                    style::icons::ALERT,
                    conflicts_label.clone(),
                    conflicts_label,
                )
                .on_click(cx.listener(|this, _, window, cx| this.deltas_to_conflicts(window, cx))),
            );

        let regex_group = h_flex()
            .items_center()
            .gap_1()
            .child(
                Input::new(&self.regex_input)
                    .w(px(140.))
                    .prefix(style::icon(style::icons::REGEX, muted, 14.)),
            )
            .child(
                style::label_button(
                    "apply-regex-btn",
                    style::icons::CHECK,
                    regex_label.clone(),
                    regex_tooltip,
                )
                .on_click(cx.listener(|this, _, window, cx| this.apply_regex(window, cx))),
            );

        h_flex()
            .min_h(px(40.))
            .flex_none()
            .flex_wrap()
            .px_3()
            .py_1()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(stats)
            .child(style::divider_v(cx))
            .child(choices)
            .child(style::divider_v(cx))
            .child(auto_advance)
            .child(tools)
            .child(regex_group)
            .into_any_element()
    }

    fn render_pane_header(&mut self, side: usize, cx: &mut Context<Self>) -> AnyElement {
        let palette = paint::palette(cx, &self.settings.custom_colors);
        let labels = self.session.pane_labels();
        let present = side < self.session.inputs.len();
        let (name, meta) = if present {
            let slot = &self.session.inputs[side];
            let name = labels.get(side).cloned().unwrap_or_default();
            (name, slot.source.line_ending.label().to_owned())
        } else {
            (self.tr("等待输入…"), "—".to_owned())
        };
        let language_picker = if present {
            Some(self.render_language_picker(LanguageTarget::Input(side), cx))
        } else {
            None
        };
        let encoding_picker = if present {
            Some(self.render_input_encoding_picker(side, cx))
        } else {
            None
        };

        let side_color = palette.side_color(side);
        let muted = cx.theme().muted_foreground;
        h_flex()
            .h(px(style::PANE_HEADER_HEIGHT))
            .flex_none()
            .px_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .h(px(20.))
                    .px_1p5()
                    .gap_1()
                    .items_center()
                    .rounded_md()
                    .bg(style::tint(side_color, 0.14))
                    .child(div().size(px(6.)).rounded_full().bg(side_color))
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(side_color)
                            .child(slot_letter(side)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(cx.theme().foreground)
                    .child(name),
            )
            .when_some(language_picker, |this, picker| this.child(picker))
            .when_some(encoding_picker, |this, picker| this.child(picker))
            .when(present, |this| {
                this.child(style::pill(meta, muted, style::tint(muted, 0.08)))
            })
            .child(
                style::icon_button(
                    format!("pane-replace-{side}"),
                    style::icons::REPLACE,
                    self.tr("更换"),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.replace_input_file(side, window, cx)
                    }),
                ),
            )
            .when(present, |this| {
                this.child(
                    style::icon_button(
                        format!("pane-clear-{side}"),
                        style::icons::CLEAR,
                        self.tr("清空"),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.clear_input(side, window, cx)),
                    ),
                )
            })
            .into_any_element()
    }

    fn moved_partner_row_for_current(&self) -> Option<usize> {
        self.model
            .moved_partner
            .get(self.current_row)
            .copied()
            .flatten()
            .filter(|row| self.view_state.display_of(*row).is_some())
    }

    fn render_input_pane(
        &mut self,
        side: usize,
        palette: &Palette,
        mono: &SharedString,
        inline_actions: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let moved_partner_row = self.moved_partner_row_for_current();
        let paint_data = paint::InputPaint {
            model: self.model.clone(),
            fine_mode: self.settings.fine_diff_mode,
            minor_blue: self.settings.minor_differences_blue,
            view: self.view_state.clone(),
            lines: self.lines.clone(),
            side,
            scroll_y: self.input_scroll_y,
            h_offset: self.h_offset,
            current_row: Some(self.current_row),
            moved_partner_row,
            selection: self.selection,
            text_selection: self.text_selection,
            show_whitespace: self.show_whitespace_chars,
            highlight_whitespace_delta: self.highlight_whitespace_delta,
            ignore_minor: self.ignore_minor,
            show_line_numbers: self.show_line_numbers,
            wrap: self.word_wrap,
            wrap_store: self.input_metrics.clone(),
            find_matches: self.find_side_matches[side.min(2)].clone(),
            syntax_lines: self.input_syntax_lines(side),
            font_family: mono.clone(),
            font_size: self.settings.font_size(),
            palette: *palette,
            bounds_cell: self.input_bounds.clone(),
            visible_cell: self.input_visible.clone(),
        };
        let inline_overlay = if inline_actions {
            self.input_inline_bar_placement(side).and_then(|placement| {
                self.render_inline_conflict_bar(placement.width, cx)
                    .map(|bar| (placement, bar))
            })
        } else {
            None
        };
        let mut content = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(paint::render_input_pane(paint_data))
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _window, cx| {
                this.on_input_scroll(side, event, cx)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.on_input_click(side, event, window, cx)
                }),
            );
        if let Some((placement, bar)) = inline_overlay {
            content = content.child(
                div()
                    .absolute()
                    .top(px(placement.y))
                    .left(px(placement.x))
                    .child(bar),
            );
        }
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(self.render_pane_header(side, cx))
            .child(content)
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
                    .gap_3()
                    .p_4()
                    .child(
                        div()
                            .size(px(40.))
                            .rounded_lg()
                            .bg(style::tint(cx.theme().primary, 0.10))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(
                                style::icons::FILE,
                                cx.theme().muted_foreground,
                                18.,
                            )),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_medium()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.tr("等待第二个输入")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.tr("拖放文件、粘贴剪贴板或点击「更换」打开文件")),
                    )
                    .child(
                        Button::new(format!("placeholder-paste-{side}"))
                            .small()
                            .outline()
                            .h(px(28.))
                            .icon(style::icons::PASTE)
                            .label(self.tr("粘贴剪贴板"))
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
        let metrics = self.input_metrics.borrow().metrics.clone();
        let marks = self
            .model
            .overview_marks_for(self.overview_mode)
            .into_iter()
            .filter_map(|(row, kind)| {
                if !self
                    .view_state
                    .significant
                    .get(row)
                    .copied()
                    .unwrap_or(false)
                {
                    return None;
                }
                self.view_state
                    .display_of(row)
                    .map(|display| (display, kind))
            })
            .collect();
        let links = self
            .model
            .moved_partner
            .iter()
            .enumerate()
            .filter_map(|(source, partner)| {
                let partner = (*partner)?;
                if source >= partner {
                    return None;
                }
                Some((
                    self.view_state.display_of(source)?,
                    self.view_state.display_of(partner)?,
                ))
            })
            .collect();
        let paint_data = paint::OverviewPaint {
            marks,
            links,
            metrics,
            scroll_y: self.input_scroll_y,
            viewport_height: self.input_viewport_height(),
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
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.on_overview_click(event, window, cx)
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                this.on_input_scroll(0, event, cx)
            }))
            .into_any_element()
    }

    fn render_output_area(
        &mut self,
        palette: &Palette,
        mono: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(model) = self.output_model.clone() else {
            return div().into_any_element();
        };
        let editor_focused = self.output_focus.is_focused(window);
        let show_inline_actions =
            editor_focused || !self.visible_input_sides().iter().any(|visible| *visible);
        let inline_overlay = if show_inline_actions {
            self.output_inline_bar_placement().and_then(|placement| {
                self.render_inline_conflict_bar(placement.width, cx)
                    .map(|bar| (placement, bar))
            })
        } else {
            None
        };
        let selection = self
            .editor
            .has_selection()
            .then(|| self.editor.selection_bounds());
        let cursor = self.editor.cursor;
        let path_label = self
            .session
            .output
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| self.tr("未命名（保存时选择路径）"));
        let language_picker = self.render_language_picker(LanguageTarget::Output, cx);
        let encoding_picker = self.render_output_encoding_picker(cx);
        let line_ending_picker = self.render_output_line_ending_picker(cx);
        let line_ending_chip = if self.session.output_settings.line_ending_conflict {
            Some(self.trf(
                "输入行尾不一致：%{detail}；当前按 %{ending} 保存",
                &[
                    ("detail", &self.session.line_ending_conflict_detail()),
                    ("ending", self.session.output_settings.line_ending.label()),
                ],
            ))
        } else {
            None
        };
        let warning = cx.theme().warning;
        let mut header = h_flex()
            .h(px(style::PANE_HEADER_HEIGHT))
            .flex_none()
            .px_2()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .child(style::icon(
                        style::icons::MERGE,
                        cx.theme().muted_foreground,
                        13.,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(path_label),
                    ),
            );
        if let Some(chip) = line_ending_chip {
            header = header.child(
                h_flex()
                    .min_w_0()
                    .max_w(px(280.))
                    .h(px(20.))
                    .px_2()
                    .rounded_full()
                    .items_center()
                    .bg(style::tint(warning, 0.14))
                    .text_color(warning)
                    .overflow_hidden()
                    .child(div().min_w_0().truncate().text_xs().child(chip)),
            );
        }
        let stats_fg = if model.unsolved > 0 {
            cx.theme().danger
        } else {
            cx.theme().success
        };
        header = header
            .child(language_picker)
            .child(encoding_picker)
            .child(line_ending_picker)
            .child(style::pill(
                self.trf(
                    "未解决 %{unsolved} · 已解决 %{solved}",
                    &[
                        ("unsolved", &model.unsolved.to_string()),
                        ("solved", &model.solved.to_string()),
                    ],
                ),
                stats_fg,
                style::tint(stats_fg, 0.12),
            ))
            .child(self.render_unsolved_nav_buttons("output", model.unsolved, cx))
            .child(
                style::icon_button(
                    "edit-line-btn",
                    style::icons::EDIT,
                    format!("{} ({})", self.tr("编辑 (F2)"), self.key_hint("edit_line")),
                )
                .on_click(cx.listener(|this, _, window, cx| this.focus_output_editor(window, cx))),
            )
            .child(
                style::icon_button(
                    "copy-line-btn",
                    style::icons::COPY,
                    format!("{} ({})", self.tr("复制行"), self.key_hint("copy_line")),
                )
                .on_click(cx.listener(|this, _, _window, cx| this.copy_current_line(cx))),
            );
        let header = header;

        let paint_data = paint::OutputPaint {
            model,
            scroll_y: self.output_scroll_y,
            h_offset: self.output_h_offset,
            current_group: self.current_group,
            current_output_row: self.current_output_row,
            show_whitespace: self.show_whitespace_chars,
            wrap: self.word_wrap,
            wrap_store: self.output_metrics.clone(),
            find_matches: self.find_output_matches.clone(),
            syntax_lines: self.output_syntax_lines(),
            editor_focused,
            selection,
            cursor,
            font_family: mono.clone(),
            font_size: self.settings.font_size(),
            palette: *palette,
            bounds_cell: self.output_bounds.clone(),
            visible_cell: self.output_visible.clone(),
        };

        let mut editor = div()
            .id("output-editor")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&self.output_focus)
            .key_context("OutputEditor")
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                this.on_output_key_down(event, cx)
            }))
            .on_action(cx.listener(|this, _: &OutputSelectAll, window, cx| {
                this.output_select_all(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OutputCopy, _window, cx| this.output_copy(cx)))
            .on_action(cx.listener(|this, _: &OutputCut, window, cx| this.output_cut(window, cx)))
            .on_action(
                cx.listener(|this, _: &OutputPaste, window, cx| this.output_paste(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OutputUndo, window, cx| this.output_undo(window, cx)))
            .on_action(cx.listener(|this, _: &OutputRedo, window, cx| this.output_redo(window, cx)))
            .on_action(cx.listener(|this, _: &OutputLineBelow, window, cx| {
                this.output_insert_line_below(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OutputDeleteLine, window, cx| {
                this.output_delete_current_line(window, cx)
            }))
            .on_action(cx.listener(|this, _: &OutputTab, _window, cx| this.output_tab(cx)))
            .child(paint::render_output_pane(paint_data))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                this.on_output_scroll(event, cx)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.on_output_click(event, window, cx)
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.on_output_drag(event, window, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _window, cx| this.on_output_drag_end(cx)),
            );
        if let Some((placement, bar)) = inline_overlay {
            editor = editor.child(
                div()
                    .absolute()
                    .top(px(placement.y))
                    .left(px(placement.x))
                    .child(bar),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(header)
            .child(editor)
            .into_any_element()
    }

    fn render_workspace(
        &mut self,
        palette: &Palette,
        mono: &SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.session.is_binary {
            return self.render_binary_notice(cx);
        }
        if !self.model.rows.is_empty() && self.view_state.visible_rows.is_empty() {
            return v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(style::icon(
                    style::icons::VIEW,
                    cx.theme().muted_foreground,
                    22.,
                ))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .child(self.tr("当前视图没有差异")),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.tr("可切换显示全部内容")),
                )
                .into_any_element();
        }
        let count = self.session.inputs.len();
        let visible_sides = self.visible_input_sides();
        let _ = self.refresh_input_metrics();
        let orientation = self.settings.split_orientation;
        let mut panes = match orientation {
            SplitOrientation::SideBySide => h_flex().flex_1().min_w_0().min_h_0().items_stretch(),
            SplitOrientation::Stacked => v_flex().flex_1().min_w_0().min_h_0(),
        };
        let active_inline_side = if self.output_focus.is_focused(window) || !self.is_merge() {
            None
        } else {
            let active = self.active_pane.min(2);
            if active < count && visible_sides[active] {
                Some(active)
            } else {
                (0..count).find(|side| visible_sides[*side])
            }
        };
        if count == 1 {
            let pane0 = if visible_sides[0] {
                self.render_input_pane(0, palette, mono, active_inline_side == Some(0), cx)
            } else {
                self.render_hidden_panes_notice(cx)
            };
            panes = panes
                .child(div().flex_1().min_w_0().min_h_0().flex().child(pane0))
                .child(self.render_placeholder_pane(1, palette, cx));
        } else {
            let visible_list: Vec<usize> = (0..count).filter(|side| visible_sides[*side]).collect();
            if visible_list.is_empty() {
                panes = panes.child(
                    v_flex().flex_1().items_center().justify_center().child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.tr("所有输入窗格已隐藏（可在选项…中重新显示）")),
                    ),
                );
            } else {
                // Flex-grow only fills the container when weights sum to 1 or
                // more; ratios may still describe 3 panes when only 2 are
                // visible (two-file diff or a hidden pane), so normalize over
                // the visible panes.
                let total_weight: f32 = visible_list
                    .iter()
                    .map(|side| self.settings.pane_ratio(*side).max(0.01))
                    .sum::<f32>()
                    .max(f32::EPSILON);
                for (idx, side) in visible_list.iter().enumerate() {
                    if idx > 0 {
                        let prev = visible_list[idx - 1];
                        panes =
                            panes.child(self.render_pane_splitter(prev, *side, orientation, cx));
                    }
                    let weight = self.settings.pane_ratio(*side).max(0.01) / total_weight;
                    let pane = self.render_input_pane(
                        *side,
                        palette,
                        mono,
                        active_inline_side == Some(*side),
                        cx,
                    );
                    panes = panes.child(
                        div()
                            .flex_grow(weight)
                            .flex_basis(px(0.))
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .child(pane),
                    );
                }
            }
        }
        let panes_row = h_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .items_stretch()
            .child(panes)
            .child(self.render_overview(palette, cx));

        let mut column = v_flex().flex_1().min_w_0().min_h_0();
        if self.is_merge() {
            let ratio = self.settings.output_ratio();
            let input_ratio = (1.0 - ratio).max(0.1);
            column = column
                .child(
                    div()
                        .flex_grow(input_ratio)
                        .flex_basis(px(0.))
                        .min_h_0()
                        .flex()
                        .child(panes_row),
                )
                .child(self.render_vertical_splitter(cx))
                .child(
                    div()
                        .flex_grow(ratio)
                        .flex_basis(px(0.))
                        .min_h_0()
                        .flex()
                        .child(self.render_output_area(palette, mono, window, cx)),
                );
        } else {
            column = column.child(panes_row);
        }
        column.into_any_element()
    }

    fn render_hidden_panes_notice(&mut self, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.tr("输入窗格已隐藏（可在选项…中重新显示）")),
            )
            .into_any_element()
    }

    fn render_vertical_splitter(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let active = matches!(
            self.split_drag.as_ref().map(|drag| &drag.kind),
            Some(SplitKind::Vertical)
        );
        let primary = cx.theme().primary;
        let active_bg = style::tint(primary, style::SPLITTER_ACTIVE_ALPHA);
        let hover_bg = if active {
            active_bg
        } else {
            style::tint(primary, style::SPLITTER_HOVER_ALPHA)
        };
        let line_color = if active { primary } else { cx.theme().border };
        let line_height = if active {
            style::SPLITTER_LINE_ACTIVE
        } else {
            style::SPLITTER_LINE_REST
        };
        let group: SharedString = "vertical-splitter-group".into();
        let line_group = group.clone();
        let line = div()
            .h(px(line_height))
            .w_full()
            .bg(line_color)
            .when(!active, move |line| {
                line.group_hover(line_group, move |style| {
                    style.h(px(style::SPLITTER_LINE_ACTIVE)).bg(primary)
                })
            });
        h_flex()
            .group(group)
            .h(px(style::SPLITTER_HIT_SIZE))
            .w_full()
            .flex_none()
            .items_center()
            .justify_center()
            .cursor_row_resize()
            .bg(if active {
                active_bg
            } else {
                cx.theme().background
            })
            .hover(move |style| style.bg(hover_bg))
            .id("vertical-splitter")
            .child(line)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    this.start_vertical_split_drag(event, cx)
                }),
            )
            .into_any_element()
    }

    fn render_pane_splitter(
        &mut self,
        left: usize,
        right: usize,
        orientation: SplitOrientation,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = matches!(
            self.split_drag.as_ref().map(|drag| &drag.kind),
            Some(SplitKind::Panes {
                left: active_left,
                right: active_right,
            }) if *active_left == left && *active_right == right
        );
        let primary = cx.theme().primary;
        let active_bg = style::tint(primary, style::SPLITTER_ACTIVE_ALPHA);
        let hover_bg = if active {
            active_bg
        } else {
            style::tint(primary, style::SPLITTER_HOVER_ALPHA)
        };
        let base_bg = if active {
            active_bg
        } else {
            cx.theme().background
        };
        let line_color = if active { primary } else { cx.theme().border };
        let line_size = if active {
            style::SPLITTER_LINE_ACTIVE
        } else {
            style::SPLITTER_LINE_REST
        };
        let group_name: SharedString = format!("pane-splitter-{left}-{right}").into();
        let line = match orientation {
            SplitOrientation::SideBySide => {
                let line_group = group_name.clone();
                div()
                    .w(px(line_size))
                    .h_full()
                    .bg(line_color)
                    .when(!active, move |line| {
                        line.group_hover(line_group, move |style| {
                            style.w(px(style::SPLITTER_LINE_ACTIVE)).bg(primary)
                        })
                    })
            }
            SplitOrientation::Stacked => {
                let line_group = group_name.clone();
                div()
                    .h(px(line_size))
                    .w_full()
                    .bg(line_color)
                    .when(!active, move |line| {
                        line.group_hover(line_group, move |style| {
                            style.h(px(style::SPLITTER_LINE_ACTIVE)).bg(primary)
                        })
                    })
            }
        };
        let splitter = match orientation {
            SplitOrientation::SideBySide => div()
                .h_full()
                .w(px(style::SPLITTER_HIT_SIZE))
                .flex_none()
                .flex()
                .justify_center()
                .cursor_col_resize(),
            SplitOrientation::Stacked => div()
                .w_full()
                .h(px(style::SPLITTER_HIT_SIZE))
                .flex_none()
                .flex()
                .items_center()
                .cursor_row_resize(),
        };
        splitter
            .group(group_name)
            .bg(base_bg)
            .hover(move |style| style.bg(hover_bg))
            .id(format!("pane-splitter-{left}-{right}"))
            .child(line)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    this.start_pane_split_drag(left, right, event, cx)
                }),
            )
            .into_any_element()
    }

    fn render_empty_state(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let recent: Vec<String> = self
            .settings
            .recent_inputs
            .iter()
            .take(8)
            .cloned()
            .collect();
        let muted = cx.theme().muted_foreground;
        let fg = cx.theme().foreground;
        let primary = cx.theme().primary;
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p_4()
            .child(
                v_flex()
                    .w(px(440.))
                    .p_6()
                    .gap_4()
                    .items_center()
                    .rounded_xl()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .shadow_sm()
                    .child(
                        div()
                            .size(px(44.))
                            .rounded_lg()
                            .bg(style::tint(primary, 0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::brand_mark(24., primary)),
                    )
                    .child(div().text_lg().font_medium().child("rdiff"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(self.tr("打开、拖放或粘贴 2–3 个文件开始比较 / 合并")),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("empty-open-btn")
                                    .h(px(32.))
                                    .primary()
                                    .icon(style::icons::OPEN)
                                    .label(self.tr("打开文件… (Ctrl+O)"))
                                    .on_click(
                                        cx.listener(|this, _, _window, cx| {
                                            this.open_open_modal(cx)
                                        }),
                                    ),
                            )
                            .child(
                                Button::new("empty-paste-btn")
                                    .h(px(32.))
                                    .outline()
                                    .icon(style::icons::PASTE)
                                    .label(self.tr("粘贴剪贴板为输入"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.paste_into_pane(None, window, cx)
                                    })),
                            ),
                    )
                    .when(!recent.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .w_full()
                                .gap_1()
                                .pt_3()
                                .border_t_1()
                                .border_color(cx.theme().border)
                                .child(
                                    h_flex()
                                        .gap_1()
                                        .items_center()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(style::icon(style::icons::RECENT, muted, 13.))
                                        .child(self.tr("最近文件")),
                                )
                                .child(v_flex().w_full().gap_1().children(recent.into_iter().map(
                                    |path| {
                                        style::menu_item(
                                            fg,
                                            muted,
                                            format!("recent-empty-{path}"),
                                            style::icons::FILE,
                                            path.clone(),
                                            None,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _window, cx| {
                                                this.open_recent_path(&path, cx)
                                            }),
                                        )
                                    },
                                ))),
                        )
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted)
                            .child(self.tr("也可将 2–3 个文件拖放到窗口")),
                    ),
            )
            .into_any_element()
    }

    fn render_binary_notice(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (title, detail, icon_name, tint_color) = if self.session.binary_copy_source.is_some() {
            (
                self.tr("二进制文件相同"),
                self.tr("输入文件按字节相同，没有文本 diff 可显示。"),
                style::icons::CHECK,
                cx.theme().success,
            )
        } else {
            (
                self.tr("二进制文件不同"),
                self.tr("输入包含二进制内容且字节不同，无法进行文本合并。"),
                style::icons::ALERT,
                cx.theme().warning,
            )
        };
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .p_4()
            .child(
                v_flex()
                    .w(px(400.))
                    .p_6()
                    .gap_3()
                    .items_center()
                    .rounded_xl()
                    .bg(cx.theme().popover)
                    .border_1()
                    .border_color(cx.theme().border)
                    .shadow_sm()
                    .child(
                        div()
                            .size(px(40.))
                            .rounded_lg()
                            .bg(style::tint(tint_color, 0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(style::icon(icon_name, tint_color, 18.)),
                    )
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

    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let total = self.model.rows.len();
        let primary = cx.theme().primary;
        let muted = cx.theme().muted_foreground;
        let muted_bg = style::tint(muted, 0.09);
        let danger = cx.theme().danger;
        let warning = cx.theme().warning;
        let font = cx.theme().foreground;

        let mut left = h_flex().items_center().gap_2().child(style::pill(
            self.mode_badge(),
            primary,
            style::tint(primary, 0.12),
        ));
        if self.session.inputs.is_empty() {
            left = left.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(self.tr("未打开文件")),
            );
        } else if self.session.is_binary {
            left = left.child(div().text_xs().text_color(muted).child(self.trf(
                "%{count} 个输入",
                &[("count", &self.session.inputs.len().to_string())],
            )));
        } else if total == 0 {
            left = left.child(div().text_xs().text_color(muted).child(self.tr("空")));
        } else {
            left = left.child(div().text_xs().text_color(muted).child(self.trf(
                "行 %{current}/%{total}",
                &[
                    ("current", &(self.current_row + 1).to_string()),
                    ("total", &total.to_string()),
                ],
            )));
        }
        if !self.session.inputs.is_empty() && !self.session.is_binary && total > 0 {
            if self.session.three_way()
                && let Some(branch) = self
                    .model
                    .row_branches
                    .get(self.current_row)
                    .copied()
                    .flatten()
            {
                let (label, fg, bg) = match branch {
                    RowBranch::B => (self.tr("变更来源 B（Local）"), font, muted_bg),
                    RowBranch::C => (self.tr("变更来源 C（Remote）"), font, muted_bg),
                    RowBranch::BothEqual => (self.tr("B=C 相同修改"), font, muted_bg),
                    RowBranch::BothConflict => {
                        (self.tr("B≠C 冲突"), danger, style::tint(danger, 0.12))
                    }
                };
                left = left.child(style::pill(label, fg, bg).id("status-branch-pill"));
            }
            if let Some(partner) = self
                .model
                .moved_partner
                .get(self.current_row)
                .copied()
                .flatten()
            {
                let moved = crate::ui::paint::DiffKindPalette::for_mode(cx.theme().mode.is_dark())
                    .moved
                    .accent;
                let partner_row = self
                    .view_state
                    .display_of(partner)
                    .map(|display| display + 1)
                    .unwrap_or(partner + 1);
                left = left.child(
                    style::pill(
                        self.trf(
                            "移动配对：第 %{row} 行",
                            &[("row", &partner_row.to_string())],
                        ),
                        moved,
                        style::tint(moved, 0.14),
                    )
                    .id("status-moved-pair"),
                );
            }
        }

        let mut right = h_flex().items_center().gap_1();
        if self.is_merge() {
            let (unsolved, whitespace) = self
                .output_model
                .as_ref()
                .map(|model| (model.unsolved, model.whitespace_conflicts))
                .unwrap_or((0, 0));
            let unsolved_fg = if unsolved > 0 {
                danger
            } else {
                cx.theme().success
            };
            let unsolved_bg = style::tint(unsolved_fg, 0.12);
            right = right
                .child(style::pill(
                    self.trf("未解决冲突 %{count}", &[("count", &unsolved.to_string())]),
                    unsolved_fg,
                    unsolved_bg,
                ))
                .when(whitespace > 0, |this| {
                    this.child(style::pill(
                        self.trf("空白冲突 %{count}", &[("count", &whitespace.to_string())]),
                        warning,
                        style::tint(warning, 0.12),
                    ))
                })
                .child(style::pill(
                    self.trf(
                        "编码 %{encoding}",
                        &[("encoding", self.session.output_settings.encoding.label())],
                    ),
                    muted,
                    muted_bg,
                ))
                .child(style::pill(
                    self.trf(
                        "行尾 %{ending}",
                        &[("ending", self.session.output_settings.line_ending.label())],
                    ),
                    muted,
                    muted_bg,
                ));
        } else if !self.session.inputs.is_empty() && !self.session.is_binary {
            let changed = self.view_state.significant_count();
            let first = &self.session.inputs[0].source;
            right = right
                .child(style::pill(
                    self.trf("差异行 %{count}", &[("count", &changed.to_string())]),
                    font,
                    muted_bg,
                ))
                .child(style::pill(
                    self.trf("编码 %{encoding}", &[("encoding", first.encoding.label())]),
                    muted,
                    muted_bg,
                ))
                .child(style::pill(
                    self.trf("行尾 %{ending}", &[("ending", first.line_ending.label())]),
                    muted,
                    muted_bg,
                ));
        }
        let print_tooltip = format!("{} ({})", self.tr("导出 HTML"), self.key_hint("print_html"));
        right = right
            .child(style::divider_v(cx))
            .child(
                style::icon_button("print-btn", style::icons::EXPORT_HTML, print_tooltip)
                    .on_click(cx.listener(|this, _, window, cx| this.export_html(window, cx))),
            )
            .child(
                style::icon_button("stats-btn", style::icons::STATS, self.tr("统计"))
                    .on_click(cx.listener(|this, _, _window, cx| this.open_stats(cx))),
            );

        StatusBar::new()
            .h(px(style::STATUS_BAR_HEIGHT))
            .py_0()
            .px_3()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .left(left)
            .right(right)
            .into_any_element()
    }

    fn render_global_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let three_way = self.is_three_way();
        let title = self.tr("全局选择");
        let description = self.tr("把同一来源应用到所选范围的所有组；会重置手动选择与编辑。");
        let close_label = self.tr("关闭");
        let mut body = style::modal_body().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(description),
        );
        for (label, scope) in [
            (self.tr("全部差异与冲突"), GlobalScope::AllGroups),
            (self.tr("仅未解决冲突"), GlobalScope::UnsolvedConflicts),
            (
                self.tr("仅空白冲突（未解决）"),
                GlobalScope::UnsolvedWhitespaceConflicts,
            ),
        ] {
            let mut row = h_flex()
                .gap_2()
                .items_center()
                .rounded_md()
                .px_2()
                .py_1()
                .bg(cx.theme().muted)
                .child(div().flex_1().text_xs().child(label));
            for (idx, side) in [Side::A, Side::B, Side::C].into_iter().enumerate() {
                if idx == 2 && !three_way {
                    continue;
                }
                row = row.child(
                    Button::new(format!("global-{}-{}-btn", scope_key(scope), side.label()))
                        .small()
                        .ghost()
                        .h(px(24.))
                        .label(side.label())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_global(side, scope, window, cx)
                        })),
                );
            }
            body = body.child(row);
        }
        style::modal_shell(cx, 480.)
            .child(
                style::modal_header(cx, style::icons::GLOBAL, title).child(
                    style::icon_button("global-x-btn", style::icons::CLOSE, close_label.clone())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.modal = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .child(body)
            .child(
                style::modal_footer(cx).child(
                    Button::new("global-close-btn")
                        .small()
                        .label(close_label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.modal = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }

    fn render_close_confirm(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.tr("合并结果尚未保存");
        let detail = self.tr("关闭窗口前是否保存合并输出？不保存退出将以失败退出码结束。");
        let cancel_label = self.tr("取消");
        let discard_label = self.tr("不保存退出");
        let save_label = self.tr("保存并退出");
        style::modal_shell(cx, 440.)
            .child(
                style::modal_header(cx, style::icons::ALERT, title).child(
                    style::icon_button("close-x-btn", style::icons::CLOSE, cancel_label.clone())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.modal = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .child(
                style::modal_body().child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(detail),
                ),
            )
            .child(
                style::modal_footer(cx)
                    .child(
                        Button::new("close-cancel-btn")
                            .small()
                            .label(cancel_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("close-discard-btn")
                            .small()
                            .danger()
                            .label(discard_label)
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
                            .label(save_label)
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
        let title = self.tr("打开文件");
        let description =
            self.tr("选择 1–3 个输入文件；填写输出路径后点击「合并」，否则点击「比较」。");
        let close_tooltip = self.tr("关闭");
        let mut body = style::modal_body().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(description),
        );
        let select_label = self.tr("选择…");
        let clear_label = self.tr("清空");

        for slot in 0..3 {
            let path_label = state.slots[slot]
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| self.tr("未选择"));
            let present = state.slots[slot].is_some();
            body = body.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(cx.theme().muted)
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
                            .ghost()
                            .h(px(24.))
                            .label(select_label.clone())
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
                            .ghost()
                            .h(px(24.))
                            .label(clear_label.clone())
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
            .unwrap_or_else(|| self.tr("未选择（保存时再选）"));
        let output_present = state.output.is_some();
        body = body.child(
            h_flex()
                .gap_2()
                .items_center()
                .rounded_md()
                .px_2()
                .py_1()
                .bg(cx.theme().muted)
                .child(
                    div()
                        .w(px(24.))
                        .text_xs()
                        .font_medium()
                        .child(self.tr("输出")),
                )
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
                        .ghost()
                        .h(px(24.))
                        .label(select_label)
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
                        .ghost()
                        .h(px(24.))
                        .label(clear_label)
                        .disabled(!output_present)
                        .on_click(cx.listener(|this, _, _window, cx| {
                            if let Some(state) = this.open_modal.as_mut() {
                                state.output = None;
                            }
                            cx.notify();
                        })),
                ),
        );

        let recent: Vec<String> = self
            .settings
            .recent_inputs
            .iter()
            .take(8)
            .cloned()
            .collect();
        if !recent.is_empty() {
            let fg = cx.theme().foreground;
            let muted = cx.theme().muted_foreground;
            body = body
                .child(style::divider_h(cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(self.tr("最近文件（点击填入首个空槽）")),
                )
                .child(v_flex().gap_1().children(recent.into_iter().map(|path| {
                    style::menu_item(
                        fg,
                        muted,
                        format!("open-recent-{path}"),
                        style::icons::FILE,
                        path.clone(),
                        None,
                        false,
                    )
                    .on_click(
                        cx.listener(move |this, _, _window, cx| this.fill_open_slot(&path, cx)),
                    )
                })));
        }

        let cancel_label = self.tr("取消");
        let compare_label = self.tr("比较");
        let merge_label = self.tr("合并");
        style::modal_shell(cx, 640.)
            .child(style::modal_header(cx, style::icons::OPEN, title).child(
                style::icon_button("open-x-btn", style::icons::CLOSE, close_tooltip).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.open_modal = None;
                        this.focus.focus(window, cx);
                        cx.notify();
                    }),
                ),
            ))
            .child(body)
            .child(
                style::modal_footer(cx)
                    .child(
                        Button::new("open-cancel-btn")
                            .small()
                            .label(cancel_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_modal = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("open-compare-btn")
                            .small()
                            .outline()
                            .label(compare_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_open_modal(false, window, cx)
                            })),
                    )
                    .child(
                        Button::new("open-merge-btn")
                            .small()
                            .primary()
                            .label(merge_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.apply_open_modal(true, window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_options_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.tr("差异与显示选项");
        let description = self.tr("忽略选项改变行匹配并重新计算对齐/合并；显示选项仅影响绘制。");
        let close_label = self.tr("关闭");
        let reset_label = self.tr("恢复默认布局");
        let entity = cx.entity();
        let mut body = style::modal_body().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(description),
        );
        for (label, id, which, toggled) in [
            (
                self.tr("忽略大小写"),
                "opt-ignore-case-btn",
                0u8,
                self.settings.ignore_case,
            ),
            (
                self.tr("忽略数字"),
                "opt-ignore-numbers-btn",
                1u8,
                self.settings.ignore_numbers,
            ),
            (
                self.tr("忽略 C/C++ 注释"),
                "opt-ignore-comments-btn",
                2u8,
                self.settings.ignore_comments,
            ),
        ] {
            let switch_entity = entity.clone();
            body = body.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_xs().child(label.clone()))
                    .child(
                        Switch::new(id)
                            .small()
                            .checked(toggled)
                            .accessibility_label(label)
                            .on_click(move |_, window, cx| {
                                switch_entity.update(cx, |this, cx| {
                                    this.toggle_diff_option(which, window, cx)
                                });
                            }),
                    ),
            );
        }
        let toggle_rows = [
            (
                self.tr("显示空白字符（空格 · / Tab →）"),
                "opt-show-ws-chars-btn",
                self.show_whitespace_chars,
                0u8,
            ),
            (
                self.tr("高亮空白差异（摘要列/行底色）"),
                "opt-highlight-ws-btn",
                self.highlight_whitespace_delta,
                1,
            ),
            (
                self.tr("自动换行（长行折行）"),
                "opt-word-wrap-btn",
                self.word_wrap,
                2,
            ),
            (
                self.tr("显示行号"),
                "opt-line-numbers-btn",
                self.show_line_numbers,
                3,
            ),
            (
                self.tr("覆盖保存前生成 .orig 备份"),
                "opt-backup-btn",
                self.settings.create_backup_files,
                4,
            ),
            (
                self.tr("自动复制选区到剪贴板"),
                "opt-autocopy-btn",
                self.settings.auto_copy_selection,
                5,
            ),
            (
                self.tr("语法高亮"),
                "opt-syntax-highlight-btn",
                self.syntax_highlight,
                6,
            ),
        ];
        for (label, id, checked, which) in toggle_rows {
            let switch_entity = entity.clone();
            body = body.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_xs().child(label.clone()))
                    .child(
                        Switch::new(id)
                            .small()
                            .checked(checked)
                            .accessibility_label(label)
                            .on_click(move |_, window, cx| {
                                switch_entity.update(cx, |this, cx| match which {
                                    0 => this.toggle_whitespace(cx),
                                    1 => this.toggle_highlight_ws(cx),
                                    2 => this.toggle_word_wrap(cx),
                                    3 => this.toggle_line_numbers(cx),
                                    4 => {
                                        this.settings.create_backup_files =
                                            !this.settings.create_backup_files;
                                        this.settings.save();
                                        cx.notify();
                                    }
                                    5 => {
                                        this.settings.auto_copy_selection =
                                            !this.settings.auto_copy_selection;
                                        this.last_auto_copy_output = None;
                                        this.last_auto_copy_input = None;
                                        this.settings.save();
                                        cx.notify();
                                    }
                                    _ => this.toggle_syntax_highlight(cx),
                                });
                                let _ = window;
                            }),
                    ),
            );
        }
        body = body
            .child(style::divider_h(cx))
            .child(div().text_xs().font_medium().child(self.tr("布局与显示")))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_xs().child(self.tr("输入窗格方向")))
                    .child(
                        h_flex()
                            .p_1()
                            .rounded_lg()
                            .gap_1()
                            .bg(cx.theme().muted)
                            .child(
                                style::choice_button(
                                    Button::new("opt-split-side-btn")
                                        .small()
                                        .h(px(24.))
                                        .label(self.tr("并排")),
                                    self.settings.split_orientation == SplitOrientation::SideBySide,
                                )
                                .on_click(cx.listener(
                                    |this, _, _window, cx| {
                                        this.set_split_orientation(SplitOrientation::SideBySide, cx)
                                    },
                                )),
                            )
                            .child(
                                style::choice_button(
                                    Button::new("opt-split-stack-btn")
                                        .small()
                                        .h(px(24.))
                                        .label(self.tr("上下")),
                                    self.settings.split_orientation == SplitOrientation::Stacked,
                                )
                                .on_click(cx.listener(
                                    |this, _, _window, cx| {
                                        this.set_split_orientation(SplitOrientation::Stacked, cx)
                                    },
                                )),
                            ),
                    ),
            );
        if self.session.inputs.len() >= 2 {
            let mut group = h_flex().p_1().rounded_lg().gap_1().bg(cx.theme().muted);
            for side in 0..self.session.inputs.len().min(3) {
                let visible = !self.settings.pane_is_hidden(side);
                group = group.child(
                    style::choice_button(
                        Button::new(format!("opt-pane-{side}-btn"))
                            .small()
                            .h(px(24.))
                            .label(slot_letter(side)),
                        visible,
                    )
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.toggle_pane_visibility(side, cx)
                    })),
                );
            }
            body = body.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_xs().child(self.tr("显示输入窗格")))
                    .child(group),
            );
        }
        body = body
            .child(style::divider_h(cx))
            .child(div().text_xs().font_medium().child(self.tr("概览模式")))
            .child({
                let mut group = h_flex().p_1().rounded_lg().gap_1().bg(cx.theme().muted);
                for (mode, id) in [
                    (OverviewMode::Normal, "opt-overview-normal"),
                    (OverviewMode::Ab, "opt-overview-ab"),
                    (OverviewMode::Ac, "opt-overview-ac"),
                    (OverviewMode::Bc, "opt-overview-bc"),
                ] {
                    let mode_label = match mode {
                        OverviewMode::Normal => self.tr("标准"),
                        OverviewMode::Ab => "A↔B".to_owned(),
                        OverviewMode::Ac => "A↔C".to_owned(),
                        OverviewMode::Bc => "B↔C".to_owned(),
                    };
                    group = group.child(
                        style::choice_button(
                            Button::new(id).small().h(px(24.)).label(mode_label),
                            self.overview_mode == mode,
                        )
                        .on_click(cx.listener(
                            move |this, _, _window, cx| {
                                this.overview_mode = mode;
                                cx.notify();
                            },
                        )),
                    );
                }
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().text_xs().child(self.tr("概览条显示")))
                    .child(group)
            });

        style::modal_shell(cx, 540.)
            .child(
                style::modal_header(cx, style::icons::OPTIONS, title).child(
                    style::icon_button("options-x-btn", style::icons::CLOSE, close_label.clone())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.modal = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .child(body)
            .child(
                style::modal_footer(cx)
                    .child(
                        style::label_button(
                            "opt-reset-layout-btn",
                            style::icons::RESET,
                            reset_label.clone(),
                            reset_label,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.reset_layout(window, cx))),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("options-close-btn")
                            .small()
                            .primary()
                            .label(close_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_confirm_modified(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let title = self.tr("输出已修改");
        let detail = self.tr(
            "当前合并结果包含手动选择或编辑，继续将执行该操作，可能改变或重置这些修改。是否继续？",
        );
        let cancel_label = self.tr("取消");
        let continue_label = self.tr("继续");
        style::modal_shell(cx, 440.)
            .child(
                style::modal_header(cx, style::icons::ALERT, title).child(
                    style::icon_button("confirm-x-btn", style::icons::CLOSE, cancel_label.clone())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cancel_pending_confirmation();
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .child(
                style::modal_body().child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(detail),
                ),
            )
            .child(
                style::modal_footer(cx)
                    .child(
                        Button::new("confirm-cancel-btn")
                            .small()
                            .label(cancel_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.cancel_pending_confirmation();
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("confirm-continue-btn")
                            .small()
                            .primary()
                            .label(continue_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let Some(Modal::ConfirmModified { action, return_to }) =
                                    this.modal.take()
                                else {
                                    return;
                                };
                                this.execute(action, window, cx);
                                this.modal = return_to.map(|modal| *modal);
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_line_ending_confirm(&mut self, path: PathBuf, cx: &mut Context<Self>) -> AnyElement {
        let ending = self.session.output_settings.line_ending.label();
        let detail = self.session.line_ending_conflict_detail();
        let title = self.tr("输入行尾不一致");
        let cancel_label = self.tr("取消");
        let confirm_label = self.trf("按 %{ending} 保存", &[("ending", ending)]);
        let note = self.tr("如需其他行尾，请取消后在输出栏选择行尾再保存。");
        style::modal_shell(cx, 460.)
            .child(style::modal_header(cx, style::icons::ALERT, title).child(
                style::icon_button("le-x-btn", style::icons::CLOSE, cancel_label.clone()).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.modal = None;
                        this.focus.focus(window, cx);
                        cx.notify();
                    }),
                ),
            ))
            .child(
                style::modal_body()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(self.trf(
                                "输入行尾：%{detail}。当前按 %{ending} 保存到 %{path}。",
                                &[
                                    ("detail", &detail),
                                    ("ending", ending),
                                    ("path", &path.display().to_string()),
                                ],
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(note),
                    ),
            )
            .child(
                style::modal_footer(cx)
                    .child(
                        Button::new("le-save-cancel-btn")
                            .small()
                            .label(cancel_label)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("le-save-confirm-btn")
                            .small()
                            .primary()
                            .label(confirm_label)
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

    fn render_find_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let count = format!(
            "{}/{}",
            self.find_index.map(|index| index + 1).unwrap_or(0),
            self.find_hits.len()
        );
        let muted = cx.theme().muted_foreground;
        let prev_tooltip = format!("{} ({})", self.tr("上一个"), self.key_hint("find_prev"));
        let next_tooltip = format!("{} ({})", self.tr("下一个"), self.key_hint("find_next"));
        h_flex()
            .h(px(style::FIND_BAR_HEIGHT))
            .flex_none()
            .px_3()
            .gap_1()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted)
            .child(Input::new(&self.find_input).w(px(260.)).prefix(style::icon(
                style::icons::SEARCH,
                muted,
                14.,
            )))
            .child(
                style::choice_button(
                    Button::new("find-case-btn")
                        .small()
                        .h(px(24.))
                        .label("Aa")
                        .tooltip(self.tr("区分大小写")),
                    self.find_case,
                )
                .on_click(cx.listener(|this, _, _window, cx| this.toggle_find_case(cx))),
            )
            .child(style::pill(count, muted, style::tint(muted, 0.10)))
            .child(
                style::icon_button("find-prev-btn", style::icons::PREV_DELTA, prev_tooltip)
                    .on_click(cx.listener(|this, _, _window, cx| this.find_next(-1, cx))),
            )
            .child(
                style::icon_button("find-next-btn", style::icons::NEXT_DELTA, next_tooltip)
                    .on_click(cx.listener(|this, _, _window, cx| this.find_next(1, cx))),
            )
            .child(div().flex_1())
            .child(
                style::icon_button("find-close-btn", style::icons::CLOSE, self.tr("关闭"))
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            )
            .into_any_element()
    }

    fn open_stats(&mut self, cx: &mut Context<Self>) {
        if self.modal_open() {
            return;
        }
        self.modal = Some(Modal::Stats);
        cx.notify();
    }

    fn settings_tab_button(
        &self,
        tab: SettingsTab,
        id: &'static str,
        label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.settings_tab == tab;
        style::choice_button(Button::new(id).small().h(px(28.)).label(label), active)
            .on_click(cx.listener(move |this, _, _window, cx| {
                this.settings_tab = tab;
                this.capturing_shortcut = None;
                if tab == SettingsTab::Git {
                    this.refresh_git_status(cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn render_settings_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let language = self.settings.language.clone();
        let tabs = vec![
            self.settings_tab_button(
                SettingsTab::Appearance,
                "settings-tab-appearance",
                translate(&language, "外观"),
                cx,
            ),
            self.settings_tab_button(
                SettingsTab::Editor,
                "settings-tab-editor",
                translate(&language, "编辑"),
                cx,
            ),
            self.settings_tab_button(
                SettingsTab::Colors,
                "settings-tab-colors",
                translate(&language, "颜色"),
                cx,
            ),
            self.settings_tab_button(
                SettingsTab::DiffMerge,
                "settings-tab-diff-merge",
                translate(&language, "差异与合并"),
                cx,
            ),
            self.settings_tab_button(SettingsTab::Git, "settings-tab-git", "Git".to_owned(), cx),
            self.settings_tab_button(
                SettingsTab::Shortcuts,
                "settings-tab-shortcuts",
                translate(&language, "快捷键"),
                cx,
            ),
            self.settings_tab_button(
                SettingsTab::Recent,
                "settings-tab-recent",
                translate(&language, "最近与重置"),
                cx,
            ),
        ];

        let body = match self.settings_tab {
            SettingsTab::Appearance => self.render_settings_appearance(&language, cx),
            SettingsTab::Editor => self.render_settings_editor(&language, cx),
            SettingsTab::Colors => self.render_settings_colors(&language, cx),
            SettingsTab::DiffMerge => self.render_settings_merge(&language, cx),
            SettingsTab::Git => self.render_settings_git(&language, cx),
            SettingsTab::Shortcuts => self.render_settings_shortcuts(&language, cx),
            SettingsTab::Recent => self.render_settings_recent(&language, cx),
        };

        let reset_label = translate(&language, "恢复默认设置");
        let reset_layout_label = translate(&language, "重置窗口与分栏");
        let close_label = translate(&language, "关闭");
        let footer = style::modal_footer(cx)
            .child(
                style::label_button(
                    "settings-reset-btn",
                    style::icons::RESET,
                    reset_label.clone(),
                    reset_label,
                )
                .on_click(cx.listener(|this, _, window, cx| this.reset_all_settings(window, cx))),
            )
            .child(
                style::label_button(
                    "settings-reset-layout-btn",
                    style::icons::RESET,
                    reset_layout_label.clone(),
                    reset_layout_label,
                )
                .on_click(cx.listener(|this, _, window, cx| this.reset_layout(window, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("settings-close-btn")
                    .small()
                    .primary()
                    .label(close_label.clone())
                    .on_click(cx.listener(|this, _, window, cx| this.close_settings(window, cx))),
            );

        let header = style::modal_header(cx, style::icons::SETTINGS, translate(&language, "设置"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(translate(
                        &language,
                        "外观/编辑/差异选项即时生效；快捷键在重启后生效",
                    )),
            )
            .child(
                style::icon_button("settings-x-btn", style::icons::CLOSE, close_label)
                    .on_click(cx.listener(|this, _, window, cx| this.close_settings(window, cx))),
            );

        style::modal_shell(cx, 780.)
            .h(px(640.))
            .child(header)
            .child(
                h_flex().px_4().py_2().items_center().child(
                    h_flex()
                        .p_1()
                        .rounded_lg()
                        .gap_1()
                        .bg(cx.theme().muted)
                        .children(tabs),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .px_4()
                    .py_3()
                    .overflow_hidden()
                    .child(body),
            )
            .child(footer)
            .into_any_element()
    }

    fn render_settings_appearance(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = v_flex().gap_2();
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(130.))
                        .text_xs()
                        .child(translate(language, "主题")),
                )
                .child(
                    h_flex()
                        .p_1()
                        .rounded_lg()
                        .gap_1()
                        .bg(cx.theme().muted)
                        .child(
                            style::choice_button(
                                Button::new("settings-theme-system")
                                    .small()
                                    .h(px(24.))
                                    .label(translate(language, "跟随系统")),
                                self.settings.theme == ThemePref::System,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.set_theme_pref(ThemePref::System, window, cx)
                                },
                            )),
                        )
                        .child(
                            style::choice_button(
                                Button::new("settings-theme-light")
                                    .small()
                                    .h(px(24.))
                                    .label(translate(language, "亮")),
                                self.settings.theme == ThemePref::Light,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.set_theme_pref(ThemePref::Light, window, cx)
                                },
                            )),
                        )
                        .child(
                            style::choice_button(
                                Button::new("settings-theme-dark")
                                    .small()
                                    .h(px(24.))
                                    .label(translate(language, "暗")),
                                self.settings.theme == ThemePref::Dark,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.set_theme_pref(ThemePref::Dark, window, cx)
                                },
                            )),
                        ),
                ),
        );
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(130.))
                        .text_xs()
                        .child(translate(language, "界面语言")),
                )
                .child(
                    h_flex()
                        .p_1()
                        .rounded_lg()
                        .gap_1()
                        .bg(cx.theme().muted)
                        .child(
                            style::choice_button(
                                Button::new("settings-lang-zh")
                                    .small()
                                    .h(px(24.))
                                    .label(translate(language, "中文")),
                                self.settings.language == "zh-CN",
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| this.set_language("zh-CN", window, cx),
                            )),
                        )
                        .child(
                            style::choice_button(
                                Button::new("settings-lang-en")
                                    .small()
                                    .h(px(24.))
                                    .label("English"),
                                self.settings.language == "en",
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| this.set_language("en", window, cx),
                            )),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(translate(language, "切换后立即生效")),
                ),
        );
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(130.))
                        .text_xs()
                        .child(translate(language, "字体族")),
                )
                .child(Input::new(&self.settings_font_input).w(px(280.))),
        );
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(130.))
                        .text_xs()
                        .child(translate(language, "字号 (8–18)")),
                )
                .child(Input::new(&self.settings_font_size_input).w(px(90.))),
        );
        panel.into_any_element()
    }

    fn render_settings_colors(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let mut panel = v_flex().gap_2().pb_3();
        panel = panel.child(
            div()
                .text_xs()
                .font_medium()
                .child(translate(language, "自定义颜色（#RRGGBB 或 #RRGGBBAA）")),
        );
        for (idx, key) in COLOR_KEYS.iter().enumerate() {
            let swatch = self
                .settings
                .custom_colors
                .get(*key)
                .and_then(|value| paint::parse_hex_color(value))
                .unwrap_or_else(|| cx.theme().border);
            panel = panel.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(130.))
                            .text_xs()
                            .child(translate(language, COLOR_LABELS[idx])),
                    )
                    .child(Input::new(&self.settings_color_inputs[idx]).w(px(140.)))
                    .child(
                        div()
                            .size(px(22.))
                            .rounded_md()
                            .bg(swatch)
                            .border_1()
                            .border_color(cx.theme().border),
                    )
                    .child(
                        Button::new(format!("settings-color-reset-{key}"))
                            .small()
                            .label(translate(language, "默认"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.settings.custom_colors.remove(*key);
                                this.settings.save();
                                this.settings_color_inputs[idx]
                                    .update(cx, |state, cx| state.set_value("", window, cx));
                                cx.notify();
                            })),
                    ),
            );
        }
        div()
            .id("settings-colors-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(panel)
            .into_any_element()
    }

    fn render_settings_editor(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        let mut panel = v_flex().gap_2();

        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "自动换行"),
            "settings-word-wrap-btn",
            self.settings.word_wrap,
            move |_, _, cx| {
                e.update(cx, |this, cx| this.toggle_word_wrap(cx));
            },
        ));
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "显示行号"),
            "settings-line-numbers-btn",
            self.settings.show_line_numbers,
            move |_, _, cx| {
                e.update(cx, |this, cx| this.toggle_line_numbers(cx));
            },
        ));
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "语法高亮"),
            "settings-syntax-highlight-btn",
            self.syntax_highlight,
            move |_, _, cx| {
                e.update(cx, |this, cx| this.toggle_syntax_highlight(cx));
            },
        ));
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "显示空白字符"),
            "settings-whitespace-btn",
            self.settings.show_whitespace_chars,
            move |_, _, cx| {
                e.update(cx, |this, cx| this.toggle_whitespace(cx));
            },
        ));
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "高亮空白差异"),
            "settings-highlight-ws-btn",
            self.settings.highlight_whitespace_delta,
            move |_, _, cx| {
                e.update(cx, |this, cx| this.toggle_highlight_ws(cx));
            },
        ));
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(220.))
                        .text_xs()
                        .child(translate(language, "输入窗格方向")),
                )
                .child(
                    h_flex()
                        .p_1()
                        .rounded_lg()
                        .gap_1()
                        .bg(cx.theme().muted)
                        .child(
                            style::choice_button(
                                Button::new("settings-split-side-btn")
                                    .small()
                                    .h(px(24.))
                                    .label(translate(language, "并排")),
                                self.settings.split_orientation == SplitOrientation::SideBySide,
                            )
                            .on_click(cx.listener(
                                |this, _, _window, cx| {
                                    this.set_split_orientation(SplitOrientation::SideBySide, cx)
                                },
                            )),
                        )
                        .child(
                            style::choice_button(
                                Button::new("settings-split-stack-btn")
                                    .small()
                                    .h(px(24.))
                                    .label(translate(language, "上下")),
                                self.settings.split_orientation == SplitOrientation::Stacked,
                            )
                            .on_click(cx.listener(
                                |this, _, _window, cx| {
                                    this.set_split_orientation(SplitOrientation::Stacked, cx)
                                },
                            )),
                        ),
                ),
        );
        if self.session.inputs.len() >= 2 {
            let mut group = h_flex().p_1().rounded_lg().gap_1().bg(cx.theme().muted);
            for side in 0..self.session.inputs.len().min(3) {
                let visible = !self.settings.pane_is_hidden(side);
                group = group.child(
                    style::choice_button(
                        Button::new(format!("settings-pane-{side}-btn"))
                            .small()
                            .h(px(24.))
                            .label(slot_letter(side)),
                        visible,
                    )
                    .on_click(cx.listener(move |this, _, _window, cx| {
                        this.toggle_pane_visibility(side, cx)
                    })),
                );
            }
            panel = panel.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .w(px(220.))
                            .text_xs()
                            .child(translate(language, "显示输入窗格")),
                    )
                    .child(group),
            );
        }
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(220.))
                        .text_xs()
                        .child(translate(language, "Tab 宽度 (1–16)")),
                )
                .child(Input::new(&self.settings_tab_size_input).w(px(90.))),
        );
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "Tab 插入空格"),
            "settings-replace-tabs-btn",
            self.settings.replace_tabs,
            move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.settings.replace_tabs = !this.settings.replace_tabs;
                    this.settings.save();
                    cx.notify();
                });
            },
        ));
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "自动缩进"),
            "settings-auto-indent-btn",
            self.settings.auto_indentation,
            move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.settings.auto_indentation = !this.settings.auto_indentation;
                    this.settings.save();
                    cx.notify();
                });
            },
        ));
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "自动复制选区到剪贴板"),
            "settings-autocopy-btn",
            self.settings.auto_copy_selection,
            move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.settings.auto_copy_selection = !this.settings.auto_copy_selection;
                    this.last_auto_copy_input = None;
                    this.last_auto_copy_output = None;
                    this.settings.save();
                    cx.notify();
                });
            },
        ));
        let e = entity;
        panel = panel.child(style::setting_switch_row(
            translate(language, "覆盖保存前生成 .orig 备份"),
            "settings-backup-btn",
            self.settings.create_backup_files,
            move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.settings.create_backup_files = !this.settings.create_backup_files;
                    this.settings.save();
                    cx.notify();
                });
            },
        ));
        panel.into_any_element()
    }

    fn render_settings_merge(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let ws_label = |value: u8| -> String {
            match value {
                1 => "A".to_owned(),
                2 => "B".to_owned(),
                3 => "C".to_owned(),
                _ => translate(language, "关闭"),
            }
        };
        let entity = cx.entity();
        let mut panel = v_flex().gap_2();

        for (which, label, enabled, id) in [
            (
                0u8,
                translate(language, "忽略大小写"),
                self.settings.ignore_case,
                "settings-ignore-case-btn",
            ),
            (
                1,
                translate(language, "忽略数字"),
                self.settings.ignore_numbers,
                "settings-ignore-numbers-btn",
            ),
            (
                2,
                translate(language, "忽略 C/C++ 注释"),
                self.settings.ignore_comments,
                "settings-ignore-comments-btn",
            ),
        ] {
            let e = entity.clone();
            panel = panel.child(style::setting_switch_row(
                label,
                id,
                enabled,
                move |_, window, cx| {
                    e.update(cx, |this, cx| {
                        this.toggle_diff_option_in_settings(which, window, cx)
                    });
                },
            ));
        }
        let e = entity.clone();
        panel = panel.child(style::setting_switch_row(
            translate(language, "自动前进"),
            "settings-auto-advance-btn",
            self.settings.auto_advance,
            move |_, _, cx| {
                e.update(cx, |this, cx| this.toggle_auto_advance(cx));
            },
        ));
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(220.))
                        .text_xs()
                        .child(translate(language, "自动前进延迟 (0–2000 ms)")),
                )
                .child(
                    Button::new("settings-delay-dec")
                        .small()
                        .ghost()
                        .h(px(24.))
                        .label("-")
                        .on_click(
                            cx.listener(|this, _, _window, cx| this.adjust_advance_delay(-50, cx)),
                        ),
                )
                .child(
                    div()
                        .w(px(80.))
                        .text_xs()
                        .child(format!("{} ms", self.settings.auto_advance_delay_ms)),
                )
                .child(
                    Button::new("settings-delay-inc")
                        .small()
                        .ghost()
                        .h(px(24.))
                        .label("+")
                        .on_click(
                            cx.listener(|this, _, _window, cx| this.adjust_advance_delay(50, cx)),
                        ),
                ),
        );
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(220.))
                        .text_xs()
                        .child(translate(language, "两文件空白冲突默认来源")),
                )
                .child(
                    Button::new("settings-ws2-btn")
                        .small()
                        .ghost()
                        .h(px(24.))
                        .label(ws_label(self.settings.white_space_2file_default))
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.cycle_whitespace_default(false, cx)
                        })),
                ),
        );
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(220.))
                        .text_xs()
                        .child(translate(language, "三路空白冲突默认来源")),
                )
                .child(
                    Button::new("settings-ws3-btn")
                        .small()
                        .ghost()
                        .h(px(24.))
                        .label(ws_label(self.settings.white_space_3file_default))
                        .on_click(cx.listener(|this, _, _window, cx| {
                            this.cycle_whitespace_default(true, cx)
                        })),
                ),
        );
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(220.))
                        .text_xs()
                        .child(translate(language, "正则自动合并表达式")),
                )
                .child(
                    Input::new(&self.settings_regex_input)
                        .w(px(280.))
                        .prefix(style::icon(
                            style::icons::REGEX,
                            cx.theme().muted_foreground,
                            14.,
                        )),
                ),
        );
        let e = entity;
        panel = panel.child(style::setting_switch_row(
            translate(language, "合并开始时运行正则自动合并"),
            "settings-regex-start-btn",
            self.settings.regex_on_merge_start,
            move |_, _, cx| {
                e.update(cx, |this, cx| {
                    this.settings.regex_on_merge_start = !this.settings.regex_on_merge_start;
                    this.settings.save();
                    cx.notify();
                });
            },
        ));
        panel.into_any_element()
    }

    fn git_candidate_dir(&self) -> Option<PathBuf> {
        self.session.inputs.iter().find_map(|slot| {
            let InputOrigin::File(path) = &slot.origin else {
                return None;
            };
            let dir = if path.is_dir() {
                path.clone()
            } else {
                path.parent()?.to_path_buf()
            };
            dir.exists().then_some(dir)
        })
    }

    fn refresh_git_status(&mut self, cx: &mut Context<Self>) {
        self.git_generation = self.git_generation.wrapping_add(1);
        let generation = self.git_generation;
        self.git_pending = true;
        let program = self.git_backend.program.clone();
        let scope = self.git_scope;
        let override_backend = if self.git_backend.target.is_file() {
            Some(self.git_backend.clone())
        } else {
            None
        };
        let candidate_dir = self.git_candidate_dir();
        let task = cx.background_spawn(async move {
            let repo_root = candidate_dir
                .and_then(|dir| GitConfigBackend::detect_repo_root(&program, &dir).ok());
            if let Some(backend) = override_backend {
                let status = backend.inspect();
                return (repo_root, backend, status);
            }
            let backend = match scope {
                GitScope::Global => GitConfigBackend::new(program, GitTarget::Global),
                GitScope::Local => match repo_root.clone() {
                    Some(root) => GitConfigBackend::new(program, GitTarget::Local(root)),
                    None => {
                        let probe =
                            GitConfigBackend::new(program.clone(), GitTarget::Global).inspect();
                        let mut status = GitIntegrationStatus {
                            git_available: probe.git_available,
                            git_version: probe.git_version,
                            error: Some("未检测到 Git 仓库".to_owned()),
                            ..Default::default()
                        };
                        if !status.git_available && probe.error.is_some() {
                            status.error = probe.error;
                        }
                        return (
                            repo_root,
                            GitConfigBackend::new(program, GitTarget::Global),
                            status,
                        );
                    }
                },
            };
            let status = backend.inspect();
            (repo_root, backend, status)
        });
        cx.spawn(async move |weak, cx| {
            let (repo_root, backend, status) = task.await;
            let _ = weak.update(cx, |this, cx| {
                if this.git_generation != generation {
                    return;
                }
                this.git_pending = false;
                this.git_repo_root = repo_root;
                this.git_backend = backend;
                this.git_status = Some(status);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn set_git_scope(&mut self, scope: GitScope, cx: &mut Context<Self>) {
        if self.git_scope == scope || self.git_pending {
            return;
        }
        if scope == GitScope::Local && self.git_repo_root.is_none() {
            return;
        }
        self.git_scope = scope;
        self.refresh_git_status(cx);
    }

    fn run_git_operation(&mut self, operation: GitOperation, cx: &mut Context<Self>) {
        if self.git_pending {
            return;
        }
        let executable = if matches!(
            operation,
            GitOperation::InstallDiff | GitOperation::InstallMerge
        ) {
            match std::env::current_exe() {
                Ok(path) => Some(path),
                Err(error) => {
                    let message = error.to_string();
                    self.toast = Some(self.trf("Git 配置失败：%{error}", &[("error", &message)]));
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        self.git_generation = self.git_generation.wrapping_add(1);
        let generation = self.git_generation;
        self.git_pending = true;
        let backend = self.git_backend.clone();
        let task = cx.background_spawn(async move {
            match operation {
                GitOperation::InstallDiff => backend.install_diff(
                    executable
                        .as_deref()
                        .ok_or_else(|| "missing executable path".to_owned())?,
                )?,
                GitOperation::UninstallDiff => backend.uninstall_diff()?,
                GitOperation::InstallMerge => backend.install_merge(
                    executable
                        .as_deref()
                        .ok_or_else(|| "missing executable path".to_owned())?,
                )?,
                GitOperation::UninstallMerge => backend.uninstall_merge()?,
            }
            Ok::<_, String>(backend.inspect())
        });
        cx.spawn(async move |weak, cx| {
            let result = task.await;
            let _ = weak.update(cx, |this, cx| {
                if this.git_generation != generation {
                    return;
                }
                this.git_pending = false;
                match result {
                    Ok(status) => {
                        let status_error = status.error.clone();
                        this.git_status = Some(status);
                        this.toast = Some(if let Some(error) = status_error {
                            this.trf("Git 配置失败：%{error}", &[("error", &error)])
                        } else {
                            match operation {
                                GitOperation::InstallDiff => this.tr("Git diff 配置已更新"),
                                GitOperation::UninstallDiff => this.tr("Git diff 配置已移除"),
                                GitOperation::InstallMerge => this.tr("Git merge 配置已更新"),
                                GitOperation::UninstallMerge => this.tr("Git merge 配置已移除"),
                            }
                        });
                    }
                    Err(error) => {
                        this.toast = Some(this.trf("Git 配置失败：%{error}", &[("error", &error)]));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn render_settings_git(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        let mut panel = v_flex().gap_3();
        panel = panel.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(translate(
                    language,
                    "独立配置 diff 与 merge；只写入所选工具的 rdiff 与 GUI 相关键。",
                )),
        );

        let global_label = translate(language, "全局");
        let local_label = translate(language, "当前仓库");
        let local_disabled = self.git_pending || self.git_repo_root.is_none();
        let scope_detail = match self.git_scope {
            GitScope::Global => translate(language, "写入全局 Git 配置"),
            GitScope::Local => match &self.git_repo_root {
                Some(root) => root.display().to_string(),
                None => translate(language, "未检测到 Git 仓库（请先打开仓库内文件）"),
            },
        };
        let e_global = entity.clone();
        let e_local = entity.clone();
        let global_btn = style::choice_button(
            Button::new("settings-git-scope-global")
                .small()
                .h(px(26.))
                .label(global_label.clone()),
            self.git_scope == GitScope::Global,
        )
        .on_click(move |_, _window, cx| {
            e_global.update(cx, |this, cx| this.set_git_scope(GitScope::Global, cx));
        });
        let local_btn = style::choice_button(
            Button::new("settings-git-scope-local")
                .small()
                .h(px(26.))
                .label(local_label.clone()),
            self.git_scope == GitScope::Local,
        )
        .disabled(local_disabled)
        .on_click(move |_, _window, cx| {
            e_local.update(cx, |this, cx| this.set_git_scope(GitScope::Local, cx));
        });
        panel = panel.child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(130.))
                        .text_xs()
                        .child(translate(language, "作用域")),
                )
                .child(h_flex().gap_1().child(global_btn).child(local_btn))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .truncate()
                        .child(scope_detail),
                ),
        );

        let status = self.git_status.as_ref();
        let git_available = status.map(|item| item.git_available).unwrap_or(false);
        let pending_label = translate(language, "处理中…");
        let not_checked = translate(language, "尚未检测");
        let unavailable = translate(language, "不可用");
        let not_set = translate(language, "未设置");
        let configured = translate(language, "已配置");
        let not_configured = translate(language, "未配置");
        let enabled_label = translate(language, "已启用");
        let git_version = if let Some(item) = status {
            if item.git_available {
                item.git_version.clone().unwrap_or_else(|| "git".to_owned())
            } else {
                unavailable.clone()
            }
        } else if self.git_pending {
            pending_label.clone()
        } else {
            not_checked.clone()
        };
        let tool_pair = |normal: Option<&str>, gui: Option<&str>| {
            format!(
                "{} / {}",
                normal.unwrap_or(not_set.as_str()),
                gui.unwrap_or(not_set.as_str())
            )
        };
        let diff_tool = status
            .map(|item| {
                tool_pair(
                    item.default_diff_tool.as_deref(),
                    item.default_gui_diff_tool.as_deref(),
                )
            })
            .unwrap_or_else(|| tool_pair(None, None));
        let merge_tool = status
            .map(|item| {
                tool_pair(
                    item.default_merge_tool.as_deref(),
                    item.default_gui_merge_tool.as_deref(),
                )
            })
            .unwrap_or_else(|| tool_pair(None, None));
        let diff_cmd = if status.map(|item| item.diff_cmd.is_some()).unwrap_or(false) {
            configured.clone()
        } else {
            not_configured.clone()
        };
        let merge_cmd = if status.map(|item| item.merge_cmd.is_some()).unwrap_or(false) {
            configured.clone()
        } else {
            not_configured.clone()
        };
        let trust_exit_code = if status.map(|item| item.trust_exit_code).unwrap_or(false) {
            enabled_label.clone()
        } else {
            not_configured.clone()
        };
        let executable_path = std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| translate(language, "无法读取当前可执行文件路径"));
        let label_color = cx.theme().muted_foreground;
        let value_color = cx.theme().foreground;
        let border_color = cx.theme().border;
        let card_bg = cx.theme().muted.opacity(0.25);
        let info_row = |label: String, value: String| {
            h_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .w(px(200.))
                        .flex_none()
                        .text_xs()
                        .text_color(label_color)
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_xs()
                        .text_color(value_color)
                        .truncate()
                        .child(value),
                )
        };
        let mut info = v_flex()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .child(info_row(translate(language, "Git 版本"), git_version))
            .child(info_row(translate(language, "可执行文件"), executable_path));
        if let Some(error) = status.and_then(|item| item.error.clone()) {
            info = info.child(div().text_xs().text_color(cx.theme().danger).child(error));
        }
        panel = panel.child(info);

        let tool_row = |label: String, value: String| {
            v_flex()
                .gap_1()
                .child(div().text_xs().text_color(label_color).child(label))
                .child(
                    div()
                        .text_xs()
                        .text_color(value_color)
                        .truncate()
                        .child(value),
                )
        };
        let has_diff = status
            .map(|item| {
                item.diff_ready()
                    || item.diff_cmd.is_some()
                    || item.default_diff_tool.as_deref() == Some(crate::git_integration::TOOL_NAME)
                    || item.default_gui_diff_tool.as_deref()
                        == Some(crate::git_integration::TOOL_NAME)
            })
            .unwrap_or(false);
        let has_merge = status
            .map(|item| {
                item.merge_ready()
                    || item.merge_cmd.is_some()
                    || item.trust_exit_code
                    || item.default_merge_tool.as_deref() == Some(crate::git_integration::TOOL_NAME)
                    || item.default_gui_merge_tool.as_deref()
                        == Some(crate::git_integration::TOOL_NAME)
            })
            .unwrap_or(false);

        let e_install_diff = entity.clone();
        let e_uninstall_diff = entity.clone();
        let e_install_merge = entity.clone();
        let e_uninstall_merge = entity.clone();
        let diff_card = v_flex()
            .flex_1()
            .min_w(px(0.))
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .child(
                div()
                    .text_sm()
                    .font_medium()
                    .child(translate(language, "Git diff 工具")),
            )
            .child(tool_row("diff.tool / diff.guitool".to_owned(), diff_tool))
            .child(tool_row(translate(language, "rdiff diff 命令"), diff_cmd))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("settings-git-install-diff-btn")
                            .small()
                            .primary()
                            .h(px(28.))
                            .label(translate(language, "设为 Git diff 工具"))
                            .disabled(self.git_pending || !git_available)
                            .on_click(move |_, _window, cx| {
                                e_install_diff.update(cx, |this, cx| {
                                    this.run_git_operation(GitOperation::InstallDiff, cx)
                                });
                            }),
                    )
                    .child(
                        Button::new("settings-git-uninstall-diff-btn")
                            .small()
                            .ghost()
                            .h(px(28.))
                            .label(translate(language, "移除 diff 配置"))
                            .disabled(self.git_pending || !git_available || !has_diff)
                            .on_click(move |_, _window, cx| {
                                e_uninstall_diff.update(cx, |this, cx| {
                                    this.run_git_operation(GitOperation::UninstallDiff, cx)
                                });
                            }),
                    ),
            );
        let merge_card = v_flex()
            .flex_1()
            .min_w(px(0.))
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(border_color)
            .bg(card_bg)
            .child(
                div()
                    .text_sm()
                    .font_medium()
                    .child(translate(language, "Git merge 工具")),
            )
            .child(tool_row(
                "merge.tool / merge.guitool".to_owned(),
                merge_tool,
            ))
            .child(tool_row(translate(language, "rdiff merge 命令"), merge_cmd))
            .child(tool_row(
                "mergetool.rdiff.trustExitCode".to_owned(),
                trust_exit_code,
            ))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("settings-git-install-merge-btn")
                            .small()
                            .primary()
                            .h(px(28.))
                            .label(translate(language, "设为 Git merge 工具"))
                            .disabled(self.git_pending || !git_available)
                            .on_click(move |_, _window, cx| {
                                e_install_merge.update(cx, |this, cx| {
                                    this.run_git_operation(GitOperation::InstallMerge, cx)
                                });
                            }),
                    )
                    .child(
                        Button::new("settings-git-uninstall-merge-btn")
                            .small()
                            .ghost()
                            .h(px(28.))
                            .label(translate(language, "移除 merge 配置"))
                            .disabled(self.git_pending || !git_available || !has_merge)
                            .on_click(move |_, _window, cx| {
                                e_uninstall_merge.update(cx, |this, cx| {
                                    this.run_git_operation(GitOperation::UninstallMerge, cx)
                                });
                            }),
                    ),
            );
        panel = panel.child(
            h_flex()
                .gap_3()
                .items_stretch()
                .child(diff_card)
                .child(merge_card),
        );

        let refresh_label = translate(language, "刷新状态");
        let e_refresh = entity;
        let mut actions = h_flex().gap_2().items_center().child(
            style::label_button(
                "settings-git-refresh-btn",
                style::icons::RELOAD,
                refresh_label.clone(),
                refresh_label,
            )
            .disabled(self.git_pending)
            .on_click(move |_, _window, cx| {
                e_refresh.update(cx, |this, cx| this.refresh_git_status(cx));
            }),
        );
        if self.git_pending {
            actions = actions.child(
                div()
                    .text_xs()
                    .text_color(label_color)
                    .child(pending_label.clone()),
            );
        }
        panel = panel.child(actions);
        panel = panel.child(div().text_xs().text_color(label_color).child(translate(
            language,
            "仅管理 rdiff 相关 Git 键（含 GUI 工具配置）；不修改其他工具或提示设置。",
        )));
        panel.into_any_element()
    }

    fn render_settings_shortcuts(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let entries = crate::shortcuts::SHORTCUTS;
        let half = entries.len().div_ceil(2);
        let mut columns = Vec::new();
        for slice in [&entries[..half], &entries[half..]] {
            let mut column = v_flex().flex_1().gap_1();
            for def in slice {
                let capturing = self.capturing_shortcut.as_deref() == Some(def.id);
                let key_label = if capturing {
                    translate(language, "按下快捷键…")
                } else {
                    display_keystroke(&crate::shortcuts::effective_keystroke(
                        def.id,
                        &self.settings.shortcuts,
                    ))
                };
                let action_id = def.id.to_owned();
                let action_id_reset = def.id.to_owned();
                column = column.child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            div()
                                .w(px(130.))
                                .text_xs()
                                .truncate()
                                .child(translate(language, def.label)),
                        )
                        .child(
                            style::choice_button(
                                Button::new(format!("shortcut-key-{}", def.id))
                                    .small()
                                    .outline()
                                    .h(px(24.))
                                    .label(key_label),
                                capturing,
                            )
                            .on_click(cx.listener(
                                move |this, _, _window, cx| {
                                    this.capturing_shortcut = Some(action_id.clone());
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            Button::new(format!("shortcut-reset-{}", def.id))
                                .small()
                                .ghost()
                                .h(px(24.))
                                .label(translate(language, "默认"))
                                .on_click(cx.listener(move |this, _, _window, cx| {
                                    this.reset_shortcut(&action_id_reset, cx)
                                })),
                        ),
                );
            }
            columns.push(column);
        }
        let grid = h_flex()
            .gap_4()
            .items_start()
            .child(columns.remove(0))
            .child(columns.remove(0));
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(translate(
                        language,
                        "点击按键按钮后按下新组合；修改保存在设置中，重启 rdiff 后生效。",
                    )),
            )
            .child(grid)
            .into_any_element()
    }

    fn render_settings_recent(&mut self, language: &str, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let list_column = |title: String, items: &[String]| {
            let mut column = v_flex().flex_1().gap_1();
            column = column.child(div().text_xs().font_medium().child(title));
            if items.is_empty() {
                column = column.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(translate(language, "（无）")),
                );
            }
            for item in items.iter().take(9) {
                column = column.child(div().w(px(340.)).text_xs().truncate().child(item.clone()));
            }
            if items.len() > 9 {
                column = column.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(format!("… +{}", items.len() - 9)),
                );
            }
            column.into_any_element()
        };
        let inputs = list_column(
            format!(
                "{} ({})",
                translate(language, "最近输入"),
                self.settings.recent_inputs.len()
            ),
            &self.settings.recent_inputs,
        );
        let outputs = list_column(
            format!(
                "{} ({})",
                translate(language, "最近输出"),
                self.settings.recent_outputs.len()
            ),
            &self.settings.recent_outputs,
        );
        v_flex()
            .gap_3()
            .child(h_flex().gap_4().items_start().child(inputs).child(outputs))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new("settings-clear-recent-inputs")
                            .small()
                            .label(translate(language, "清除最近输入"))
                            .on_click(cx.listener(|this, _, _window, cx| this.clear_recent(1, cx))),
                    )
                    .child(
                        Button::new("settings-clear-recent-outputs")
                            .small()
                            .label(translate(language, "清除最近输出"))
                            .on_click(cx.listener(|this, _, _window, cx| this.clear_recent(2, cx))),
                    )
                    .child(
                        Button::new("settings-clear-recent-all")
                            .small()
                            .label(translate(language, "清除全部最近"))
                            .on_click(cx.listener(|this, _, _window, cx| this.clear_recent(0, cx))),
                    ),
            )
            .into_any_element()
    }

    fn render_stats_modal(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let stats = crate::stats::compute_stats(&self.session, &self.model);
        let roles = ["A", "B", "C"];
        let title = self.tr("统计");
        let close_label = self.tr("关闭");
        let mut body = style::modal_body().child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(self.trf(
                    "对齐行 %{rows} · 差异行 %{changed}",
                    &[
                        ("rows", &self.model.rows.len().to_string()),
                        ("changed", &stats.changed_rows.to_string()),
                    ],
                )),
        );
        for (idx, input) in stats.inputs.iter().enumerate() {
            body = body.child(
                div()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(cx.theme().muted)
                    .text_xs()
                    .child(self.trf(
                        "%{role}：%{lines} 行 · %{bytes} 字节 · %{encoding} · 行尾 %{ending}",
                        &[
                            ("role", roles.get(idx).copied().unwrap_or("?")),
                            ("lines", &input.lines.to_string()),
                            ("bytes", &input.bytes.to_string()),
                            ("encoding", &input.encoding),
                            ("ending", &input.line_ending),
                        ],
                    )),
            );
        }
        if stats.binary {
            let all_equal = if stats.binary_all_equal == Some(true) {
                self.tr("是")
            } else {
                self.tr("否")
            };
            body = body.child(div().text_xs().child(self.trf(
                "二进制：是 · 全部字节相同：%{equal}",
                &[("equal", &all_equal)],
            )));
        }
        let same = self.tr("相同");
        let different = self.tr("不同");
        let pairs: Vec<String> = stats
            .pairwise_equal
            .iter()
            .map(|(a, b, equal)| {
                format!(
                    "{}↔{}: {}",
                    roles.get(*a).copied().unwrap_or("?"),
                    roles.get(*b).copied().unwrap_or("?"),
                    if *equal { &same } else { &different }
                )
            })
            .collect();
        if !pairs.is_empty() {
            body = body.child(
                div()
                    .text_xs()
                    .child(self.trf("输入比较：%{pairs}", &[("pairs", &pairs.join(" · "))])),
            );
        }
        if stats.conflict_total > 0 || self.is_merge() {
            body = body.child(div().text_xs().child(self.trf(
                "冲突组 %{total} · 已解决 %{solved} · 未解决 %{unsolved} · 空白冲突 %{ws}",
                &[
                    ("total", &stats.conflict_total.to_string()),
                    ("solved", &stats.solved.to_string()),
                    ("unsolved", &stats.unsolved.to_string()),
                    ("ws", &stats.whitespace_conflicts.to_string()),
                ],
            )));
        }
        style::modal_shell(cx, 560.)
            .child(
                style::modal_header(cx, style::icons::STATS, title).child(
                    style::icon_button("stats-x-btn", style::icons::CLOSE, close_label.clone())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.modal = None;
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .child(body)
            .child(
                style::modal_footer(cx).child(
                    Button::new("stats-close-btn")
                        .small()
                        .primary()
                        .label(close_label)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.modal = None;
                            this.focus.focus(window, cx);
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
            Modal::ConfirmModified { .. } => self.render_confirm_modified(cx),
            Modal::ConfirmLineEnding { path, .. } => self.render_line_ending_confirm(path, cx),
            Modal::Stats => self.render_stats_modal(cx),
            Modal::Settings => self.render_settings_modal(cx),
        };
        modal_overlay(cx).child(panel).into_any_element()
    }

    fn render_root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let palette = paint::palette(cx, &self.settings.custom_colors);
        let mono = self.ui_font_family(cx);

        let mut root = v_flex()
            .relative()
            .key_context("Rdiff")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_root_key_down(event, window, cx)
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.on_root_mouse_move(event, window, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.on_root_mouse_up(event, window, cx)
                }),
            )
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
            .on_action(
                cx.listener(|this, _: &EditLine, window, cx| this.focus_output_editor(window, cx)),
            )
            .on_action(cx.listener(|this, _: &CopyLine, _window, cx| this.copy_current_line(cx)))
            .on_action(cx.listener(|this, _: &CopyInput, _window, cx| this.copy_input(cx)))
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
            .on_action(
                cx.listener(|this, _: &CurrentDelta, _window, cx| this.jump_current_delta(cx)),
            )
            .on_action(cx.listener(|this, _: &FirstDelta, _window, cx| this.jump_first_delta(cx)))
            .on_action(cx.listener(|this, _: &LastDelta, _window, cx| this.jump_last_delta(cx)))
            .on_action(cx.listener(|this, _: &OpenFind, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, _window, cx| this.find_next(1, cx)))
            .on_action(cx.listener(|this, _: &FindPrev, _window, cx| this.find_next(-1, cx)))
            .on_action(cx.listener(|this, _: &PrintHtml, window, cx| this.export_html(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.handle_drop(paths, window, cx)
            }))
            .child(self.render_title_bar(cx))
            .child(self.render_command_bar(window, cx));
        if self.find_open {
            root = root.child(self.render_find_bar(cx));
        }
        if self.is_merge() {
            root = root.child(self.render_merge_bar(cx));
        }
        let workspace = if self.session.inputs.is_empty() && !self.session.is_binary {
            self.render_empty_state(cx)
        } else {
            self.render_workspace(&palette, &mono, window, cx)
        };
        root = root.child(workspace).child(self.render_status_bar(cx));
        if let Some(cursor) = self.drag_resize_cursor() {
            root = root.child(div().absolute().top_0().left_0().size_full().child(canvas(
                |_, _, _| (),
                move |_, _, window, _| window.set_window_cursor_style(cursor),
            )));
        }

        if let Some(toast) = &self.toast {
            let message = toast.clone();
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(36.))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        h_flex()
                            .px_3()
                            .py_2()
                            .gap_2()
                            .items_center()
                            .rounded_lg()
                            .bg(cx.theme().popover)
                            .border_1()
                            .border_color(cx.theme().border)
                            .shadow_md()
                            .text_xs()
                            .child(style::icon(style::icons::INFO, cx.theme().primary, 14.))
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

const INLINE_CONFLICT_BAR_HEIGHT: f32 = 32.0;
const INLINE_CONFLICT_BAR_WIDTH: f32 = 284.0;
const INLINE_BAR_MARGIN: f32 = 8.0;
const INLINE_BAR_GAP: f32 = 12.0;
const INLINE_BAR_VERTICAL_GAP: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct InlineBarPlacement {
    x: f32,
    y: f32,
    width: f32,
}

/// Place the inline conflict bar near the last content click while keeping it
/// above or below the whole current group (never over the group's rows).
#[allow(clippy::too_many_arguments)]
fn inline_conflict_bar_placement(
    metrics: &crate::row_metrics::RowMetrics,
    rows: &std::ops::Range<usize>,
    row_count: usize,
    scroll_y: f32,
    viewport_width: f32,
    viewport_height: f32,
    pointer: Option<(f32, f32)>,
    fallback_x: f32,
) -> Option<InlineBarPlacement> {
    if rows.is_empty() || rows.start >= row_count {
        return None;
    }
    let available = viewport_width - 2.0 * INLINE_BAR_MARGIN;
    if available < 200.0 || viewport_height < INLINE_CONFLICT_BAR_HEIGHT + 2.0 * INLINE_BAR_MARGIN {
        return None;
    }
    let width = INLINE_CONFLICT_BAR_WIDTH.min(available);
    let end_row = rows.end.min(row_count).saturating_sub(1);
    let block_top = metrics.row_top(rows.start) - scroll_y;
    let block_bottom = metrics.row_top(end_row) + metrics.row_height(end_row) - scroll_y;
    if block_bottom <= 0.0 || block_top >= viewport_height {
        return None;
    }
    let above = (block_top - INLINE_BAR_VERTICAL_GAP - INLINE_CONFLICT_BAR_HEIGHT
        >= INLINE_BAR_MARGIN)
        .then_some(block_top - INLINE_BAR_VERTICAL_GAP - INLINE_CONFLICT_BAR_HEIGHT);
    let below = (block_bottom + INLINE_BAR_VERTICAL_GAP + INLINE_CONFLICT_BAR_HEIGHT
        <= viewport_height - INLINE_BAR_MARGIN)
        .then_some(block_bottom + INLINE_BAR_VERTICAL_GAP);
    let y = match (above, below) {
        (Some(a), Some(b)) => match pointer {
            Some((_, pointer_y)) => {
                if (pointer_y - block_top).abs() <= (block_bottom - pointer_y).abs() {
                    a
                } else {
                    b
                }
            }
            None => b,
        },
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => return None,
    };
    let anchor_x = pointer.map(|(x, _)| x).unwrap_or(fallback_x);
    let min_x = INLINE_BAR_MARGIN;
    let max_x = (viewport_width - width - INLINE_BAR_MARGIN).max(min_x);
    let right_x = anchor_x + INLINE_BAR_GAP;
    let left_x = anchor_x - INLINE_BAR_GAP - width;
    let x = if right_x >= min_x && right_x <= max_x {
        right_x
    } else if left_x >= min_x && left_x <= max_x {
        left_x
    } else {
        (anchor_x - width / 2.0).clamp(min_x, max_x)
    };
    Some(InlineBarPlacement { x, y, width })
}

fn point_in_bounds(bounds: Bounds<Pixels>, point: gpui_kit::Point<Pixels>) -> bool {
    point.x >= bounds.origin.x
        && point.x <= bounds.origin.x + bounds.size.width
        && point.y >= bounds.origin.y
        && point.y <= bounds.origin.y + bounds.size.height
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
    use gpui_kit::{AnyWindowHandle, ClipboardItem, TestAppContext, WindowHandle, size};
    use rdiff_core::LineEnding;

    fn open_app(
        cx: &mut TestAppContext,
        session: Session,
        settings: Settings,
    ) -> (WindowHandle<Root>, Entity<RdiffApp>, Rc<Cell<bool>>) {
        open_app_sized(cx, session, settings, 1280., 820.)
    }

    fn open_app_sized(
        cx: &mut TestAppContext,
        session: Session,
        settings: Settings,
        width: f32,
        height: f32,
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
        let handle = cx.open_window(size(px(width), px(height)), |window, cx| {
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
    fn moved_pair_and_branch_status_pills_appear(cx: &mut TestAppContext) {
        let session = file_session(&[
            (
                "a.txt",
                "h0\nmove1\nmove2\nfixed_a\nfixed_b\nfixed_c\ntail\n",
            ),
            (
                "b.txt",
                "h0\nfixed_a\nfixed_b\nfixed_c\nmove1\nmove2\ntail\n",
            ),
        ]);
        let (handle, app, _) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let (source, partner) = app.read_with(cx, |app, _| {
                let source = app
                    .model
                    .moved_partner
                    .iter()
                    .position(|partner| partner.is_some())
                    .expect("moved source row");
                let partner = app.model.moved_partner[source].expect("moved target row");
                (source, partner)
            });
            app.update(cx, |app, cx| app.select_row(source, false, cx));
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.moved_partner_row_for_current(), Some(partner));
                assert_eq!(
                    app.model.row_kinds[source],
                    crate::view_model::RowDiffKind::Moved
                );
            });
        })
        .unwrap();

        let dir = std::env::temp_dir().join(format!("rdiff-branch-ui-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let out = dir.join("merged.txt");
        let mut session = file_session(&[
            ("base.txt", "keep\nb-base\nc-base\nshared\nconflict\ntail\n"),
            ("local.txt", "keep\nb-local\nc-base\nsame\nlocal-c\ntail\n"),
            (
                "remote.txt",
                "keep\nb-base\nc-remote\nsame\nremote-c\ntail\n",
            ),
        ]);
        session.merge = true;
        session.output = Some(out);
        session.compute(&[]).unwrap();
        let (handle, app, _) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let b_row = app.read_with(cx, |app, _| {
                app.model
                    .row_branches
                    .iter()
                    .position(|branch| *branch == Some(RowBranch::B))
                    .expect("B branch row")
            });
            app.update(cx, |app, cx| app.select_row(b_row, false, cx));
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.model.row_branches[b_row], Some(RowBranch::B));
            });
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn inline_conflict_bar_placement_tracks_pointer_and_avoids_group() {
        use crate::row_metrics::RowMetrics;

        let metrics = RowMetrics::from_counts(vec![2, 1, 1, 1]);
        // Rows 2..3 sit at 66..88; viewport is wide and tall enough for both
        // sides, so the pointer's vertical position chooses above or below.
        let near_top = inline_conflict_bar_placement(
            &metrics,
            &(2..3),
            4,
            0.0,
            1000.0,
            400.0,
            Some((100.0, 70.0)),
            80.0,
        )
        .unwrap();
        assert_eq!(near_top.x, 112.0);
        assert_eq!(near_top.y, 28.0);
        assert_eq!(near_top.width, INLINE_CONFLICT_BAR_WIDTH);
        assert!(near_top.y + INLINE_CONFLICT_BAR_HEIGHT < 66.0);

        let near_bottom = inline_conflict_bar_placement(
            &metrics,
            &(2..3),
            4,
            0.0,
            1000.0,
            400.0,
            Some((100.0, 86.0)),
            80.0,
        )
        .unwrap();
        assert_eq!(near_bottom.y, 94.0);
        assert!(near_bottom.y > 88.0);

        // Near the right edge the bar flips to the pointer's left side.
        let flipped = inline_conflict_bar_placement(
            &metrics,
            &(2..3),
            4,
            0.0,
            1000.0,
            400.0,
            Some((900.0, 86.0)),
            80.0,
        )
        .unwrap();
        assert!((flipped.x - (900.0 - INLINE_BAR_GAP - flipped.width)).abs() < 0.01);

        // Narrow pane clamps the bar inside the content width.
        let narrow = inline_conflict_bar_placement(
            &metrics,
            &(2..3),
            4,
            0.0,
            320.0,
            400.0,
            Some((160.0, 86.0)),
            80.0,
        )
        .unwrap();
        assert!(narrow.x >= INLINE_BAR_MARGIN);
        assert!(narrow.x + narrow.width <= 320.0 - INLINE_BAR_MARGIN + 0.01);

        // No pointer uses the fallback anchor near the group's text start.
        let fallback =
            inline_conflict_bar_placement(&metrics, &(2..3), 4, 0.0, 1000.0, 400.0, None, 80.0)
                .unwrap();
        assert_eq!(fallback.x, 92.0);
        assert_eq!(fallback.y, 94.0);

        // Fully scrolled-off or blocked-by-viewport groups hide the bar.
        assert!(
            inline_conflict_bar_placement(&metrics, &(0..2), 4, 100.0, 1000.0, 400.0, None, 80.0)
                .is_none()
        );
        assert!(
            inline_conflict_bar_placement(&metrics, &(0..2), 4, 0.0, 1000.0, 70.0, None, 80.0)
                .is_none()
        );
        assert!(
            inline_conflict_bar_placement(&metrics, &(2..3), 4, 0.0, 180.0, 400.0, None, 80.0)
                .is_none()
        );
    }

    #[gpui_kit::test]
    fn merge_inline_conflict_actions_and_visible_unsolved_nav(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "line1\nconflictA\nline3\nconflictB\nline5\n"),
            ("local.txt", "line1\nA-local\nline3\nB-local\nline5\n"),
            ("remote.txt", "line1\nA-remote\nline3\nB-remote\nline5\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                let model = app.output_model.as_ref().unwrap();
                assert_eq!(model.unsolved, 2);
                assert_eq!(app.current_group, Some(1));
            });
            for id in [
                "inline-prev-unsolved-btn",
                "inline-next-unsolved-btn",
                "inline-choose-A-btn",
                "inline-choose-B-btn",
                "inline-choose-C-btn",
                "merge-prev-unsolved-btn",
                "merge-next-unsolved-btn",
                "output-prev-unsolved-btn",
                "output-next-unsolved-btn",
            ] {
                assert!(window.try_find(id).is_some(), "missing {id}");
            }
            assert!(
                window
                    .find("merge-next-unsolved-btn")
                    .description()
                    .unwrap_or_default()
                    .contains("F7")
            );
            assert!(
                window
                    .find("inline-choose-A-btn")
                    .description()
                    .unwrap_or_default()
                    .contains("Alt+1")
            );

            // Visible navigation buttons move between unresolved conflicts.
            window.click("merge-next-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(3)));
            window.click("merge-prev-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(1)));
            window.click("output-next-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(3)));
            window.click("output-prev-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(1)));
            window.click("inline-next-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(3)));
            window.click("inline-prev-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(1)));

            // Clicking the inline choice resolves the group directly without
            // firing the pane's row selection click handler.
            app.update(cx, |app, cx| {
                app.selection = Some((1, 2));
                app.selection_anchor = Some(1);
                app.text_selection = Some(InputTextSelection {
                    side: 0,
                    anchor: InputPos { row: 1, col: 0 },
                    focus: InputPos { row: 1, col: 3 },
                });
                cx.notify();
            });
            window.render_frame(cx);
            window.click("inline-choose-B-btn", cx);
            app.read_with(cx, |app, _| {
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.groups[1].chosen, vec![Side::B]);
                assert_eq!(app.output_model.as_ref().unwrap().unsolved, 1);
                assert_eq!(app.current_group, Some(1));
                assert_eq!(app.selection, Some((1, 2)));
                assert_eq!(
                    app.text_selection.map(|selection| selection.bounds()),
                    Some((InputPos { row: 1, col: 0 }, InputPos { row: 1, col: 3 }))
                );
                assert!(!saved_ok.get());
            });

            // Output-focused surface shows the inline bar in the output pane;
            // choosing C resolves the second conflict.
            window.press("f2", cx);
            window.render_frame(cx);
            assert!(window.try_find("inline-choose-C-btn").is_some());
            window.click("inline-next-unsolved-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_group, Some(3)));
            window.render_frame(cx);
            window.click("inline-choose-C-btn", cx);
            app.read_with(cx, |app, _| {
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.groups[3].chosen, vec![Side::C]);
                assert_eq!(
                    doc.output_lines().unwrap(),
                    vec!["line1", "A-local", "line3", "B-remote", "line5"]
                );
                assert_eq!(app.output_model.as_ref().unwrap().unsolved, 0);
            });
            window.render_frame(cx);
            for id in [
                "inline-prev-unsolved-btn",
                "inline-next-unsolved-btn",
                "merge-prev-unsolved-btn",
                "merge-next-unsolved-btn",
                "output-prev-unsolved-btn",
                "output-next-unsolved-btn",
            ] {
                assert_eq!(
                    window.find(id).disabled(),
                    Some(true),
                    "{id} should be disabled with no unsolved conflicts"
                );
            }

            // Stable groups do not show the inline conflict action bar.
            app.update(cx, |app, cx| app.select_group(0, cx));
            window.render_frame(cx);
            assert!(window.try_find("inline-choose-A-btn").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn inline_conflict_bar_hides_third_side_and_diff_mode(cx: &mut TestAppContext) {
        // Two-file merge: only A/B choices.
        let mut session = file_session(&[
            ("local.txt", "one\nlocal\n"),
            ("remote.txt", "one\nremote\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("inline-choose-A-btn").is_some());
            assert!(window.try_find("inline-choose-B-btn").is_some());
            assert!(window.try_find("inline-choose-C-btn").is_none());
            assert!(window.try_find("merge-next-unsolved-btn").is_some());
            assert!(window.try_find("output-next-unsolved-btn").is_some());
            window.click("inline-choose-B-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.output_model.as_ref().unwrap().unsolved, 0);
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["one", "remote"]
                );
            });
        })
        .unwrap();

        // Diff mode (not merge): no inline bar and no merge-only nav buttons.
        let session = file_session(&[("a.txt", "one\ntwo\n"), ("b.txt", "one\nTWO\n")]);
        let (handle, _app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("inline-choose-A-btn").is_none());
            assert!(window.try_find("merge-next-unsolved-btn").is_none());
            assert!(window.try_find("output-next-unsolved-btn").is_none());
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn inline_conflict_bar_tracks_pointer_and_avoids_current_group(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "line1\nconflictA\nline3\nconflictB\nline5\n"),
            ("local.txt", "line1\nA-local\nline3\nB-local\nline5\n"),
            ("remote.txt", "line1\nA-remote\nline3\nB-remote\nline5\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app_sized(cx, session, Settings::default(), 1600., 800.);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let bounds = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let (block_top, block_bottom) = app.read_with(cx, |app, _| {
                let model = app.output_model.as_ref().unwrap();
                let rows = &model.groups[app.current_group.unwrap()].rows;
                let metrics = app.input_metrics.borrow().metrics.clone();
                (
                    metrics.row_top(rows.start),
                    metrics.row_top(rows.end.saturating_sub(1)) + metrics.row_height(rows.end.saturating_sub(1)),
                )
            });
            let text_x = bounds.origin.x + px(paint::input_text_offset(true));
            let y = bounds.origin.y + px(block_top + ROW_HEIGHT * 0.5);
            let click_left = text_x + px(30.);
            window.drag(
                gpui_kit::point(click_left, y),
                gpui_kit::point(click_left, y),
                cx,
            );
            window.render_frame(cx);
            let bar_metrics = |window: &Window| {
                let first = window.find("inline-prev-unsolved-btn").bounds();
                let last = window.find("inline-choose-C-btn").bounds();
                (
                    first.origin.x - px(7.0),
                    last.origin.x + last.size.width + px(7.0),
                    first.origin.y.min(last.origin.y) - px(5.0),
                    (first.origin.y + first.size.height)
                        .max(last.origin.y + last.size.height)
                        + px(5.0),
                )
            };
            let (bar_left, bar_right, bar_top, bar_bottom) = bar_metrics(window);
            let click_left_rel = (click_left - bounds.origin.x).as_f32();
            let bar_left_rel = (bar_left - bounds.origin.x).as_f32();
            let bar_top_rel = (bar_top - bounds.origin.y).as_f32();
            let bar_bottom_rel = (bar_bottom - bounds.origin.y).as_f32();
            assert!(
                (bar_left_rel - (click_left_rel + INLINE_BAR_GAP)).abs() < 3.0,
                "bar starts next to click: click {click_left_rel}, bar {bar_left_rel}"
            );
            assert!(
                bar_bottom_rel <= block_top + 0.5 || bar_top_rel >= block_bottom - 0.5,
                "bar {bar_top_rel}..{bar_bottom_rel} must not cover group {block_top}..{block_bottom}"
            );
            assert!(bar_left_rel >= INLINE_BAR_MARGIN - 0.5);
            assert!(
                (bar_right - bounds.origin.x).as_f32()
                    <= bounds.size.width.as_f32() - INLINE_BAR_MARGIN + 0.5
            );
            // The bar's own buttons fit within its bounded width.
            let last_button = window.find("inline-choose-C-btn").bounds();
            assert!(
                last_button.origin.x + last_button.size.width
                    <= bar_left + px(INLINE_CONFLICT_BAR_WIDTH) + px(0.5)
            );

            // Clicking near the right edge flips the bar to the pointer's left.
            let click_right = bounds.origin.x + bounds.size.width - px(40.);
            window.drag(
                gpui_kit::point(click_right, y),
                gpui_kit::point(click_right, y),
                cx,
            );
            window.render_frame(cx);
            let (flipped_left, flipped_right, _, _) = bar_metrics(window);
            let click_right_rel = (click_right - bounds.origin.x).as_f32();
            let flipped_left_rel = (flipped_left - bounds.origin.x).as_f32();
            let flipped_right_rel = (flipped_right - bounds.origin.x).as_f32();
            assert!(
                (flipped_right_rel - (click_right_rel - INLINE_BAR_GAP)).abs() < 3.0,
                "bar flips left of click: click {click_right_rel}, bar {flipped_left_rel}..{flipped_right_rel}"
            );

            // Clicking an inline action keeps the pointer anchor unchanged.
            let anchor_before = app.read_with(cx, |app, _| {
                app.inline_anchor
                    .map(|anchor| (anchor.surface, anchor.position.x.as_f32(), anchor.position.y.as_f32()))
            });
            window.click("inline-choose-B-btn", cx);
            let anchor_after = app.read_with(cx, |app, _| {
                app.inline_anchor
                    .map(|anchor| (anchor.surface, anchor.position.x.as_f32(), anchor.position.y.as_f32()))
            });
            assert_eq!(anchor_before, anchor_after);

            // Output surface uses its own content click anchor and avoids its group.
            app.update(cx, |app, cx| {
                app.inline_anchor = None;
                cx.notify();
            });
            window.press("f2", cx);
            window.render_frame(cx);
            let out_bounds = app.read_with(cx, |app, _| app.output_bounds.borrow().unwrap());
            let (out_top, out_bottom) = app.read_with(cx, |app, _| {
                let model = app.output_model.as_ref().unwrap();
                let rows = &model.group_rows[app.current_group.unwrap()];
                let metrics = app.output_metrics.borrow().metrics.clone();
                (
                    metrics.row_top(rows.start),
                    metrics.row_top(rows.end.saturating_sub(1)) + metrics.row_height(rows.end.saturating_sub(1)),
                )
            });
            let out_click = out_bounds.origin.x + out_bounds.size.width - px(60.);
            let out_y = out_bounds.origin.y + px(out_top + ROW_HEIGHT * 0.5);
            window.drag(
                gpui_kit::point(out_click, out_y),
                gpui_kit::point(out_click, out_y),
                cx,
            );
            window.render_frame(cx);
            let out_first = window.find("inline-prev-unsolved-btn").bounds();
            let out_last = window.find("inline-choose-C-btn").bounds();
            let out_bar_left = out_first.origin.x - px(7.0);
            let out_bar_right = out_last.origin.x + out_last.size.width + px(7.0);
            let out_bar_top = (out_first.origin.y.min(out_last.origin.y) - px(5.0)
                - out_bounds.origin.y)
                .as_f32();
            let out_bar_bottom = ((out_first.origin.y + out_first.size.height)
                .max(out_last.origin.y + out_last.size.height)
                + px(5.0)
                - out_bounds.origin.y)
                .as_f32();
            assert!(
                (out_bar_right - (out_click - px(INLINE_BAR_GAP)))
                    .as_f32()
                    .abs()
                    < 3.0,
                "output bar right {out_bar_right:?}, click {out_click:?}, left {out_bar_left:?}"
            );
            assert!(out_bar_left >= out_bounds.origin.x + px(INLINE_BAR_MARGIN - 0.5));
            assert!(
                out_bar_bottom <= out_top + 0.5 || out_bar_top >= out_bottom - 0.5,
                "output bar {out_bar_top}..{out_bar_bottom} must not cover group {out_top}..{out_bottom}"
            );
        })
        .unwrap();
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
                assert!(
                    matches!(app.modal, Some(Modal::Options)),
                    "diff option toggle keeps Options open"
                );
            });
            window.click("opt-ignore-numbers-btn", cx);
            window.click("opt-ignore-comments-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.ignore_numbers);
                assert!(app.settings.ignore_comments);
                assert!(matches!(app.modal, Some(Modal::Options)));
            });
            // Display toggle keeps the modal open and only changes display settings.
            window.click("opt-highlight-ws-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.highlight_whitespace_delta);
                assert!(matches!(app.modal, Some(Modal::Options)));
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
    fn options_modal_restores_after_diff_option_confirmation(cx: &mut TestAppContext) {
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
                assert!(app.session.doc.as_ref().unwrap().has_manual_changes());
            });
            window.click("options-btn", cx);
            window.click("opt-ignore-case-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(!app.settings.ignore_case);
                assert!(matches!(
                    &app.modal,
                    Some(Modal::ConfirmModified {
                        return_to: Some(modal),
                        ..
                    }) if matches!(**modal, Modal::Options)
                ));
            });
            window.click("confirm-cancel-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(matches!(app.modal, Some(Modal::Options)));
                assert!(!app.settings.ignore_case);
            });
            window.click("opt-ignore-case-btn", cx);
            window.click("confirm-continue-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(matches!(app.modal, Some(Modal::Options)));
                assert!(app.settings.ignore_case);
                assert!(app.session.options.ignore_case);
            });
            window.click("options-close-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
        })
        .unwrap();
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

    #[gpui_kit::test]
    fn output_editor_typing_newline_join_undo_and_save(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-editor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out_path = dir.join("out.txt");
        let mut session = file_session(&[
            ("base.txt", "alpha\nbeta\n"),
            ("local.txt", "ALPHA\nbeta\n"),
            ("remote.txt", "alpha\nbeta\n"),
        ]);
        session.merge = true;
        session.output = Some(out_path.clone());
        session.compute(&[]).unwrap();
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            // F2 focuses the output editor at the end of the current group row.
            window.press("f2", cx);
            window.input("!", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ALPHA!", "beta"]
                );
                assert!(!saved_ok.get());
                let model = app.output_model.as_ref().unwrap();
                assert!(model.rows[0].edited);
                assert_eq!(model.rows[0].source, Some(Side::B));
            });
            // Enter inserts a line; typed text goes to the new line.
            window.press("enter", cx);
            window.input("new", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ALPHA!", "new", "beta"]
                );
            });
            // Save writes exactly what the editor shows.
            window.press("ctrl-s", cx);
            assert!(saved_ok.get());
            assert_eq!(
                std::fs::read_to_string(&out_path).unwrap(),
                "ALPHA!\nnew\nbeta\n"
            );
            // Home then Backspace joins "new" onto the previous line.
            window.press("home", cx);
            window.press("backspace", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ALPHA!new", "beta"]
                );
            });
            window.press("ctrl-z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ALPHA!", "new", "beta"]
                );
            });
            window.press("ctrl-shift-z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ALPHA!new", "beta"]
                );
            });
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn output_editor_selection_clipboard_select_all_and_mouse(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "one\ntwo\nthree\n"),
            ("local.txt", "ONE\ntwo\nthree\n"),
            ("remote.txt", "one\ntwo\nthree\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("f2", cx);
            window.press("home", cx);
            window.press("shift-right", cx);
            window.press("shift-right", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.editor
                        .selected_text(app.session.doc.as_ref().unwrap())
                        .unwrap(),
                    "ON"
                );
            });
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("ON".to_owned())
            );
            window.press("ctrl-x", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["E", "two", "three"]
                );
            });
            window.press("ctrl-v", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "two", "three"]
                );
            });
            // Select all + replace across groups collapses to a single line.
            window.press("ctrl-a", cx);
            window.input("replaced", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["replaced"]
                );
            });
            window.press("ctrl-z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "two", "three"]
                );
            });
            window.press("ctrl-shift-z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["replaced"]
                );
            });
            window.press("ctrl-z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "two", "three"]
                );
            });

            // Mouse down/move/up maps y/x to row 1, column 0.
            let bounds = app.read_with(cx, |app, _| app.output_bounds.borrow().unwrap());
            let text_x = bounds.origin.x + px(30.);
            let row1_y = bounds.origin.y + px(ROW_HEIGHT + 5.0);
            window.drag(
                gpui_kit::point(text_x, row1_y),
                gpui_kit::point(text_x, row1_y),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert_eq!(app.editor.cursor, EditorPos { row: 1, col: 0 });
            });
            // Drag right selects the whole row text; typing replaces it.
            window.drag(
                gpui_kit::point(text_x, row1_y),
                gpui_kit::point(text_x + px(400.), row1_y),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.editor
                        .selected_text(app.session.doc.as_ref().unwrap())
                        .unwrap(),
                    "two"
                );
            });
            window.input("X", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "X", "three"]
                );
            });
            window.press("ctrl-z", cx);

            // Insert line below (Ctrl+Enter) into the stable group, then delete it.
            window.drag(
                gpui_kit::point(text_x, row1_y),
                gpui_kit::point(text_x, row1_y),
                cx,
            );
            window.press("ctrl-enter", cx);
            window.input("fresh", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "two", "fresh", "three"]
                );
            });
            window.press("ctrl-d", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "two", "three"]
                );
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn output_editor_conflict_placeholder_readonly_until_choose(cx: &mut TestAppContext) {
        let dir =
            std::env::temp_dir().join(format!("rdiff-ui-editor-conflict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out_path = dir.join("out.txt");
        let mut session = file_session(&[
            ("base.txt", "base\n"),
            ("local.txt", "local\n"),
            ("remote.txt", "remote\n"),
        ]);
        session.merge = true;
        session.output = Some(out_path.clone());
        session.compute(&[]).unwrap();
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("f2", cx);
            window.input("x", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.doc.as_ref().unwrap().unsolved_conflicts(), 1);
                assert!(!app.session.doc.as_ref().unwrap().has_edits());
                assert!(app.toast.as_deref().unwrap_or("").contains("只读"));
            });
            window.press("ctrl-d", cx);
            window.press("enter", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.doc.as_ref().unwrap().unsolved_conflicts(), 1);
                assert!(!app.session.doc.as_ref().unwrap().has_edits());
            });
            // Saving is still blocked while the conflict is unresolved.
            window.press("ctrl-s", cx);
            assert!(!saved_ok.get());
            assert!(!out_path.exists());
            app.read_with(cx, |app, _| {
                assert!(app.toast.as_deref().unwrap_or("").contains("未解决"));
            });

            // Choosing B resolves the group and replaces the placeholder row.
            window.press("alt-2", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["local"]
                );
            });
            window.press("f2", cx);
            window.input("!", cx);
            app.read_with(cx, |app, _| {
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.output_lines().unwrap(), vec!["local!"]);
                let model = app.output_model.as_ref().unwrap();
                assert_eq!(model.rows[0].source, Some(Side::B));
                assert!(model.rows[0].edited);
            });
            window.press("ctrl-z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["local"]
                );
            });
            window.press("ctrl-shift-z", cx);
            window.press("ctrl-s", cx);
            assert!(saved_ok.get());
            assert_eq!(std::fs::read_to_string(&out_path).unwrap(), "local!\n");
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn long_session_text(prefix: &str, long_len: usize, rows: usize) -> String {
        let mut text = format!("{}\n", prefix.repeat(long_len));
        for row in 1..rows {
            text.push_str(&format!("line {row}\n"));
        }
        text
    }

    #[gpui_kit::test]
    fn word_wrap_reflows_rows_click_mapping_and_persists(cx: &mut TestAppContext) {
        let a_text = long_session_text("a", 160, 30);
        let b_text = long_session_text("b", 180, 30);
        let c_text = long_session_text("c", 6, 30);
        let mut session = file_session(&[
            ("base.txt", &a_text),
            ("local.txt", &b_text),
            ("remote.txt", &c_text),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.input_metrics.borrow().metrics.row_height(0), ROW_HEIGHT);
                assert_eq!(
                    app.output_metrics.borrow().metrics.row_height(0),
                    ROW_HEIGHT
                );
            });
            window.click("options-btn", cx);
            window.click("opt-word-wrap-btn", cx);
            window.click("options-close-btn", cx);
            window.render_frame(cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.word_wrap);
                let store = app.input_metrics.borrow();
                let metrics = &store.metrics;
                let count_a = store.side_counts[0][0];
                let count_b = store.side_counts[1][0];
                let count_c = store.side_counts[2][0];
                assert!(count_a >= 3, "long A line wraps: {count_a}");
                assert!(count_b >= count_a.saturating_sub(1), "B wraps: {count_b}");
                assert_eq!(count_c, 1, "short C line stays single");
                let expected_h = count_a.max(count_b).max(1) as f32 * ROW_HEIGHT;
                assert_eq!(metrics.row_height(0), expected_h);
                assert_eq!(metrics.row_height(1), ROW_HEIGHT);
            });
            // Resolve the first conflict to B so the output holds B's long line;
            // the output pane wraps it with variable row heights too.
            window.press("alt-2", cx);
            window.render_frame(cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap()[0]
                        .chars()
                        .count(),
                    180
                );
                assert!(app.output_metrics.borrow().metrics.row_height(0) > ROW_HEIGHT);
                assert!(app.output_metrics.borrow().metrics.total_height() > 0.0);
            });
            // Overview ticks and hit testing follow the same variable row
            // heights as the panes: row 1 starts after row 0's wrapped height.
            let (overview_bounds, overview_y) = app.read_with(cx, |app, _| {
                let bounds = app.overview_bounds.borrow().expect("overview painted");
                let store = app.input_metrics.borrow();
                let ratio =
                    (store.metrics.row_top(1) + ROW_HEIGHT * 0.5) / store.metrics.total_height();
                (
                    bounds,
                    bounds.origin.y + px(bounds.size.height.as_f32() * ratio),
                )
            });
            window.drag(
                gpui_kit::point(overview_bounds.origin.x + px(4.), overview_y),
                gpui_kit::point(overview_bounds.origin.x + px(4.), overview_y),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.current_row, 1,
                    "overview click maps pixels through wrapped row heights"
                );
            });
            // Clicking the second visual segment of row 0 still selects row 0;
            // clicking row 1 selects row 1 using accumulated variable heights.
            let bounds = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let (row0_top, row1_top) = app.read_with(cx, |app, _| {
                let store = app.input_metrics.borrow();
                (store.metrics.row_top(0), store.metrics.row_top(1))
            });
            window.drag(
                gpui_kit::point(
                    bounds.origin.x + px(60.),
                    bounds.origin.y + px(row0_top + ROW_HEIGHT * 1.5),
                ),
                gpui_kit::point(
                    bounds.origin.x + px(60.),
                    bounds.origin.y + px(row0_top + ROW_HEIGHT * 1.5),
                ),
                cx,
            );
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 0));
            window.drag(
                gpui_kit::point(
                    bounds.origin.x + px(60.),
                    bounds.origin.y + px(row1_top + 5.0),
                ),
                gpui_kit::point(
                    bounds.origin.x + px(60.),
                    bounds.origin.y + px(row1_top + 5.0),
                ),
                cx,
            );
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            // Scroll to the last row: pixel scroll offset equals its row top.
            let last_row = app.read_with(cx, |app, _| app.model.rows.len() - 1);
            app.update(cx, |app, _| app.scroll_to_row(last_row));
            app.read_with(cx, |app, _| {
                let viewport = app.input_viewport_height();
                let store = app.input_metrics.borrow();
                assert!(app.input_scroll_y > 0.0);
                assert!(
                    store
                        .metrics
                        .visible_rows(app.input_scroll_y, viewport)
                        .contains(&last_row)
                );
                assert_eq!(
                    app.first_row,
                    store.metrics.row_at_y(app.input_scroll_y).unwrap_or(0)
                );
            });
            // Turning wrap off returns to uniform 22px rows and uniform output rows.
            window.click("options-btn", cx);
            window.click("opt-word-wrap-btn", cx);
            window.click("options-close-btn", cx);
            window.render_frame(cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.settings.word_wrap);
                assert_eq!(app.input_metrics.borrow().metrics.row_height(0), ROW_HEIGHT);
                assert_eq!(
                    app.output_metrics.borrow().metrics.row_height(0),
                    ROW_HEIGHT
                );
                let expected = app.input_metrics.borrow().metrics.row_top(app.first_row);
                assert_eq!(app.input_scroll_y, expected);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn splitters_pane_toggles_orientation_and_layout_persist(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "one\ntwo\nthree\n"),
            ("local.txt", "ONE\ntwo\nthree\n"),
            ("remote.txt", "one\ntwo\nthree\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        let config_path = app.read_with(cx, |app, _| {
            app.settings
                .path_override
                .clone()
                .expect("isolated settings path")
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            let b0 = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let initial_ratio = app.read_with(cx, |app, _| app.settings.layout_output_ratio);
            // Drag the vertical splitter up (grow output pane).
            let split_x = b0.origin.x + b0.size.width / 2.0;
            let split_y = b0.origin.y + b0.size.height + px(6.0);
            window.drag(
                gpui_kit::point(split_x, split_y),
                gpui_kit::point(split_x, split_y - px(60.)),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert!(app.split_drag.is_none());
                assert!(
                    app.settings.layout_output_ratio > initial_ratio + 0.01,
                    "ratio {} -> {}",
                    initial_ratio,
                    app.settings.layout_output_ratio
                );
                let saved: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(app.settings.path_override.as_ref().unwrap()).unwrap(),
                )
                .unwrap();
                assert!(
                    (saved["layout_output_ratio"].as_f64().unwrap()
                        - f64::from(app.settings.layout_output_ratio))
                    .abs()
                        < 1e-4
                );
            });
            window.render_frame(cx);
            let b0 = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            // Drag the splitter between input panes A and B to the right.
            let pane_split_x = b0.origin.x + b0.size.width + px(6.0);
            let pane_y = b0.origin.y + px(20.);
            window.drag(
                gpui_kit::point(pane_split_x, pane_y),
                gpui_kit::point(pane_split_x + px(50.), pane_y),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert!(app.split_drag.is_none());
                let ratios = &app.settings.layout_pane_ratios;
                assert_eq!(ratios.len(), 3);
                assert!(ratios[0] > ratios[1], "A widened: {ratios:?}");
                assert!(app.settings.pane_ratio(0) > app.settings.pane_ratio(1));
                let saved: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(app.settings.path_override.as_ref().unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(saved["layout_pane_ratios"].as_array().unwrap().len(), 3);
            });

            // Hide pane B, toggle line numbers and orientation.
            window.click("options-btn", cx);
            window.click("opt-pane-1-btn", cx);
            window.click("opt-line-numbers-btn", cx);
            window.click("opt-split-stack-btn", cx);
            window.click("options-close-btn", cx);
            window.render_frame(cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.pane_is_hidden(1));
                assert_eq!(app.settings.split_orientation, SplitOrientation::Stacked);
                assert!(!app.settings.show_line_numbers);
                assert!(!app.input_metrics.borrow().visible[1]);
                assert!(
                    app.output_model.is_some(),
                    "hiding pane keeps output intact"
                );
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["ONE", "two", "three"]
                );
            });
            // Show pane B back and check stacked geometry (same x, stacked y).
            window.click("options-btn", cx);
            window.click("opt-pane-1-btn", cx);
            window.click("options-close-btn", cx);
            window.render_frame(cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                let bounds = app.input_bounds.borrow();
                let b0 = bounds[0].unwrap();
                let b1 = bounds[1].unwrap();
                assert_eq!(b0.origin.x, b1.origin.x);
                assert!(b1.origin.y > b0.origin.y);
            });
            // Reset layout to defaults.
            window.click("options-btn", cx);
            window.click("opt-reset-layout-btn", cx);
            window.click("options-close-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(!app.settings.pane_is_hidden(1));
                assert_eq!(app.settings.split_orientation, SplitOrientation::SideBySide);
                assert!(app.settings.layout_pane_ratios.is_empty());
                assert_eq!(app.settings.output_ratio(), 0.28);
                assert_eq!(app.settings.window_size(), (1320.0, 880.0));
            });
        })
        .unwrap();
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(saved["word_wrap"], serde_json::Value::Bool(false));
        assert_eq!(
            saved["split_orientation"],
            serde_json::Value::String("side_by_side".into())
        );
    }

    #[gpui_kit::test]
    fn visible_panes_fill_width_after_three_pane_ratios(cx: &mut TestAppContext) {
        // Two-file diff after a three-way split saved three normalized ratios:
        // only A/B are visible, and they must still fill the whole width.
        let settings = Settings {
            layout_pane_ratios: vec![1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
            ..Settings::default()
        };
        let session = file_session(&[("left.txt", "one\ntwo\n"), ("right.txt", "ONE\ntwo\n")]);
        let (handle, app, _saved) = open_app(cx, session, settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                let bounds = app.input_bounds.borrow();
                let b0 = bounds[0].expect("left pane painted");
                let b1 = bounds[1].expect("right pane painted");
                let overview = app.overview_bounds.borrow().expect("overview painted");
                let right = b1.origin.x.as_f32() + b1.size.width.as_f32();
                // 1px pane border + 1px overview border sit between the bounds.
                assert!(
                    (right - overview.origin.x.as_f32()).abs() < 3.0,
                    "right pane must reach overview: pane right {right}, overview left {}",
                    overview.origin.x.as_f32()
                );
                assert!(
                    (b0.size.width.as_f32() - b1.size.width.as_f32()).abs() < 1.0,
                    "equal ratios keep equal widths: {} vs {}",
                    b0.size.width.as_f32(),
                    b1.size.width.as_f32()
                );
                assert!(
                    b0.size.width.as_f32() > 600.0,
                    "pane width {} should span half the window",
                    b0.size.width.as_f32()
                );
            });
        })
        .unwrap();

        // Three-way merge with pane C hidden keeps A/B filling the width in a
        // 2:1 ratio instead of leaving C's share blank.
        let mut session = file_session(&[
            ("base.txt", "one\n"),
            ("local.txt", "ONE\n"),
            ("remote.txt", "one\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let settings = Settings {
            layout_pane_ratios: vec![0.5, 0.25, 0.25],
            pane_hidden: vec![false, false, true],
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                let bounds = app.input_bounds.borrow();
                let b0 = bounds[0].expect("pane A painted");
                let b1 = bounds[1].expect("pane B painted");
                let overview = app.overview_bounds.borrow().expect("overview painted");
                let right = b1.origin.x.as_f32() + b1.size.width.as_f32();
                // 1px pane border + 1px overview border sit between the bounds.
                assert!(
                    (right - overview.origin.x.as_f32()).abs() < 3.0,
                    "visible panes must reach overview: pane right {right}, overview left {}",
                    overview.origin.x.as_f32()
                );
                let ratio = b0.size.width.as_f32() / b1.size.width.as_f32();
                assert!(
                    (ratio - 2.0).abs() < 0.05,
                    "visible panes keep 2:1 ratio, got {ratio}"
                );
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn splitter_drag_starts_near_edge_tracks_active_kind_and_clears(cx: &mut TestAppContext) {
        use gpui_kit::InputEvent as _;

        let mut session = file_session(&[
            ("base.txt", "one\ntwo\nthree\n"),
            ("local.txt", "ONE\ntwo\nthree\n"),
            ("remote.txt", "one\ntwo\nthree\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            let dispatch_move = |window: &mut Window, cx: &mut App, position, pressed| {
                window.dispatch_event(
                    MouseMoveEvent {
                        position,
                        pressed_button: pressed,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                window.render_frame(cx);
            };
            let dispatch_down = |window: &mut Window, cx: &mut App, position| {
                window.dispatch_event(
                    MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                window.render_frame(cx);
            };
            let dispatch_up = |window: &mut Window, cx: &mut App, position| {
                window.dispatch_event(
                    MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        ..Default::default()
                    }
                    .to_platform_input(),
                    cx,
                );
                window.render_frame(cx);
            };

            window.render_frame(cx);
            let b0 = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let pane_start =
                gpui_kit::point(b0.origin.x + b0.size.width + px(6.0), b0.origin.y + px(20.));
            dispatch_move(window, cx, pane_start, None);
            dispatch_down(window, cx, pane_start);
            app.read_with(cx, |app, _| {
                assert!(matches!(
                    app.split_drag.as_ref().map(|drag| &drag.kind),
                    Some(SplitKind::Panes { left: 0, right: 1 })
                ));
                assert_eq!(app.drag_resize_cursor(), Some(CursorStyle::ResizeColumn));
            });
            let pane_end = gpui_kit::point(pane_start.x + px(40.0), pane_start.y);
            dispatch_move(window, cx, pane_end, Some(MouseButton::Left));
            app.read_with(cx, |app, _| {
                assert!(app.split_drag.is_some());
                assert_eq!(app.drag_resize_cursor(), Some(CursorStyle::ResizeColumn));
                assert!(app.settings.pane_ratio(0) > app.settings.pane_ratio(1));
            });
            dispatch_up(window, cx, pane_end);
            app.read_with(cx, |app, _| {
                assert!(app.split_drag.is_none());
                assert_eq!(app.drag_resize_cursor(), None);
            });

            // Stacked horizontal pane splitter also accepts an edge drag.
            app.update(cx, |app, cx| {
                app.set_split_orientation(SplitOrientation::Stacked, cx)
            });
            window.render_frame(cx);
            let b0 = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let stacked_start = gpui_kit::point(
                b0.origin.x + px(20.0),
                b0.origin.y + b0.size.height + px(6.0),
            );
            dispatch_move(window, cx, stacked_start, None);
            dispatch_down(window, cx, stacked_start);
            app.read_with(cx, |app, _| {
                assert!(matches!(
                    app.split_drag.as_ref().map(|drag| &drag.kind),
                    Some(SplitKind::Panes { left: 0, right: 1 })
                ));
                assert_eq!(app.drag_resize_cursor(), Some(CursorStyle::ResizeRow));
            });
            let stacked_end = gpui_kit::point(stacked_start.x, stacked_start.y + px(30.0));
            dispatch_move(window, cx, stacked_end, Some(MouseButton::Left));
            app.read_with(cx, |app, _| {
                assert_eq!(app.drag_resize_cursor(), Some(CursorStyle::ResizeRow));
                assert!(app.settings.pane_ratio(0) > app.settings.pane_ratio(1));
            });
            dispatch_up(window, cx, stacked_end);
            app.read_with(cx, |app, _| {
                assert!(app.split_drag.is_none());
                assert_eq!(app.drag_resize_cursor(), None);
            });

            // Input/output horizontal splitter accepts an edge drag too.
            window.render_frame(cx);
            let b2 = app.read_with(cx, |app, _| app.input_bounds.borrow()[2].unwrap());
            let output_start = gpui_kit::point(
                b2.origin.x + px(20.0),
                b2.origin.y + b2.size.height + px(6.0),
            );
            dispatch_move(window, cx, output_start, None);
            dispatch_down(window, cx, output_start);
            app.read_with(cx, |app, _| {
                assert!(matches!(
                    app.split_drag.as_ref().map(|drag| &drag.kind),
                    Some(SplitKind::Vertical)
                ));
                assert_eq!(app.drag_resize_cursor(), Some(CursorStyle::ResizeRow));
            });
            dispatch_up(window, cx, output_start);
            app.read_with(cx, |app, _| {
                assert!(app.split_drag.is_none());
                assert_eq!(app.drag_resize_cursor(), None);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn scrollbars_drag_input_and_output(cx: &mut TestAppContext) {
        let base = long_session_text("a", 300, 60);
        let local = long_session_text("b", 300, 60);
        let remote = base.clone();
        let mut session = file_session(&[
            ("base.txt", &base),
            ("local.txt", &local),
            ("remote.txt", &remote),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            // Input vertical scrollbar drag.
            let (bounds, geom) = app.read_with(cx, |app, _| {
                let bounds = app.input_bounds.borrow()[0].unwrap();
                let geom = paint::vertical_scrollbar(
                    bounds,
                    app.input_metrics.borrow().metrics.total_height(),
                    app.input_scroll_y,
                )
                .expect("input vertical scrollbar");
                (bounds, geom)
            });
            let _ = bounds;
            let thumb_center = gpui_kit::point(
                geom.thumb.origin.x + geom.thumb.size.width / 2.0,
                geom.thumb.origin.y + geom.thumb.size.height / 2.0,
            );
            window.drag(
                thumb_center,
                gpui_kit::point(thumb_center.x, thumb_center.y + px(80.)),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert!(app.input_scroll_y > 0.0, "input scrolled by thumb drag");
                assert!(app.first_row > 0);
                assert!(app.scroll_drag.is_none());
            });
            // Input horizontal scrollbar drag (wrap off, long lines).
            let (hgeom, content_w) = app.read_with(cx, |app, _| {
                let bounds = app.input_bounds.borrow()[0].unwrap();
                let content_w = app.input_metrics.borrow().side_content_widths[0];
                let geom = paint::horizontal_scrollbar(bounds, content_w, app.h_offset)
                    .expect("input horizontal scrollbar");
                (geom, content_w)
            });
            assert!(content_w > 0.0);
            let hcenter = gpui_kit::point(
                hgeom.thumb.origin.x + hgeom.thumb.size.width / 2.0,
                hgeom.thumb.origin.y + hgeom.thumb.size.height / 2.0,
            );
            window.drag(hcenter, gpui_kit::point(hcenter.x + px(40.), hcenter.y), cx);
            app.read_with(cx, |app, _| {
                assert!(app.h_offset > 0.0, "input scrolled horizontally");
            });
            // Output vertical scrollbar drag.
            let ogeom = app.read_with(cx, |app, _| {
                let bounds = (*app.output_bounds.borrow()).unwrap();
                paint::vertical_scrollbar(
                    bounds,
                    app.output_metrics.borrow().metrics.total_height(),
                    app.output_scroll_y,
                )
                .expect("output vertical scrollbar")
            });
            let ocenter = gpui_kit::point(
                ogeom.thumb.origin.x + ogeom.thumb.size.width / 2.0,
                ogeom.thumb.origin.y + ogeom.thumb.size.height / 2.0,
            );
            window.drag(ocenter, gpui_kit::point(ocenter.x, ocenter.y + px(60.)), cx);
            app.read_with(cx, |app, _| {
                assert!(app.output_scroll_y > 0.0, "output scrolled by thumb drag");
                assert!(app.output_first_row > 0);
            });
            // Output horizontal scrollbar drag.
            let ohgeom = app.read_with(cx, |app, _| {
                let bounds = (*app.output_bounds.borrow()).unwrap();
                let content_w = app.output_metrics.borrow().content_width;
                paint::horizontal_scrollbar(bounds, content_w, app.output_h_offset)
                    .expect("output horizontal scrollbar")
            });
            let ohcenter = gpui_kit::point(
                ohgeom.thumb.origin.x + ohgeom.thumb.size.width / 2.0,
                ohgeom.thumb.origin.y + ohgeom.thumb.size.height / 2.0,
            );
            window.drag(
                ohcenter,
                gpui_kit::point(ohcenter.x + px(30.), ohcenter.y),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert!(app.output_h_offset > 0.0, "output scrolled horizontally");
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn navigation_actions_and_pane_keyboard(cx: &mut TestAppContext) {
        let mut base_text = String::new();
        let mut local_text = String::new();
        for row in 0..9 {
            base_text.push_str(&format!("row{row}\n"));
            if matches!(row, 1 | 3 | 5) {
                local_text.push_str(&format!("ROW{row}\n"));
            } else {
                local_text.push_str(&format!("row{row}\n"));
            }
        }
        let mut session = file_session(&[
            ("base.txt", &base_text),
            ("local.txt", &local_text),
            ("remote.txt", &base_text),
        ]);
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-end", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 5));
            window.press("ctrl-home", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            window.press("ctrl-space", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            // Pane keyboard navigation (root focused, not output editor).
            window.press("down", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 2));
            window.press("end", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 8));
            window.press("home", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 0));
            window.press("pagedown", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 8));
            window.press("pageup", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 0));
            window.click("delta-menu-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.picker, Some(Picker::DeltaMenu)));
            window.render_frame(cx);
            window.click("last-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 5));
            window.click("delta-menu-btn", cx);
            window.render_frame(cx);
            window.click("first-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            // Current diff from an unchanged row jumps forward to the next delta.
            window.press("down", cx);
            window.press("down", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 3));
            window.press("down", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 4));
            window.click("delta-menu-btn", cx);
            window.render_frame(cx);
            window.click("current-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 5));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn delta_navigation_groups_contiguous_rows_into_blocks(cx: &mut TestAppContext) {
        let base = "r0\nr1\nr2\nr3\nr4\nr5\nr6\nr7\n";
        let local = "r0\nR1\nR2\nR3\nr4\nr5\nR6\nR7\n";
        let mut session = file_session(&[("base.txt", base), ("local.txt", local)]);
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.is_merge());
                assert_eq!(app.model.delta_blocks, vec![1..4, 6..8]);
                assert_eq!(app.current_row, 0);
            });
            assert!(
                window
                    .find("delta-menu-btn")
                    .label()
                    .unwrap_or_default()
                    .contains("0/2")
            );
            window.press("f8", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            assert!(
                window
                    .find("delta-menu-btn")
                    .label()
                    .unwrap_or_default()
                    .contains("1/2")
            );
            // Repeated next moves over the whole 1..4 block, not row by row.
            window.press("f8", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 6));
            assert!(
                window
                    .find("delta-menu-btn")
                    .label()
                    .unwrap_or_default()
                    .contains("2/2")
            );
            window.press("f8", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.current_row, 6);
                assert_eq!(app.toast.as_deref(), Some("已到最后一个差异"));
            });
            window.click("prev-delta-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            window.click("prev-delta-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.current_row, 1);
                assert_eq!(app.toast.as_deref(), Some("已到第一个差异"));
            });
            // Current diff from inside a block returns to its first row.
            app.update(cx, |app, cx| app.select_row(2, false, cx));
            window.click("delta-menu-btn", cx);
            window.render_frame(cx);
            window.click("current-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
            // Last diff selects the last block start (row 6, not row 7).
            window.click("delta-menu-btn", cx);
            window.render_frame(cx);
            window.click("last-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 6));
            window.click("delta-menu-btn", cx);
            window.render_frame(cx);
            window.click("first-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn merge_delta_navigation_tracks_split_and_join_groups(cx: &mut TestAppContext) {
        let base = "r0\nr1\nr2\nr3\nr4\nr5\nr6\nr7\n";
        let local = "r0\nL1\nL2\nL3\nr4\nr5\nL6\nL7\n";
        let remote = "r0\nT1\nT2\nT3\nr4\nr5\nT6\nT7\n";
        let mut session = file_session(&[
            ("base.txt", base),
            ("local.txt", local),
            ("remote.txt", remote),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.model.delta_blocks, vec![1..4, 6..8]);
                assert_eq!(app.current_row, 1);
            });
            window.press("f8", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 6));
            window.click("prev-delta-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 1));

            // Split the first conflict group at row 2: three separate blocks.
            app.update(cx, |app, cx| app.select_row(2, false, cx));
            window.click("split-diff-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.model.delta_blocks, vec![1..2, 2..3, 3..4, 6..8]);
            });
            app.update(cx, |app, cx| app.select_row(1, false, cx));
            window.press("f8", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 2));
            window.press("f8", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 3));
            window.press("f8", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 6));

            // Joining across the split blocks and gap collapses to one block.
            app.update(cx, |app, cx| {
                app.select_row(1, false, cx);
                app.select_row(7, true, cx);
            });
            window.click("join-diff-btn", cx);
            window.render_frame(cx);
            if window.try_find("confirm-continue-btn").is_some() {
                window.click("confirm-continue-btn", cx);
                window.render_frame(cx);
            }
            app.read_with(cx, |app, _| {
                assert_eq!(app.model.delta_blocks, vec![1..8]);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn view_menu_switches_changes_only_and_adjusts_context(cx: &mut TestAppContext) {
        let mut base = String::new();
        let mut local = String::new();
        for row in 0..20 {
            let base_line = format!("row{row}\n");
            let local_line = if matches!(row, 2 | 3 | 12) {
                format!("ROW{row}\n")
            } else {
                base_line.clone()
            };
            base.push_str(&base_line);
            local.push_str(&local_line);
        }
        let session = file_session(&[("base.txt", &base), ("local.txt", &local)]);
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.view_mode, DiffDisplayMode::All);
                assert_eq!(app.view_state.visible_rows.len(), 20);
                assert_eq!(app.context_lines, 3);
            });
            window.click("view-menu-btn", cx);
            window.render_frame(cx);
            assert!(window.try_find("view-mode-all-btn").is_some());
            window.click("view-mode-changes-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.view_mode, DiffDisplayMode::ChangesOnly);
                assert!(app.settings.show_only_differences);
                let expected: Vec<usize> = (0..7).chain(9..16).collect();
                assert_eq!(app.view_state.visible_rows, expected);
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 14);
                assert_eq!(app.view_state.hidden_gaps, vec![7..9, 16..20]);
            });
            window.click("view-gap-expand-7", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.expanded_gaps, vec![7..9]);
                assert_eq!(app.view_state.visible_rows, (0..16).collect::<Vec<_>>());
                assert_eq!(app.view_state.hidden_gaps, vec![16..20]);
            });
            window.click("view-gap-collapse-7", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.expanded_gaps.is_empty());
                let expected: Vec<usize> = (0..7).chain(9..16).collect();
                assert_eq!(app.view_state.visible_rows, expected);
            });
            window.click("view-context-minus-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.context_lines, 2);
                let expected: Vec<usize> = (0..6).chain(10..15).collect();
                assert_eq!(app.view_state.visible_rows, expected);
            });
            window.click("view-context-plus-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.context_lines, 3);
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 14);
            });
            window.click("view-ignore-minor-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.ignore_minor);
                assert!(app.settings.ignore_minor_differences);
            });
            window.click("view-ignore-minor-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.ignore_minor);
                assert!(!app.settings.ignore_minor_differences);
            });
            window.click("view-fine-word-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.fine_diff_mode, FineDiffMode::Words);
            });
            window.click("view-fine-off-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.fine_diff_mode, FineDiffMode::Off);
            });
            window.click("view-minor-blue-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.minor_differences_blue);
            });
            window.click("view-smart-pairing-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.smart_line_pairing);
                assert!(app.session.options.smart_line_pairing);
            });
            window.click("view-mode-all-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.view_mode, DiffDisplayMode::All);
                assert_eq!(app.view_state.visible_rows.len(), 20);
                assert_eq!(app.context_lines, 3);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn changes_only_with_no_differences_renders_empty_state_and_can_switch_back(
        cx: &mut TestAppContext,
    ) {
        let session = file_session(&[("a.txt", "same\n"), ("b.txt", "same\n")]);
        let settings = Settings {
            show_only_differences: true,
            context_lines: 0,
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings);
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.view_state.visible_rows.is_empty());
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 0);
                assert_eq!(app.input_metrics.borrow().metrics.total_height(), 0.0);
            });
            window.click("view-menu-btn", cx);
            window.render_frame(cx);
            window.click("view-mode-all-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.view_mode, DiffDisplayMode::All);
                assert_eq!(app.view_state.visible_rows.len(), app.model.rows.len());
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 1);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn merge_changes_only_keeps_conflicts_visible_across_split(cx: &mut TestAppContext) {
        let base = "r0\nr1\nr2\nr3\nr4\nr5\n";
        let local = "r0\nL1\nL2\nr3\nr4\nr5\n";
        let remote = "r0\nR1\nR2\nr3\nr4\nr5\n";
        let mut session = file_session(&[
            ("base.txt", base),
            ("local.txt", local),
            ("remote.txt", remote),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let settings = Settings {
            show_only_differences: true,
            context_lines: 0,
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings);
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.is_merge());
                assert_eq!(app.view_state.visible_rows, vec![1, 2]);
                assert_eq!(app.current_row, 1);
                assert!(app.current_group.is_some());
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 2);
            });
            app.update(cx, |app, cx| app.select_row(1, false, cx));
            window.click("split-diff-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.view_state.delta_blocks, vec![1..2, 2..3]);
                assert_eq!(app.view_state.visible_rows, vec![1, 2]);
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 2);
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn changes_only_skips_hidden_rows_for_keys_find_copy_and_minor_toggle(cx: &mut TestAppContext) {
        let base = "r0\nr1\ndiff-a\nr3\nr4\nx = 1;\nr6\nr7\ndiff-b\nr9\n";
        let local = "r0\nr1\nDIFF-A\nr3\nr4\nx  =  1;\nr6\nr7\nDIFF-B\nr9\n";
        let session = file_session(&[("base.txt", base), ("local.txt", local)]);
        let settings = Settings {
            show_only_differences: true,
            context_lines: 0,
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings);
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.view_state.visible_rows, vec![2, 5, 8]);
                assert_eq!(app.current_row, 2);
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 3);
            });
            window.press("down", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 5));
            app.update(cx, |app, cx| app.toggle_ignore_minor(cx));
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.ignore_minor);
                assert_eq!(app.view_state.visible_rows, vec![2, 8]);
                assert_eq!(app.view_state.delta_blocks, vec![2..3, 8..9]);
                assert_eq!(app.view_state.significant_count(), 2);
                assert_eq!(app.current_row, 8);
                assert_eq!(app.input_metrics.borrow().metrics.row_count(), 2);
            });
            window.press("up", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 2));
            window.press("down", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 8));
            window.press("home", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 2));
            window.press("end", cx);
            app.read_with(cx, |app, _| assert_eq!(app.current_row, 8));

            app.update(cx, |app, cx| {
                app.active_pane = 0;
                app.select_row(2, false, cx);
                app.select_row(8, true, cx);
            });
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("diff-a\ndiff-b".to_owned())
            );

            app.update(cx, |app, cx| {
                app.find_open = true;
                app.find_pattern = "r3".to_owned();
                app.refresh_find_hits();
                cx.notify();
            });
            app.read_with(cx, |app, _| {
                assert!(
                    app.find_hits.is_empty(),
                    "hidden input rows must not be returned by find"
                );
            });
            app.update(cx, |app, cx| {
                app.find_pattern = "diff-a".to_owned();
                app.refresh_find_hits();
                cx.notify();
            });
            app.read_with(cx, |app, _| {
                assert!(!app.find_hits.is_empty());
                assert!(app.find_hits.iter().all(|hit| hit.input_row == 2));
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn find_bar_searches_navigates_case_and_clears_highlights(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "alpha keep\nbeta\ngamma alpha\n"),
            ("local.txt", "alpha keep\nbeta changed\ngamma alpha\n"),
            ("remote.txt", "alpha keep\nbeta\ngamma alpha\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-f", cx);
            app.read_with(cx, |app, _| assert!(app.find_open));
            window.input("alpha", cx);
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.find_pattern, "alpha");
                assert!(!app.find_hits.is_empty());
                assert_eq!(app.find_index, Some(0));
                assert_eq!(app.current_row, 0);
                assert!(!app.find_side_matches[0].is_empty());
                assert!(!app.find_output_matches.is_empty());
            });
            let total = app.read_with(cx, |app, _| app.find_hits.len());
            window.press("f3", cx);
            app.read_with(cx, |app, _| assert_eq!(app.find_index, Some(1)));
            window.press("shift-f3", cx);
            app.read_with(cx, |app, _| assert_eq!(app.find_index, Some(0)));
            window.click("find-next-btn", cx);
            app.read_with(cx, |app, _| assert_eq!(app.find_index, Some(1)));
            // Wrap around via prev from index 0.
            window.click("find-prev-btn", cx);
            window.click("find-prev-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.find_index, Some(total - 1));
            });
            window.press("f3", cx);
            app.read_with(cx, |app, _| assert_eq!(app.find_index, Some(0)));

            // Case sensitivity toggle: uppercase BETA only matches when Aa is off.
            window.press("ctrl-f", cx);
            app.update(cx, |app, cx| {
                app.find_input
                    .update(cx, |state, cx| state.set_value("BETA", window, cx));
            });
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.find_hits.is_empty(), "case-insensitive by default");
            });
            window.click("find-case-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.find_case);
                assert!(app.find_hits.is_empty());
                assert_eq!(app.find_index, None);
            });
            window.click("find-case-btn", cx);
            app.read_with(cx, |app, _| assert!(!app.find_hits.is_empty()));

            window.click("find-close-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(!app.find_open);
                assert!(app.find_hits.is_empty());
                assert!(app.find_side_matches[0].is_empty());
                assert!(app.find_output_matches.is_empty());
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn split_and_join_diff_groups_with_confirm_and_save_gate(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-split-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out.txt");
        let mut session = file_session(&[
            ("base.txt", "a\nb\nc\n"),
            ("local.txt", "A\nB\nC\n"),
            ("remote.txt", "a\nb\nc\n"),
        ]);
        session.merge = true;
        session.output = Some(out.clone());
        session.compute(&[]).unwrap();
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.update(cx, |app, cx| {
                app.select_row(0, false, cx);
                app.select_row(1, true, cx);
            });
            window.click("split-diff-btn", cx);
            app.read_with(cx, |app, _| {
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.groups.len(), 2);
                assert_eq!(doc.output_lines().unwrap(), vec!["A", "B", "C"]);
                assert!(app.toast.as_deref().unwrap_or("").contains("拆分"));
            });
            // Select across both groups and join: manual changes require confirm.
            app.update(cx, |app, cx| {
                app.select_row(0, false, cx);
                app.select_row(2, true, cx);
            });
            window.click("join-diff-btn", cx);
            assert!(window.try_find("confirm-continue-btn").is_some());
            window.click("confirm-continue-btn", cx);
            app.read_with(cx, |app, _| {
                let doc = app.session.doc.as_ref().unwrap();
                assert_eq!(doc.groups.len(), 1);
                assert_eq!(doc.unsolved_conflicts(), 1);
                assert!(doc.output_lines().is_err());
            });
            window.press("ctrl-s", cx);
            assert!(!saved_ok.get());
            assert!(!out.exists());
            // Resolve the merged conflict by choosing B, then save.
            window.press("alt-2", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["A", "B", "C"]
                );
            });
            window.press("ctrl-s", cx);
            assert!(saved_ok.get());
            assert_eq!(std::fs::read_to_string(&out).unwrap(), "A\nB\nC\n");
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn diff_pane_drag_selects_text_and_ctrl_c_copies_plain_text(cx: &mut TestAppContext) {
        let session = file_session(&[
            ("a.txt", "hello world\n中文一行\nA-only\ntail\n"),
            ("b.txt", "hello there\n中文一行\ntail\n"),
        ]);
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let bounds_a = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let bounds_b = app.read_with(cx, |app, _| app.input_bounds.borrow()[1].unwrap());
            let text_x_a = bounds_a.origin.x + px(paint::input_text_offset(true));
            let text_x_b = bounds_b.origin.x + px(paint::input_text_offset(true));
            let y_a = |row: f32| bounds_a.origin.y + px(row * ROW_HEIGHT + 6.0);
            let y_b = |row: f32| bounds_b.origin.y + px(row * ROW_HEIGHT + 6.0);
            let x_end_a = text_x_a + px(500.);
            let x_end_b = text_x_b + px(500.);

            // A plain click still selects the whole row and copies that row.
            window.drag(
                gpui_kit::point(text_x_a + px(12.), y_a(0.)),
                gpui_kit::point(text_x_a + px(12.), y_a(0.)),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert_eq!(app.selection, Some((0, 1)));
                assert!(app.text_selection.is_none());
            });
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("hello world".to_owned())
            );

            // Drag within one row selects only its text and clears row selection.
            window.drag(
                gpui_kit::point(text_x_a, y_a(0.)),
                gpui_kit::point(x_end_a, y_a(0.)),
                cx,
            );
            app.read_with(cx, |app, _| {
                let selection = app.text_selection.expect("text selection");
                assert_eq!(selection.side, 0);
                assert_eq!(
                    selection.bounds(),
                    (InputPos { row: 0, col: 0 }, InputPos { row: 0, col: 11 })
                );
                assert!(app.selection.is_none(), "row highlight cleared on drag");
            });
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("hello world".to_owned())
            );
            app.read_with(cx, |app, _| {
                assert!(
                    app.toast
                        .as_deref()
                        .unwrap_or_default()
                        .contains("已复制选中文本")
                );
            });

            // Cross-row drag copies UTF-8 text joined by one newline.
            window.drag(
                gpui_kit::point(text_x_a, y_a(0.)),
                gpui_kit::point(x_end_a, y_a(1.)),
                cx,
            );
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.text_selection.unwrap().bounds(),
                    (InputPos { row: 0, col: 0 }, InputPos { row: 1, col: 4 })
                );
            });
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("hello world\n中文一行".to_owned())
            );

            // Reverse drag produces the same normalized selection.
            window.drag(
                gpui_kit::point(x_end_a, y_a(1.)),
                gpui_kit::point(text_x_a, y_a(0.)),
                cx,
            );
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("hello world\n中文一行".to_owned())
            );

            // Drag on pane B across the row where A has a line and B is filler:
            // filler rows are skipped, real B lines remain newline-separated.
            window.drag(
                gpui_kit::point(text_x_b, y_b(1.)),
                gpui_kit::point(x_end_b, y_b(3.)),
                cx,
            );
            app.read_with(cx, |app, _| {
                let selection = app.text_selection.expect("pane B selection");
                assert_eq!(selection.side, 1);
                assert_eq!(
                    selection.bounds(),
                    (InputPos { row: 1, col: 0 }, InputPos { row: 3, col: 4 })
                );
            });
            window.press("ctrl-c", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("中文一行\ntail".to_owned())
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn input_selection_maps_wrapped_and_horizontally_scrolled_points(cx: &mut TestAppContext) {
        let long_a = "A".repeat(240);
        let long_b = "B".repeat(240);
        let text_a = format!("{long_a}\ntail\n");
        let text_b = format!("{long_b}\ntail\n");

        // Wrapped: a drag into the second visual segment selects a prefix of
        // the logical line rather than the whole line.
        let session = file_session(&[("a.txt", &text_a), ("b.txt", &text_b)]);
        let settings = Settings {
            word_wrap: true,
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.input_metrics.borrow().metrics.row_height(0) > ROW_HEIGHT);
            });
            let bounds = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let text_x = bounds.origin.x + px(paint::input_text_offset(true));
            window.drag(
                gpui_kit::point(text_x, bounds.origin.y + px(4.)),
                gpui_kit::point(text_x + px(200.), bounds.origin.y + px(ROW_HEIGHT * 1.5)),
                cx,
            );
            let (start, end) = app.read_with(cx, |app, _| {
                let selection = app.text_selection.expect("wrapped selection");
                assert_eq!(selection.side, 0);
                assert_eq!(selection.bounds().0, InputPos { row: 0, col: 0 });
                selection.bounds()
            });
            assert!(start.col == 0 && end.col > 0 && end.col < long_a.chars().count());
            window.press("ctrl-c", cx);
            let expected: String = long_a.chars().take(end.col).collect();
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(expected)
            );
        })
        .unwrap();

        // Horizontal scroll: the visible left edge maps to a shifted column.
        let session = file_session(&[("a.txt", &text_a), ("b.txt", &text_b)]);
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.update(cx, |app, cx| {
                app.h_offset = 120.0;
                cx.notify();
            });
            window.render_frame(cx);
            let bounds = app.read_with(cx, |app, _| app.input_bounds.borrow()[0].unwrap());
            let visible_text_left = bounds.origin.x + px(paint::input_text_offset(true));
            window.drag(
                gpui_kit::point(visible_text_left, bounds.origin.y + px(6.)),
                gpui_kit::point(visible_text_left + px(400.), bounds.origin.y + px(6.)),
                cx,
            );
            let (start, end) = app.read_with(cx, |app, _| {
                let selection = app.text_selection.expect("scrolled selection");
                let (start, end) = selection.bounds();
                assert_eq!(start.row, 0);
                assert_eq!(end.row, 0);
                (start.col, end.col)
            });
            assert!(
                start > 0,
                "visible left edge maps through horizontal scroll: {start}"
            );
            assert!(end > start);
            window.press("ctrl-c", cx);
            let expected: String = long_a.chars().skip(start).take(end - start).collect();
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some(expected)
            );
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn auto_copy_selection_input_and_output(cx: &mut TestAppContext) {
        // Input selection auto-copy with role labels.
        let mut session = file_session(&[
            ("a.txt", "a0\na1\n"),
            ("b.txt", "b0\nb1\n"),
            ("c.txt", "c0\nc1\n"),
        ]);
        session.compute(&[]).unwrap();
        let settings = Settings {
            auto_copy_selection: true,
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings.clone());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.update(cx, |app, cx| app.select_row(0, false, cx));
            app.update(cx, |app, cx| app.select_row(1, true, cx));
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("A:\na0\na1\n\nB:\nb0\nb1\n\nC:\nc0\nc1".to_owned())
            );
            // Repeating the same selection does not touch the clipboard again.
            cx.write_to_clipboard(ClipboardItem::new_string("sentinel".to_owned()));
            app.update(cx, |app, cx| app.select_row(1, true, cx));
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("sentinel".to_owned())
            );
        })
        .unwrap();

        // Output editor selection auto-copy.
        let mut session = file_session(&[
            ("base.txt", "one\ntwo\nthree\n"),
            ("local.txt", "ONE\ntwo\nthree\n"),
            ("remote.txt", "one\ntwo\nthree\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("f2", cx);
            window.press("home", cx);
            window.press("shift-right", cx);
            window.press("shift-right", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("ON".to_owned())
            );
            cx.write_to_clipboard(ClipboardItem::new_string("sentinel".to_owned()));
            window.press("shift-right", cx);
            assert_eq!(
                cx.read_from_clipboard().and_then(|item| item.text()),
                Some("ONE".to_owned())
            );
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.last_auto_copy_output,
                    app.editor.selection_bounds().into()
                );
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn options_overview_stats_and_backup_save(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-ui-s6-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("merged.txt");
        std::fs::write(&out, "old output\n").unwrap();
        let mut session = file_session(&[
            ("base.txt", "a\nb\n"),
            ("local.txt", "A\nb\n"),
            ("remote.txt", "a\nb\n"),
        ]);
        session.merge = true;
        session.output = Some(out.clone());
        session.compute(&[]).unwrap();
        let (handle, app, saved_ok) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find("print-btn").is_some(),
                "HTML export button is available"
            );
            // Options: overview modes, backup and auto-copy toggles.
            window.click("options-btn", cx);
            window.click("opt-overview-ab", cx);
            window.render_frame(cx);
            assert_eq!(window.find("opt-overview-ab").checked(), Some(true));
            assert_eq!(window.find("opt-overview-normal").checked(), Some(false));
            window.click("opt-autocopy-btn", cx);
            window.click("opt-backup-btn", cx);
            window.click("opt-backup-btn", cx);
            window.click("options-close-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.overview_mode, OverviewMode::Ab);
                assert!(app.settings.auto_copy_selection);
                assert!(app.settings.create_backup_files, "toggled twice");
            });
            window.click("options-btn", cx);
            window.click("opt-overview-normal", cx);
            window.render_frame(cx);
            assert_eq!(window.find("opt-overview-normal").checked(), Some(true));
            assert_eq!(window.find("opt-overview-ab").checked(), Some(false));
            window.click("options-close-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.overview_mode, OverviewMode::Normal);
            });

            // Saving over an existing output creates <out>.orig when enabled.
            window.click("save-btn", cx);
            assert!(saved_ok.get());
            assert_eq!(std::fs::read_to_string(&out).unwrap(), "A\nb\n");
            assert_eq!(
                std::fs::read_to_string(crate::engine::backup_output_path(&out)).unwrap(),
                "old output\n"
            );

            // Stats modal opens and closes.
            window.click("stats-btn", cx);
            assert!(window.try_find("stats-close-btn").is_some());
            app.read_with(cx, |app, _| {
                assert!(matches!(app.modal, Some(Modal::Stats)));
            });
            window.click("stats-close-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn binary_session_stats_modal_opens(cx: &mut TestAppContext) {
        let a = rdiff_core::SourceText::from_bytes(None, b"abc\0def".to_vec());
        let b = rdiff_core::SourceText::from_bytes(None, b"abc\0def".to_vec());
        let mut session = Session {
            inputs: vec![
                InputSlot {
                    source: a,
                    origin: crate::session::InputOrigin::Memory {
                        name: "a.bin".to_owned(),
                    },
                    encoding_manual: false,
                },
                InputSlot {
                    source: b,
                    origin: crate::session::InputOrigin::Memory {
                        name: "b.bin".to_owned(),
                    },
                    encoding_manual: false,
                },
            ],
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("stats-btn", cx);
            assert!(window.try_find("stats-close-btn").is_some());
            let stats = app.read_with(cx, |app, _| {
                crate::stats::compute_stats(&app.session, &app.model)
            });
            assert!(stats.binary);
            assert_eq!(stats.binary_all_equal, Some(true));
            window.click("stats-close-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn settings_panel_applies_typography_colors_language_and_reset(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "a\n"),
            ("local.txt", "b\n"),
            ("remote.txt", "c\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        let mut old_font_key = 0u64;
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            old_font_key = app.read_with(cx, |app, _| app.input_metrics.borrow().side_font_keys[0]);
            assert_ne!(old_font_key, 0);
            assert_eq!(window.find("open-btn").label(), Some("打开…"));
            window.click("settings-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(matches!(app.modal, Some(Modal::Settings)));
                assert_eq!(
                    app.output_model.as_ref().unwrap().rows[0].text,
                    "«合并冲突»"
                );
            });
            app.update(cx, |app, cx| {
                app.settings_font_input
                    .update(cx, |state, cx| state.set_value("Consolas", window, cx));
                app.settings_font_size_input
                    .update(cx, |state, cx| state.set_value("17", window, cx));
                app.settings_tab_size_input
                    .update(cx, |state, cx| state.set_value("8", window, cx));
                app.settings_color_inputs[3]
                    .update(cx, |state, cx| state.set_value("#112233", window, cx));
            });
        })
        .unwrap();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.font_family(), Some("Consolas"));
                assert_eq!(app.settings.font_size(), 17.0);
                assert_eq!(app.settings.tab_size, 8);
                assert_eq!(
                    app.settings
                        .custom_colors
                        .get("diff_bg")
                        .map(String::as_str),
                    Some("#112233")
                );
            });
            let colors = app.read_with(cx, |app, _| app.settings.custom_colors.clone());
            let palette = paint::palette(cx, &colors);
            assert_eq!(palette.b_bg, paint::parse_hex_color("#112233").unwrap());
            app.read_with(cx, |app, _| {
                let new_key = app.input_metrics.borrow().side_font_keys[0];
                assert_ne!(new_key, old_font_key);
            });
            window.click("settings-theme-dark", cx);
            window.render_frame(cx);
            assert_eq!(window.find("settings-theme-dark").checked(), Some(true));
            assert_eq!(window.find("settings-theme-system").checked(), Some(false));
            app.read_with(cx, |app, _| assert_eq!(app.settings.theme, ThemePref::Dark));
            let dark_palette = paint::palette(cx, &colors);
            assert_eq!(
                dark_palette.b_bg,
                paint::parse_hex_color("#112233").unwrap()
            );
            window.click("settings-lang-en", cx);
            window.render_frame(cx);
            assert_eq!(window.find("settings-lang-en").checked(), Some(true));
            assert_eq!(window.find("settings-lang-zh").checked(), Some(false));
            assert_eq!(window.find("open-btn").label(), Some("Open…"));
            assert_eq!(window.find("settings-close-btn").label(), Some("Close"));
            assert_eq!(window.find("settings-tab-editor").label(), Some("Editor"));
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.language, "en");
                assert_eq!(app.tr("查找文本（Ctrl+F）"), "Find text (Ctrl+F)");
                assert_eq!(
                    app.output_model.as_ref().unwrap().rows[0].text,
                    "«Merge conflict»"
                );
            });
            window.click("settings-lang-zh", cx);
            window.render_frame(cx);
            assert_eq!(window.find("settings-lang-zh").checked(), Some(true));
            assert_eq!(window.find("settings-lang-en").checked(), Some(false));
            assert_eq!(window.find("open-btn").label(), Some("打开…"));
            window.click("settings-reset-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.theme, ThemePref::System);
                assert_eq!(app.settings.language, "zh-CN");
                assert_eq!(app.settings.font_family(), None);
                assert_eq!(app.settings.font_size(), 13.0);
                assert_eq!(app.settings.tab_size, 4);
                assert!(app.settings.custom_colors.is_empty());
                assert!(matches!(app.modal, Some(Modal::Settings)));
            });
            assert_eq!(window.find("open-btn").label(), Some("打开…"));
            window.click("settings-close-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn settings_git_tab_installs_and_removes_rdiff_config(cx: &mut TestAppContext) {
        let config_path = std::env::temp_dir().join(format!(
            "rdiff-ui-git-{}-{}.gitconfig",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&config_path);
        let repo_dir = std::env::temp_dir().join(format!(
            "rdiff-ui-git-repo-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&repo_dir).unwrap();
        let init = std::process::Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(&repo_dir)
            .status()
            .unwrap();
        assert!(init.success());
        let base_path = repo_dir.join("base.txt").to_string_lossy().to_string();
        let local_path = repo_dir.join("local.txt").to_string_lossy().to_string();
        let session = file_session(&[(&base_path, "a\n"), (&local_path, "b\n")]);
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.update(cx, |app, _| {
                app.git_backend =
                    GitConfigBackend::new("git", GitTarget::File(config_path.clone()));
            });
            window.press("ctrl-,", cx);
            window.render_frame(cx);
            window.click("settings-tab-git", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings_tab, SettingsTab::Git);
                assert!(app.git_pending);
                assert_eq!(app.git_scope, GitScope::Global);
            });
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                let status = app.git_status.as_ref().expect("status loaded");
                assert!(status.git_available);
                assert_eq!(status.default_diff_tool, None);
                assert_eq!(status.default_gui_diff_tool, None);
                assert_eq!(status.default_merge_tool, None);
                assert_eq!(status.default_gui_merge_tool, None);
                assert!(app.git_repo_root.is_some());
            });
            assert_ne!(
                window.find("settings-git-scope-local").disabled(),
                Some(true)
            );
            window.click("settings-git-scope-local", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                assert_eq!(app.git_scope, GitScope::Local);
                assert!(app.git_repo_root.is_some());
            });
            window.click("settings-git-scope-global", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.git_scope, GitScope::Global);
            });
            window.click("settings-git-install-diff-btn", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                let status = app.git_status.as_ref().expect("status loaded");
                assert!(status.diff_ready());
                assert!(!status.merge_ready());
                assert_eq!(status.default_diff_tool.as_deref(), Some("rdiff"));
                assert_eq!(status.default_gui_diff_tool.as_deref(), Some("rdiff"));
                assert_eq!(status.default_merge_tool, None);
                assert_eq!(status.default_gui_merge_tool, None);
                assert!(
                    app.toast
                        .as_deref()
                        .unwrap_or("")
                        .contains("Git diff 配置已更新")
                );
            });
            assert_ne!(
                window.find("settings-git-uninstall-diff-btn").disabled(),
                Some(true)
            );
            assert_eq!(
                window.find("settings-git-uninstall-merge-btn").disabled(),
                Some(true)
            );
            window.click("settings-git-install-merge-btn", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                let status = app.git_status.as_ref().expect("status loaded");
                assert!(status.diff_ready());
                assert!(status.merge_ready());
                assert!(
                    app.toast
                        .as_deref()
                        .unwrap_or("")
                        .contains("Git merge 配置已更新")
                );
            });
            window.click("settings-git-uninstall-diff-btn", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                let status = app.git_status.as_ref().expect("status loaded");
                assert!(!status.diff_ready());
                assert_eq!(status.default_diff_tool, None);
                assert_eq!(status.default_gui_diff_tool, None);
                assert_eq!(status.diff_cmd, None);
                assert!(status.merge_ready());
                assert!(
                    app.toast
                        .as_deref()
                        .unwrap_or("")
                        .contains("Git diff 配置已移除")
                );
            });
            window.click("settings-git-uninstall-merge-btn", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                let status = app.git_status.as_ref().expect("status loaded");
                assert_eq!(status.default_diff_tool, None);
                assert_eq!(status.default_gui_diff_tool, None);
                assert_eq!(status.default_merge_tool, None);
                assert_eq!(status.default_gui_merge_tool, None);
                assert_eq!(status.diff_cmd, None);
                assert_eq!(status.merge_cmd, None);
                assert!(
                    app.toast
                        .as_deref()
                        .unwrap_or("")
                        .contains("Git merge 配置已移除")
                );
                assert!(matches!(app.modal, Some(Modal::Settings)));
            });
            assert_eq!(window.find("settings-tab-git").label(), Some("Git"));
            app.update(cx, |app, _| {
                app.git_backend = GitConfigBackend::new(
                    "rdiff-definitely-missing-git-binary",
                    GitTarget::File(config_path.clone()),
                );
            });
            window.click("settings-git-refresh-btn", cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.git_pending);
                let status = app.git_status.as_ref().expect("status loaded");
                assert!(!status.git_available);
                assert!(status.error.is_some());
            });
            assert_eq!(
                window.find("settings-git-install-diff-btn").disabled(),
                Some(true)
            );
            assert_eq!(
                window.find("settings-git-install-merge-btn").disabled(),
                Some(true)
            );
        })
        .unwrap();
        let _ = std::fs::remove_file(&config_path);
        let _ = std::fs::remove_dir_all(&repo_dir);
    }

    #[gpui_kit::test]
    fn settings_panel_tabs_shortcuts_and_recent_management(cx: &mut TestAppContext) {
        let mut session = file_session(&[("base.txt", "a\n"), ("local.txt", "b\n")]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let settings = Settings {
            recent_inputs: vec!["in-a.txt".to_owned(), "in-b.txt".to_owned()],
            recent_outputs: vec!["out-a.txt".to_owned()],
            ..Settings::default()
        };
        let (handle, app, _saved) = open_app(cx, session, settings);
        let handle: AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-,", cx);
            assert!(
                app.read_with(cx, |app, _| matches!(app.modal, Some(Modal::Settings))),
                "Ctrl+, opens the settings panel"
            );
            window.click("settings-tab-editor", cx);
            window.render_frame(cx);
            window.click("settings-autocopy-btn", cx);
            window.click("settings-backup-btn", cx);
            window.click("settings-replace-tabs-btn", cx);
            window.click("settings-auto-indent-btn", cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.auto_copy_selection);
                assert!(!app.settings.create_backup_files);
                assert!(!app.settings.replace_tabs);
                assert!(!app.settings.auto_indentation);
            });
            window.click("settings-tab-diff-merge", cx);
            window.render_frame(cx);
            window.click("settings-delay-inc", cx);
            window.click("settings-ws3-btn", cx);
            window.click("settings-ignore-case-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.auto_advance_delay_ms, 550);
                assert_eq!(app.settings.white_space_3file_default, 1);
                assert!(app.settings.ignore_case);
                assert!(matches!(app.modal, Some(Modal::Settings)));
            });
            window.click("settings-tab-shortcuts", cx);
            window.render_frame(cx);
            window.click("shortcut-key-save", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.capturing_shortcut.as_deref(), Some("save"));
            });
            window.press("ctrl-alt-s", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.capturing_shortcut, None);
                assert_eq!(
                    app.settings.shortcuts.get("save").map(String::as_str),
                    Some("ctrl-alt-s")
                );
                assert!(app.toast.as_deref().unwrap_or("").contains("ctrl-alt-s"));
            });
            window.click("shortcut-key-open", cx);
            window.press("escape", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.capturing_shortcut, None);
                assert!(!app.settings.shortcuts.contains_key("open"));
                assert!(matches!(app.modal, Some(Modal::Settings)));
            });
            window.click("shortcut-reset-save", cx);
            app.read_with(cx, |app, _| {
                assert!(!app.settings.shortcuts.contains_key("save"));
            });
            window.click("settings-tab-recent", cx);
            window.render_frame(cx);
            window.click("settings-clear-recent-inputs", cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.recent_inputs.is_empty());
                assert_eq!(app.settings.recent_outputs.len(), 1);
            });
            window.click("settings-clear-recent-all", cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.recent_outputs.is_empty());
            });
            app.update(cx, |app, _| {
                app.settings.layout_output_ratio = 0.5;
                app.settings.split_orientation = SplitOrientation::Stacked;
            });
            window.click("settings-reset-layout-btn", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.settings.layout_output_ratio, 0.28);
                assert_eq!(app.settings.split_orientation, SplitOrientation::SideBySide);
            });
            window.click("settings-reset-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.settings.auto_copy_selection);
                assert!(app.settings.create_backup_files);
                assert!(app.settings.replace_tabs);
                assert!(app.settings.auto_indentation);
                assert_eq!(app.settings.auto_advance_delay_ms, 500);
                assert_eq!(app.settings.white_space_3file_default, 0);
                assert!(!app.settings.ignore_case);
                assert!(app.settings.shortcuts.is_empty());
                assert!(app.settings.path_override.is_some());
            });
            window.click("settings-close-btn", cx);
            app.read_with(cx, |app, _| assert!(app.modal.is_none()));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn shortcut_override_rebinds_save_on_startup(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("rdiff-s7-shortcut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out.txt");
        let mut session = file_session(&[
            ("base.txt", "a\n"),
            ("local.txt", "b\n"),
            ("remote.txt", "a\n"),
        ]);
        session.merge = true;
        session.output = Some(out.clone());
        session.compute(&[]).unwrap();
        let mut settings = Settings::default();
        settings
            .shortcuts
            .insert("save".to_owned(), "ctrl-alt-k".to_owned());
        let (handle, app, saved_ok) = open_app(cx, session, settings);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("ctrl-s", cx);
            app.read_with(cx, |_, _| assert!(!saved_ok.get()));
            assert!(!out.exists());
            window.press("ctrl-alt-k", cx);
            app.read_with(cx, |_, _| assert!(saved_ok.get()));
            assert_eq!(std::fs::read_to_string(&out).unwrap(), "b\n");
        })
        .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gpui_kit::test]
    fn output_editor_tab_size_replace_tabs_and_auto_indent(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "a\n"),
            ("local.txt", "    x\n"),
            ("remote.txt", "a\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.press("f2", cx);
            window.press("enter", cx);
            window.input("y", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["    x", "    y"]
                );
            });
            window.press("home", cx);
            window.press("tab", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["    x", "        y"]
                );
            });
            app.update(cx, |app, _| app.settings.replace_tabs = false);
            window.press("home", cx);
            window.press("tab", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["    x", "\t        y"]
                );
            });
            app.update(cx, |app, _| {
                app.settings.auto_indentation = false;
                app.settings.tab_size = 4;
            });
            window.press("end", cx);
            window.press("enter", cx);
            window.input("z", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(
                    app.session.doc.as_ref().unwrap().output_lines().unwrap(),
                    vec!["    x", "\t        y", "z"]
                );
            });
        })
        .unwrap();
    }

    #[test]
    fn display_keystroke_formats_combinations() {
        assert_eq!(display_keystroke("ctrl-o"), "Ctrl+O");
        assert_eq!(display_keystroke("ctrl-shift-s"), "Ctrl+Shift+S");
        assert_eq!(display_keystroke("shift-f8"), "Shift+F8");
        assert_eq!(display_keystroke("escape"), "Esc");
        assert_eq!(display_keystroke("ctrl-,"), "Ctrl+,");
    }

    #[gpui_kit::test]
    fn modern_chrome_menus_tooltips_and_states(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "one\ntwo\n"),
            ("local.txt", "one\nTWO\n"),
            ("remote.txt", "one\ntwo!\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("open-btn").label(), Some("打开…"));
            assert!(
                window
                    .find("open-btn")
                    .description()
                    .unwrap_or_default()
                    .contains("Ctrl+O")
            );
            assert!(
                window
                    .find("save-btn")
                    .description()
                    .unwrap_or_default()
                    .contains("Ctrl+S")
            );
            assert!(
                window
                    .find("next-delta-btn")
                    .description()
                    .unwrap_or_default()
                    .contains("F8")
            );
            assert!(
                window
                    .find("settings-btn")
                    .label()
                    .unwrap_or_default()
                    .contains("Ctrl+,")
            );
            assert!(window.try_find("delta-menu-btn").is_some());
            assert!(window.try_find("more-menu-btn").is_some());
            assert!(window.try_find("last-delta-btn").is_none());

            window.click("more-menu-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.picker, Some(Picker::MoreMenu));
            });
            assert!(window.find("save-as-btn").visible());
            assert_eq!(window.find("manual-add-btn").disabled(), Some(true));
            assert_eq!(window.find("manual-clear-btn").disabled(), Some(true));
            app.update(cx, |app, cx| {
                app.selection = Some((1, 2));
                app.selection_anchor = Some(1);
                cx.notify();
            });
            window.render_frame(cx);
            assert_ne!(window.find("manual-add-btn").disabled(), Some(true));
            window.press("escape", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert!(app.picker.is_none()));
            assert!(window.try_find("manual-add-btn").is_none());

            window.click("delta-menu-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.picker, Some(Picker::DeltaMenu));
            });
            assert!(window.find("first-delta-btn").visible());
            assert!(window.find("current-delta-btn").visible());
            assert!(window.find("last-delta-btn").visible());
            window.click("last-delta-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| assert!(app.picker.is_none()));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn modern_chrome_renders_at_minimum_size_light_dark_english(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.txt", "one\ntwo\n"),
            ("local.txt", "one\nTWO\n"),
            ("remote.txt", "one\ntwo!\n"),
        ]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app_sized(cx, session, Settings::default(), 1000., 640.);
        let ids = [
            "open-btn",
            "save-btn",
            "paste-input-btn",
            "reload-btn",
            "merge-toggle-btn",
            "prev-delta-btn",
            "next-delta-btn",
            "delta-menu-btn",
            "find-btn",
            "whitespace-btn",
            "options-btn",
            "more-menu-btn",
            "choose-A-btn",
            "choose-B-btn",
            "choose-C-btn",
            "inline-prev-unsolved-btn",
            "inline-next-unsolved-btn",
            "inline-choose-A-btn",
            "inline-choose-B-btn",
            "inline-choose-C-btn",
            "merge-prev-unsolved-btn",
            "merge-next-unsolved-btn",
            "output-prev-unsolved-btn",
            "output-next-unsolved-btn",
            "global-menu-btn",
            "auto-solve-btn",
            "split-diff-btn",
            "join-diff-btn",
            "deltas-to-conflicts-btn",
            "auto-advance-btn",
            "apply-regex-btn",
            "pane-language-0",
            "pane-encoding-btn-0",
            "pane-replace-0",
            "output-language-btn",
            "print-btn",
            "stats-btn",
        ];
        cx.update_window(handle.into(), |_, window, cx| {
            for theme in [ThemePref::Light, ThemePref::Dark] {
                app.update(cx, |app, cx| app.set_theme_pref(theme, window, cx));
                window.render_frame(cx);
                for id in ids {
                    let snapshot = window.find(id);
                    assert!(
                        snapshot.visible(),
                        "{id} is not visible at 1000x640 in {theme:?}"
                    );
                }
            }
            app.update(cx, |app, cx| app.set_language("en", window, cx));
            window.render_frame(cx);
            assert_eq!(window.find("open-btn").label(), Some("Open…"));
            assert!(
                window
                    .find("settings-btn")
                    .label()
                    .unwrap_or_default()
                    .contains("Ctrl+,")
            );
            for id in ids {
                assert!(window.find(id).visible(), "{id} hidden in English layout");
            }

            window.click("options-btn", cx);
            window.render_frame(cx);
            assert!(window.find("options-x-btn").visible());
            window.click("options-close-btn", cx);
            window.render_frame(cx);
            assert!(window.try_find("options-x-btn").is_none());

            app.update(cx, |app, _| {
                app.git_backend = GitConfigBackend::new(
                    "rdiff-definitely-missing-git-binary",
                    GitTarget::File(std::env::temp_dir().join("rdiff-unused-test.gitconfig")),
                );
            });
            window.click("settings-btn", cx);
            window.render_frame(cx);
            assert!(window.find("settings-x-btn").visible());
            assert_eq!(window.find("settings-close-btn").label(), Some("Close"));
            window.click("settings-tab-git", cx);
            window.render_frame(cx);
            for id in [
                "settings-tab-appearance",
                "settings-tab-editor",
                "settings-tab-colors",
                "settings-tab-diff-merge",
                "settings-tab-git",
                "settings-tab-shortcuts",
                "settings-tab-recent",
                "settings-git-scope-global",
                "settings-git-scope-local",
                "settings-git-install-diff-btn",
                "settings-git-uninstall-diff-btn",
                "settings-git-install-merge-btn",
                "settings-git-uninstall-merge-btn",
                "settings-git-refresh-btn",
            ] {
                assert!(
                    window.find(id).visible(),
                    "{id} hidden in English 1000x640 Git settings page"
                );
            }
            window.click("settings-close-btn", cx);
            window.render_frame(cx);
            assert!(app.read_with(cx, |app, _| app.modal.is_none()));
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn language_picker_switches_input_and_output_grammars_and_filters(cx: &mut TestAppContext) {
        let mut session =
            file_session(&[("a.txt", "fn main() {\n}\n"), ("b.txt", "fn main() {\n}\n")]);
        session.merge = true;
        session.output = Some(PathBuf::from("merged.txt"));
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.input_language(0), None);
                assert!(app.input_syntax_lines(0).is_none());
            });
            assert!(
                window
                    .find("pane-language-0")
                    .label()
                    .unwrap_or_default()
                    .contains("纯文本")
            );
            window.click("pane-language-0", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.picker, Some(Picker::LanguageInput(0)));
            });
            assert!(window.try_find("pane-language-0-auto").is_some());
            assert!(window.try_find("pane-language-0-plain").is_some());

            app.update(cx, |app, cx| {
                app.language_filter_input.update(cx, |state, cx| {
                    state.set_value("rust", window, cx);
                });
            });
            window.render_frame(cx);
            assert!(window.try_find("pane-language-0-option-rust").is_some());
            assert!(window.try_find("pane-language-0-option-python").is_none());
            window.click("pane-language-0-option-rust", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.picker, None);
                assert_eq!(app.session.input_language(0).as_deref(), Some("Rust"));
                assert_eq!(app.session.output_language().as_deref(), Some("Rust"));
            });
            assert!(
                window
                    .find("pane-language-0")
                    .label()
                    .unwrap_or_default()
                    .contains("Rust")
            );

            // `C`, `C#`, and `C++` used to collapse to the same picker id.
            window.click("pane-language-0", cx);
            window.render_frame(cx);
            app.update(cx, |app, cx| {
                app.language_filter_input.update(cx, |state, cx| {
                    state.set_value("c", window, cx);
                });
            });
            window.render_frame(cx);
            assert!(window.try_find("pane-language-0-option-c").is_some());
            assert!(window.try_find("pane-language-0-option-c-sharp").is_some());
            assert!(
                window
                    .try_find("pane-language-0-option-c-plus-plus")
                    .is_some()
            );
            app.update(cx, |app, cx| {
                app.language_filter_input.update(cx, |state, cx| {
                    state.set_value("c++", window, cx);
                });
            });
            window.render_frame(cx);
            window.click("pane-language-0-option-c-plus-plus", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.input_language(0).as_deref(), Some("C++"));
            });
            assert!(
                window
                    .find("pane-language-0")
                    .label()
                    .unwrap_or_default()
                    .contains("C++")
            );

            window.click("output-language-btn", cx);
            window.render_frame(cx);
            assert!(window.try_find("output-language-plain").is_some());
            window.click("output-language-plain", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.output_language(), None);
                assert!(app.output_syntax_lines().is_none());
            });
            window.click("output-language-btn", cx);
            window.render_frame(cx);
            window.click("output-language-auto", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.output_language().as_deref(), Some("C++"));
            });

            window.click("pane-language-0", cx);
            window.render_frame(cx);
            window.click("pane-language-0-plain", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.session.input_language(0), None);
                assert!(app.input_syntax_lines(0).is_none());
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn language_picker_closes_immediately_and_highlights_in_background(cx: &mut TestAppContext) {
        let mut session =
            file_session(&[("a.txt", "fn main() {\n}\n"), ("b.txt", "fn main() {\n}\n")]);
        session.merge = true;
        session.output = Some(PathBuf::from("merged.txt"));
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        let handle: gpui_kit::AnyWindowHandle = handle.into();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("pane-language-0", cx);
            window.render_frame(cx);
            app.update(cx, |app, cx| {
                app.language_filter_input.update(cx, |state, cx| {
                    state.set_value("rust", window, cx);
                });
            });
            window.render_frame(cx);
            window.click("pane-language-0-option-rust", cx);
            app.read_with(cx, |app, _| {
                assert_eq!(app.picker, None);
                assert_eq!(app.session.input_language(0).as_deref(), Some("Rust"));
                assert!(app.input_syntax[0].pending);
                assert!(app.output_syntax.pending);
            });
            window.render_frame(cx);
            assert!(window.try_find("pane-language-0-auto").is_none());
        })
        .unwrap();
        cx.run_until_parked();
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.input_syntax[0].pending);
                assert!(!app.output_syntax.pending);
                assert!(app.input_syntax_lines(0).is_some());
                assert!(app.output_syntax_lines().is_some());
            });
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn syntax_highlight_toggle_persists_and_controls_cached_spans(cx: &mut TestAppContext) {
        let mut session =
            file_session(&[("a.rs", "fn main() {\n}\n"), ("b.rs", "fn main() {\n}\n")]);
        session.merge = true;
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.settings.syntax_highlight);
                assert!(app.input_syntax_lines(0).is_some());
                assert!(app.output_syntax_lines().is_some());
            });
            let cached = app.read_with(cx, |app, _| app.input_syntax_lines(0).unwrap());
            app.update(cx, |app, cx| app.sync_models(cx));
            let reused = app.read_with(cx, |app, _| app.input_syntax_lines(0).unwrap());
            assert!(Arc::ptr_eq(&cached, &reused));
            window.click("options-btn", cx);
            window.render_frame(cx);
            window.click("opt-syntax-highlight-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.syntax_highlight);
                assert!(!app.settings.syntax_highlight);
                assert!(app.input_syntax_lines(0).is_none());
                assert!(app.output_syntax_lines().is_none());
                assert!(matches!(app.modal, Some(Modal::Options)));
            });
            let path = app.read_with(cx, |app, _| {
                assert!(matches!(app.modal, Some(Modal::Options)));
                app.settings.path_override.clone().unwrap()
            });
            let saved = Settings::load_from_path(&path).unwrap();
            assert!(!saved.syntax_highlight);

            window.click("opt-syntax-highlight-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(app.syntax_highlight);
                assert!(app.settings.syntax_highlight);
                assert!(app.input_syntax_lines(0).is_some());
            });
            window.click("options-close-btn", cx);
            window.render_frame(cx);

            window.click("settings-btn", cx);
            window.render_frame(cx);
            window.click("settings-tab-editor", cx);
            window.render_frame(cx);
            assert!(window.try_find("settings-syntax-highlight-btn").is_some());
            window.click("settings-syntax-highlight-btn", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                assert!(!app.syntax_highlight);
                assert!(!app.settings.syntax_highlight);
            });
            window.click("settings-close-btn", cx);
            window.render_frame(cx);
            assert!(app.read_with(cx, |app, _| app.modal.is_none()));
        })
        .unwrap();
    }

    #[test]
    fn syntax_cache_rejects_stale_generations() {
        let mut cache = SyntaxCacheState {
            generation: 2,
            ..SyntaxCacheState::default()
        };
        let spans = Arc::new(vec![vec![SyntaxSpan {
            start: 0,
            end: 2,
            kind: crate::syntax::SyntaxKind::Keyword,
        }]]);
        assert!(!cache.accept(1, Some(spans.clone())));
        assert!(cache.spans.is_none());
        assert!(cache.accept(2, Some(spans.clone())));
        assert!(cache.spans.is_some());
        assert!(!cache.pending);
    }

    #[gpui_kit::test]
    fn output_edit_refreshes_syntax_spans(cx: &mut TestAppContext) {
        let mut session = file_session(&[
            ("base.rs", "fn alpha() {}\n"),
            ("local.rs", "fn beta() {}\n"),
            ("remote.rs", "fn alpha() {}\n"),
        ]);
        session.merge = true;
        session.output = Some(PathBuf::from("out.rs"));
        session.compute(&[]).unwrap();
        let (handle, app, _saved) = open_app(cx, session, Settings::default());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let before = app.read_with(cx, |app, _| {
                assert_eq!(app.session.output_language().as_deref(), Some("Rust"));
                assert_eq!(
                    app.output_model.as_ref().unwrap().rows[0].text,
                    "fn beta() {}"
                );
                let spans = app.output_syntax.spans.as_ref().expect("output syntax");
                assert!(
                    spans[0]
                        .iter()
                        .any(|span| span.kind == crate::syntax::SyntaxKind::Keyword)
                );
                app.output_syntax.spans.clone().unwrap()
            });
            window.press("f2", cx);
            window.input(" // note", cx);
            window.render_frame(cx);
            app.read_with(cx, |app, _| {
                let spans = app.output_syntax.spans.as_ref().expect("refreshed syntax");
                assert!(
                    spans[0]
                        .iter()
                        .any(|span| span.kind == crate::syntax::SyntaxKind::Comment)
                );
                assert!(!Arc::ptr_eq(&before, spans));
            });
        })
        .unwrap();
    }

    fn has_han(text: &str) -> bool {
        text.chars()
            .any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch))
    }

    fn han_literals(source: &str) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        let mut chars = source.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch != '"' {
                continue;
            }
            let mut literal = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(next) = chars.next() {
                            literal.push(next);
                        }
                    }
                    '"' => break,
                    other => literal.push(other),
                }
            }
            if has_han(&literal) {
                out.insert(literal);
            }
        }
        out
    }

    #[test]
    fn locale_dictionary_covers_ui_literals_and_english_has_no_chinese() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let en_text = std::fs::read_to_string(root.join("locales/en.yml")).unwrap();
        let zh_text = std::fs::read_to_string(root.join("locales/zh-CN.yml")).unwrap();
        assert!(zh_text.contains("_version: 1"));
        let mut en_keys = std::collections::BTreeSet::new();
        for line in en_text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix('"') {
                let (key, value) = rest
                    .split_once("\": \"")
                    .and_then(|(key, rest)| rest.strip_suffix('"').map(|value| (key, value)))
                    .unwrap_or_else(|| panic!("bad en.yml line: {trimmed}"));
                assert!(en_keys.insert(key.to_owned()), "duplicate en key: {key}");
                assert!(
                    !has_han(value),
                    "English translation still contains Chinese: {key} => {value}"
                );
            }
        }
        let app_source = std::fs::read_to_string(root.join("src/ui/app.rs")).unwrap();
        let app_ui = app_source.split("mod tests").next().unwrap();
        let export_source = std::fs::read_to_string(root.join("src/export.rs")).unwrap();
        let export_ui = export_source.split("mod tests").next().unwrap();
        let mut literals = han_literals(app_ui);
        literals.extend(han_literals(export_ui));
        for key in &literals {
            assert!(
                en_keys.contains(key),
                "missing English translation for UI literal: {key}"
            );
            let translated = translate("en", key);
            assert_ne!(
                &translated, key,
                "English lookup fell back to Chinese: {key}"
            );
            assert!(!has_han(&translated), "English value has Chinese: {key}");
        }
        assert_eq!(translate("zh-CN", "保存"), "保存");
        assert_eq!(translate("en", "保存"), "Save");
        assert_eq!(
            translate_args("en", "已保存到 %{path}", &[("path", "x.txt")]),
            "Saved to x.txt"
        );
    }
}
