//! Unified rendering boundary between the application shell and plugin views.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{component::input::InputState, *};

use crate::{i18n::I18n, theme::AppTheme, update::UpdateStatus};

use super::{
    PluginEvent, PluginId, PluginManager, clipboard::view as clipboard_view,
    launcher::view as launcher_view, protocol::CommandAction, settings::view as settings_view,
};

pub type EventHandler = Rc<dyn for<'a, 'b> Fn(PluginEvent, &'a mut Window, &'b mut App)>;

pub struct HostRenderContext<'a> {
    pub plugins: &'a PluginManager,
    pub input: &'a Entity<InputState>,
    pub panel_width_input: &'a Entity<InputState>,
    pub panel_height_input: &'a Entity<InputState>,
    pub scroll: &'a ScrollHandle,
    pub clipboard_scroll: &'a UniformListScrollHandle,
    pub clipboard_preview_image: Option<Arc<RenderImage>>,
    pub selected: usize,
    pub status: Option<String>,
    pub i18n: &'a I18n,
    pub theme: &'a AppTheme,
    pub on_event: EventHandler,
    pub recording_shortcut: Option<u64>,
    pub editing_shortcut_query: Option<u64>,
    pub shortcut_conflicts: Vec<u64>,
    pub update_status: &'a UpdateStatus,
}

