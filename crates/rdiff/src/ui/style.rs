//! Shared visual tokens and small element builders for the rdiff chrome.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    switch::Switch,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, ElementId, Hsla, IntoElement as _, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

pub const TITLE_BAR_HEIGHT: f32 = 40.0;
pub const COMMAND_BAR_HEIGHT: f32 = 44.0;
pub const FIND_BAR_HEIGHT: f32 = 34.0;
pub const PANE_HEADER_HEIGHT: f32 = 32.0;
pub const STATUS_BAR_HEIGHT: f32 = 28.0;
pub const SPLITTER_HIT_SIZE: f32 = 8.0;
pub const SPLITTER_LINE_REST: f32 = 1.0;
pub const SPLITTER_LINE_ACTIVE: f32 = 3.0;
pub const SPLITTER_HOVER_ALPHA: f32 = 0.12;
pub const SPLITTER_ACTIVE_ALPHA: f32 = 0.22;

/// Semantic Lucide icon names used by the application chrome.
pub mod icons {
    use gpui_kit::assets::IconName;

    pub const OPEN: IconName = IconName::FolderOpen;
    pub const SAVE: IconName = IconName::Save;
    pub const SAVE_AS: IconName = IconName::SaveAll;
    pub const PASTE: IconName = IconName::ClipboardPaste;
    pub const RELOAD: IconName = IconName::RefreshCw;
    pub const PREV_DELTA: IconName = IconName::ChevronUp;
    pub const NEXT_DELTA: IconName = IconName::ChevronDown;
    pub const PREV_UNSOLVED: IconName = IconName::ChevronUp;
    pub const NEXT_UNSOLVED: IconName = IconName::ChevronDown;
    pub const SEARCH: IconName = IconName::Search;
    pub const VIEW: IconName = IconName::Eye;
    pub const MINUS: IconName = IconName::Minus;
    pub const PLUS: IconName = IconName::Plus;
    pub const MERGE: IconName = IconName::GitMerge;
    pub const CURRENT_DELTA: IconName = IconName::LocateFixed;
    pub const WHITESPACE: IconName = IconName::Pilcrow;
    pub const OPTIONS: IconName = IconName::SlidersHorizontal;
    pub const MORE: IconName = IconName::Ellipsis;
    pub const THEME_SYSTEM: IconName = IconName::Monitor;
    pub const THEME_LIGHT: IconName = IconName::Sun;
    pub const THEME_DARK: IconName = IconName::Moon;
    pub const SETTINGS: IconName = IconName::Settings;
    pub const MANUAL_ADD: IconName = IconName::ListPlus;
    pub const MANUAL_CLEAR: IconName = IconName::ListX;
    pub const REPLACE: IconName = IconName::FilePenLine;
    pub const CLEAR: IconName = IconName::X;
    pub const CLOSE: IconName = IconName::X;
    pub const EXPORT_HTML: IconName = IconName::FileDown;
    pub const STATS: IconName = IconName::ChartColumn;
    pub const AUTO_SOLVE: IconName = IconName::WandSparkles;
    pub const GLOBAL: IconName = IconName::ListChecks;
    pub const SPLIT: IconName = IconName::Scissors;
    pub const JOIN: IconName = IconName::Combine;
    pub const ALERT: IconName = IconName::TriangleAlert;
    pub const CHECK: IconName = IconName::Check;
    pub const FILE: IconName = IconName::FileText;
    pub const RECENT: IconName = IconName::Clock;
    pub const RESET: IconName = IconName::RotateCcw;
    pub const REGEX: IconName = IconName::Regex;
    pub const INFO: IconName = IconName::Info;
    pub const AUTO_ADVANCE: IconName = IconName::Play;
    pub const EDIT: IconName = IconName::SquarePen;
    pub const COPY: IconName = IconName::Copy;
}

pub fn tint(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
}

/// A standalone icon colored to match the surrounding chrome.
pub fn icon(name: IconName, color: Hsla, size: f32) -> Icon {
    Icon::new(name).with_size(px(size)).text_color(color)
}

/// Original rdiff brand mark (monochrome, tinted by caller).
pub fn brand_mark(size: f32, color: Hsla) -> AnyElement {
    gpui_kit::svg()
        .data(include_bytes!("../../assets/rdiff-mark.svg"))
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

/// Ghost icon button with a 28px hit target and tooltip.
pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    tooltip: impl Into<SharedString>,
) -> Button {
    let tooltip: SharedString = tooltip.into();
    Button::new(id)
        .small()
        .ghost()
        .size(px(28.))
        .icon(Icon::new(name))
        .accessibility_label(tooltip.clone())
        .tooltip(tooltip)
}

