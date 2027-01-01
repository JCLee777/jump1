//! Application bootstrap and module boundaries for Jump1.

mod app;
#[cfg(test)]
mod e2e_tests;
mod hotkey;
mod i18n;
mod icon;
mod network;
mod platform;
mod plugin;
mod qrcode;
mod state;
mod text_search;
mod theme;
mod ui;
mod update;

use app::Jump1Shell;
use gpui_kit::{component::theme::Theme, *};
use plugin::system::ThemeChoice;
use theme::{apply_accent_color, apply_scrollbar_colors};

pub fn run() {
    #[cfg(target_os = "windows")]
    if !platform::acquire_single_instance() {
        return;
    }

    #[cfg(target_os = "windows")]
    let start_in_background = std::env::args_os().any(|argument| argument == "--background");
    #[cfg(not(target_os = "windows"))]
    let start_in_background = false;

    let app = application()
        .with_http_client(network::gpui_http_client())
        .with_assets(gpui_kit::assets::Assets);
    #[cfg(target_os = "macos")]
    let app = app.with_windowing(WindowingRequest::Headless);

    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        #[cfg(target_os = "macos")]
        theme::install_transparent_root_surface(cx);
        let previous_application = platform::frontmost_application();
        if !start_in_background {
            cx.activate(true);
        }
        let preferences = state::Preferences::load();
        match preferences.theme {
            ThemeChoice::System => Theme::sync_system_appearance(None, cx),
            ThemeChoice::Light => Theme::change(component::theme::ThemeMode::Light, None, cx),
            ThemeChoice::Dark => Theme::change(component::theme::ThemeMode::Dark, None, cx),
        }
        apply_scrollbar_colors(cx);

        let bounds = Bounds::centered(None, theme::window_size(preferences.panel_size), cx);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                focus: !start_in_background,
                show: !start_in_background,
                titlebar: Some(TitlebarOptions {
                    appears_transparent: true,
                    ..Default::default()
                }),
                app_owns_titlebar_drag: true,
                is_resizable: true,
                is_minimizable: false,
                window_min_size: Some(theme::window_min_size()),
                window_decorations: Some(WindowDecorations::Client),
                window_background: WindowBackgroundAppearance::Blurred,
                kind: if cfg!(target_os = "macos") {
                    WindowKind::Floating
                } else {
                    WindowKind::Normal
                },
                ..Default::default()
            },
            cx,
            |window, cx| {
                #[cfg(target_os = "macos")]
                {
                    platform::hide_window_controls(window);
                    platform::configure_launcher_panel(window);
                }
                #[cfg(target_os = "windows")]
                platform::install_tray_icon(window);
                platform::center_window_on_pointer(window);
                Theme::sync_system_appearance(Some(window), cx);
                apply_scrollbar_colors(cx);
                let shell = cx.new(|cx| Jump1Shell::new(previous_application, window, cx));
                apply_accent_color(preferences.accent_color, cx);
                shell
            },
        )
        .expect("failed to open Jump1 window");
    });
}