pub fn render(window: &mut Window, cx: &mut App, ctx: HostRenderContext<'_>) -> AnyElement {
    match ctx.plugins.active() {
        PluginId::Launcher => {
            let handler = ctx.on_event.clone();
            let on_activate: launcher_view::ActivateHandler = Rc::new(move |action, window, cx| {
                handler(PluginEvent::Action(action), window, cx);
            });
            launcher_view::render(
                ctx.input,
                ctx.scroll,
                ctx.plugins.launcher(),
                ctx.plugins.results(),
                ctx.selected,
                ctx.status,
                ctx.i18n,
                ctx.theme,
                on_activate,
            )
        }
        PluginId::Clipboard => {
            let back_handler = ctx.on_event.clone();
            let activate_handler = ctx.on_event.clone();
            let sort_handler = ctx.on_event.clone();
            let filter_handler = ctx.on_event.clone();
            let favorite_handler = ctx.on_event.clone();
            let preview_handler = ctx.on_event.clone();
            let clear_handler = ctx.on_event.clone();
            let url_handler = ctx.on_event.clone();
            let reveal_path_handler = ctx.on_event.clone();
            let open_plugin_handler = ctx.on_event.clone();
            let on_back: clipboard_view::BackHandler = Rc::new(move |window, cx| {
                back_handler(PluginEvent::Back, window, cx);
            });
            let on_activate: clipboard_view::ActivateHandler = Rc::new(move |index, window, cx| {
                activate_handler(PluginEvent::PasteClipboard(index), window, cx);
            });
            let on_sort: clipboard_view::SortHandler = Rc::new(move |mode, window, cx| {
                sort_handler(PluginEvent::ClipboardSort(mode), window, cx);
            });
            let on_filter: clipboard_view::FilterHandler = Rc::new(move |mode, window, cx| {
                filter_handler(PluginEvent::ClipboardFilter(mode), window, cx);
            });
            let on_toggle_favorite: clipboard_view::FavoriteHandler =
                Rc::new(move |index, window, cx| {
                    favorite_handler(PluginEvent::ToggleClipboardFavorite(index), window, cx);
                });
            let on_toggle_preview: clipboard_view::PreviewToggleHandler =
                Rc::new(move |window, cx| {
                    preview_handler(PluginEvent::ToggleClipboardPreview, window, cx);
                });
            let on_clear: clipboard_view::ClearHandler = Rc::new(move |window, cx| {
                clear_handler(PluginEvent::ClearClipboard, window, cx);
            });
            let on_open_url: clipboard_view::OpenUrlHandler = Rc::new(move |url, window, cx| {
                url_handler(PluginEvent::Action(CommandAction::Url(url)), window, cx);
            });
            let on_reveal_path: clipboard_view::RevealPathHandler =
                Rc::new(move |path, window, cx| {
                    reveal_path_handler(
                        PluginEvent::Action(CommandAction::RevealPath(path)),
                        window,
                        cx,
                    );
                });
            let on_open_in_plugin: clipboard_view::OpenInPluginHandler =
                Rc::new(move |plugin, text, window, cx| {
                    open_plugin_handler(PluginEvent::OpenInPlugin { plugin, text }, window, cx);
                });
            clipboard_view::render(
                window,
                cx,
                ctx.input,
                ctx.clipboard_scroll,
                ctx.plugins.clipboard().current_entries(),
                ctx.plugins.clipboard().filtered_len(),
                ctx.plugins.clipboard().sort_mode(),
                ctx.plugins.clipboard().filter_mode(),
                ctx.plugins.clipboard().preview_open(),
                ctx.clipboard_preview_image,
                ctx.selected,
                ctx.status,
                ctx.i18n,
                ctx.theme,
                on_back,
                on_activate,
                on_sort,
                on_filter,
                on_toggle_favorite,
                on_toggle_preview,
                on_clear,
                on_open_url,
                on_reveal_path,
                on_open_in_plugin,
            )
        }
        PluginId::Json => ctx
            .plugins
            .json()
            .map(|p| p.page().clone().into_any_element())
            .unwrap_or_else(|| gpui_kit::div().into_any_element()),
        PluginId::Yaml => ctx
            .plugins
            .yaml()
            .map(|p| p.page().clone().into_any_element())
            .unwrap_or_else(|| gpui_kit::div().into_any_element()),
        PluginId::Markdown => ctx
            .plugins
            .markdown()
            .map(|p| p.page().clone().into_any_element())
            .unwrap_or_else(|| gpui_kit::div().into_any_element()),
        PluginId::Translate => ctx
            .plugins
            .translate()
            .map(|p| p.page().clone().into_any_element())
            .unwrap_or_else(|| gpui_kit::div().into_any_element()),
        PluginId::Codec => ctx
            .plugins
            .codec()
            .map(|p| p.page().clone().into_any_element())
            .unwrap_or_else(|| gpui_kit::div().into_any_element()),
        PluginId::Settings => {
            let back_handler = ctx.on_event.clone();
            let change_handler = ctx.on_event;
            let section_handler = change_handler.clone();
            let shortcut_handler = section_handler.clone();
            let update_handler = section_handler.clone();
            let release_handler = section_handler.clone();
            let download_handler = section_handler.clone();
            let install_handler = section_handler.clone();
            let on_back: settings_view::BackHandler = Rc::new(move |window, cx| {
                back_handler(PluginEvent::Back, window, cx);
            });
            let on_change: settings_view::ChangeHandler = Rc::new(move |change, window, cx| {
                change_handler(PluginEvent::Settings(change), window, cx);
            });
            let on_section: settings_view::SectionHandler = Rc::new(move |section, window, cx| {
                section_handler(PluginEvent::SettingsSection(section), window, cx);
            });
            let on_shortcut: settings_view::ShortcutHandler = Rc::new(move |event, window, cx| {
                shortcut_handler(PluginEvent::ShortcutBinding(event), window, cx);
            });
            let on_check_updates: settings_view::CheckUpdatesHandler =
                Rc::new(move |window, cx| {
                    update_handler(PluginEvent::CheckForUpdates, window, cx);
                });
            let on_open_release: settings_view::OpenReleaseHandler =
                Rc::new(move |url, window, cx| {
                    release_handler(PluginEvent::Action(CommandAction::Url(url)), window, cx);
                });
            let on_download_update: settings_view::DownloadUpdateHandler =
                Rc::new(move |version, url, window, cx| {
                    download_handler(PluginEvent::DownloadUpdate { version, url }, window, cx);
                });
            let on_install_update: settings_view::InstallUpdateHandler =
                Rc::new(move |version, package_path, window, cx| {
                    install_handler(
                        PluginEvent::InstallUpdate {
                            version,
                            package_path,
                        },
                        window,
                        cx,
                    );
                });
            settings_view::render(
                ctx.input,
                ctx.panel_width_input,
                ctx.panel_height_input,
                ctx.plugins.setting_definitions(ctx.i18n),
                ctx.plugins.shortcuts().bindings().to_vec(),
                ctx.recording_shortcut,
                ctx.editing_shortcut_query,
                ctx.shortcut_conflicts,
                ctx.plugins.settings().section(),
                ctx.plugins.system(),
                ctx.i18n,
                ctx.theme,
                on_back,
                on_change,
                on_section,
                on_shortcut,
                ctx.update_status,
                on_check_updates,
                on_open_release,
                on_download_update,
                on_install_update,
                ctx.plugins
                    .web_search_settings()
                    .expect("web search settings initialized on open")
                    .clone(),
                ctx.plugins
                    .translate()
                    .expect("translate plugin initialized on settings open")
                    .settings_page()
                    .clone(),
            )
        }
        PluginId::System | PluginId::Shortcuts => {
            unreachable!("service plugins do not render pages")
        }
    }
}