/// Single-select/toggle button: selected styling is visually explicit
/// (primary fill) while preserving the pressed state for assistive tech.
pub fn choice_button(button: Button, selected: bool) -> Button {
    if selected {
        button.primary().selected(true).toggled(true)
    } else {
        button.ghost().selected(false).toggled(false)
    }
}

/// Ghost button with icon + label and a 28px height target.
pub fn label_button(
    id: impl Into<ElementId>,
    name: IconName,
    label: impl Into<SharedString>,
    tooltip: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .h(px(28.))
        .icon(Icon::new(name))
        .label(label)
        .tooltip(tooltip)
}

/// Compact status/count badge.
pub fn pill(label: impl Into<SharedString>, fg: Hsla, bg: Hsla) -> Div {
    div()
        .h(px(20.))
        .px_2()
        .rounded_full()
        .flex()
        .items_center()
        .text_xs()
        .text_color(fg)
        .bg(bg)
        .child(label.into())
}

pub fn divider_v(cx: &App) -> Div {
    div().h(px(18.)).w(px(1.)).flex_none().bg(cx.theme().border)
}

pub fn divider_h(cx: &App) -> Div {
    div().h(px(1.)).w_full().bg(cx.theme().border)
}

/// Rounded, bordered dialog surface shared by every modal panel.
pub fn modal_shell(cx: &App, width: f32) -> Div {
    div()
        .w(px(width))
        .max_h(px(680.))
        .flex()
        .flex_col()
        .rounded_xl()
        .bg(cx.theme().popover)
        .border_1()
        .border_color(cx.theme().border)
        .shadow_lg()
        .overflow_hidden()
}

/// Dialog header with an accented icon tile and title. Callers append their
/// close button (if any) to the returned row.
pub fn modal_header(cx: &App, name: IconName, title: impl Into<SharedString>) -> Div {
    h_flex()
        .flex_none()
        .px_4()
        .py_3()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .size(px(24.))
                .rounded_md()
                .bg(tint(cx.theme().primary, 0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(name, cx.theme().primary, 14.)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_sm()
                .font_medium()
                .child(title.into()),
        )
}

/// Dialog body with consistent padding and spacing.
pub fn modal_body() -> Div {
    v_flex().flex_1().min_h_0().p_4().gap_3()
}

/// Dialog footer with right-aligned actions.
pub fn modal_footer(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .justify_end()
        .gap_2()
        .px_4()
        .py_3()
        .border_t_1()
        .border_color(cx.theme().border)
}

/// Settings row with a 220px label column and a controlled Switch.
pub fn setting_switch_row(
    label: impl Into<SharedString>,
    id: impl Into<ElementId>,
    checked: bool,
    on_click: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    let label: SharedString = label.into();
    h_flex()
        .gap_2()
        .items_center()
        .child(div().w(px(220.)).text_xs().child(label.clone()))
        .child(
            Switch::new(id)
                .small()
                .checked(checked)
                .accessibility_label(label)
                .on_click(on_click),
        )
}

/// Left-aligned menu row with optional shortcut hint. Returns a real Button so
/// headless queries and keyboard/accessibility semantics stay native.
pub fn menu_item(
    fg: Hsla,
    muted: Hsla,
    id: impl Into<ElementId>,
    name: IconName,
    label: impl Into<SharedString>,
    shortcut: Option<SharedString>,
    disabled: bool,
) -> Button {
    let content = div()
        .w_full()
        .flex()
        .items_center()
        .gap_2()
        .text_color(fg)
        .child(icon(name, if disabled { tint(fg, 0.45) } else { fg }, 14.))
        .child(div().flex_1().min_w_0().truncate().child(label.into()))
        .when_some(shortcut, |this, shortcut| {
            this.child(div().text_color(muted).child(shortcut))
        });
    Button::new(id)
        .small()
        .ghost()
        .h(px(28.))
        .w_full()
        .justify_start()
        .child(content)
        .disabled(disabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::rgb;

    #[test]
    fn embedded_icon_assets_are_valid() {
        let svg = include_bytes!("../../assets/rdiff.svg");
        let mark = include_bytes!("../../assets/rdiff-mark.svg");
        let png = include_bytes!("../../assets/rdiff-256.png");
        let ico = include_bytes!("../../assets/rdiff.ico");
        assert!(svg.starts_with(b"<svg"));
        assert!(String::from_utf8_lossy(svg).contains("#22C55E"));
        assert!(mark.starts_with(b"<svg"));
        assert!(String::from_utf8_lossy(mark).contains("currentColor"));
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 7);
    }

    #[test]
    fn tint_preserves_rgb_and_sets_alpha() {
        let color = Hsla::from(rgb(0x336699));
        let tinted = tint(color, 0.25);
        assert_eq!(tinted.h, color.h);
        assert_eq!(tinted.s, color.s);
        assert_eq!(tinted.l, color.l);
        assert_eq!(tinted.a, 0.25);
    }
}
