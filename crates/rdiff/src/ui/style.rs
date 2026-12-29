//! Shared visual tokens and small element builders for the rdiff chrome.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, Div, ElementId, Hsla, ParentElement as _, SharedString, Styled as _, div, px};

pub const TITLE_BAR_HEIGHT: f32 = 40.0;
pub const COMMAND_BAR_HEIGHT: f32 = 44.0;

/// Semantic Lucide icon names used by the application chrome.
pub mod icons {
    use gpui_kit::assets::IconName;

    pub const BRAND: IconName = IconName::GitCompareArrows;
    pub const OPEN: IconName = IconName::FolderOpen;
    pub const SAVE: IconName = IconName::Save;
    pub const SAVE_AS: IconName = IconName::SaveAll;
    pub const PASTE: IconName = IconName::ClipboardPaste;
    pub const RELOAD: IconName = IconName::RefreshCw;
    pub const PREV_DELTA: IconName = IconName::ChevronUp;
    pub const NEXT_DELTA: IconName = IconName::ChevronDown;
    pub const SEARCH: IconName = IconName::Search;
    pub const MERGE: IconName = IconName::GitMerge;
    pub const WHITESPACE: IconName = IconName::Pilcrow;
    pub const OPTIONS: IconName = IconName::SlidersHorizontal;
    pub const MORE: IconName = IconName::Ellipsis;
    pub const THEME_SYSTEM: IconName = IconName::Monitor;
    pub const THEME_LIGHT: IconName = IconName::Sun;
    pub const THEME_DARK: IconName = IconName::Moon;
    pub const SETTINGS: IconName = IconName::Settings;
    pub const MANUAL_ADD: IconName = IconName::ListPlus;
    pub const MANUAL_CLEAR: IconName = IconName::ListX;
}

pub fn tint(mut color: Hsla, alpha: f32) -> Hsla {
    color.a = alpha;
    color
}

/// A standalone icon colored to match the surrounding chrome.
pub fn icon(name: IconName, color: Hsla, size: f32) -> Icon {
    Icon::new(name).with_size(px(size)).text_color(color)
}

/// Ghost icon button with a 28px hit target and tooltip.
pub fn icon_button(
    id: impl Into<ElementId>,
    name: IconName,
    tooltip: impl Into<SharedString>,
) -> Button {
    Button::new(id)
        .small()
        .ghost()
        .size(px(28.))
        .icon(Icon::new(name))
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
    fn tint_preserves_rgb_and_sets_alpha() {
        let color = Hsla::from(rgb(0x336699));
        let tinted = tint(color, 0.25);
        assert_eq!(tinted.h, color.h);
        assert_eq!(tinted.s, color.s);
        assert_eq!(tinted.l, color.l);
        assert_eq!(tinted.a, 0.25);
    }
}
