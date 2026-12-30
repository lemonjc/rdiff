//! GPUI user interface for rdiff.

pub mod app;
pub mod language_icon;
pub mod paint;
pub mod style;

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{Theme, TitleBar};
use gpui_kit::{
    AppContext as _, TaskExt as _, Window, WindowAppearance, WindowBounds, WindowOptions, px, size,
};

use crate::session::Session;
use crate::settings::{Settings, ThemePref};

pub use app::RdiffApp;

/// Apply the theme preference to the window.
pub fn apply_theme(preference: ThemePref, window: &mut Window, cx: &mut gpui_kit::App) {
    let mode = match preference {
        ThemePref::Light => gpui_kit::component::ThemeMode::Light,
        ThemePref::Dark => gpui_kit::component::ThemeMode::Dark,
        ThemePref::System => match window.appearance() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => {
                gpui_kit::component::ThemeMode::Dark
            }
            _ => gpui_kit::component::ThemeMode::Light,
        },
    };
    Theme::change(mode, Some(window), cx);
}

fn app_window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    let bytes = include_bytes!("../../assets/rdiff-256.png");
    image::load_from_memory(bytes)
        .ok()
        .map(|image| std::sync::Arc::new(image.to_rgba8()))
}

/// Run the GPUI window; returns the process exit code once the window closes.
///
/// Exit code is 0 when the merge output was saved (or the session is a plain
/// diff / binary view) and 1 when a merge was closed without saving.
pub fn run(session: Session, settings: Settings) -> i32 {
    let saved_ok = Rc::new(Cell::new(!session.merge_active()));
    let result_flag = saved_ok.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let (window_w, window_h) = settings.window_size();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(
                    None,
                    size(px(window_w), px(window_h)),
                    cx,
                )),
                window_min_size: Some(size(px(1000.), px(640.))),
                app_id: Some("rdiff".into()),
                icon: app_window_icon(),
                ..TitleBar::window_options()
            };
            let settings = settings.clone();
            let saved_ok = saved_ok.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| RdiffApp::new(session, settings, saved_ok, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });

    if result_flag.get() { 0 } else { 1 }
}
