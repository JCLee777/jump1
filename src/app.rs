use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    base::InteractiveElementExt as _,
    component::{
        input::{InputEvent, InputState},
        theme::{Theme, ThemeMode},
    },
    prelude::*,
    *,
};

use crate::{
    hotkey::{self, GlobalShortcuts, ShortcutAction},
    i18n::{I18n, Message},
    platform,
    plugin::{
        ExternalOpenGuard, PluginCommand, PluginEvent, PluginId, PluginManager,
        clipboard::{
            ClipboardFilterMode, ClipboardFormat, ClipboardPreviewImageAsset,
            image_aspect_ratio as clipboard_image_aspect_ratio, view::ClipboardPinnedView,
        },
        host_view,
        protocol::{CommandAction, HostEffect, SearchResult},
        settings::SettingsChange,
        shortcuts::ShortcutBindingEvent,
        system::{SystemChange, ThemeChoice},
    },
    state::Preferences,
    theme::{
        AppTheme, MAX_PANEL_HEIGHT, MAX_PANEL_WIDTH, MIN_PANEL_HEIGHT, MIN_PANEL_WIDTH,
        PanelSizePreset, apply_accent_color, apply_scrollbar_colors,
        fit_window_size_to_aspect_ratio,
    },
    update::{UpdateStatus, is_newer_version},
};

pub(crate) struct Jump1Shell {
    action_input: Entity<InputState>,
    _action_subscription: Subscription,
    action_target: Option<MenuTarget>,
    action_scroll: ScrollHandle,
    action_index: usize,
    input: Entity<InputState>,
    _input_subscription: Subscription,
    panel_width_input: Entity<InputState>,
    _panel_width_subscription: Subscription,
    panel_height_input: Entity<InputState>,
    _panel_height_subscription: Subscription,
    _key_subscription: Subscription,
    _appearance_subscription: Subscription,
    _activation_subscription: Subscription,
    global_shortcuts: Option<GlobalShortcuts>,
    results_scroll: ScrollHandle,
    clipboard_results_scroll: UniformListScrollHandle,
    i18n: I18n,
    plugins: PluginManager,
    update_prompt_focus: FocusHandle,
    previous_update_focus: Option<FocusHandle>,
    update_status: UpdateStatus,
    dismissed_update_prompt: Option<String>,
    selected: usize,
    status: Option<String>,
    recording_shortcut: Option<u64>,
    editing_shortcut_query: Option<u64>,
    shortcut_conflicts: Vec<u64>,
    previous_application: Option<platform::ApplicationTarget>,
    external_open_guard: ExternalOpenGuard,
    panel_activated_at: Option<Instant>,
    pending_in_app_paste: Option<FocusHandle>,
    /// Test isolation: no global shortcuts, clipboard polling, app discovery,
    /// or update checks, and storage rooted in a temporary directory.
    isolated: bool,
}

struct MainWindowDragState {
    should_move: bool,
}

impl Render for MainWindowDragState {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

enum MenuTarget {
    Launcher(SearchResult),
    Clipboard(usize),
    ClipboardPicker(Option<FocusHandle>),
}

impl Jump1Shell {
    pub(crate) fn new(
        previous_application: Option<platform::ApplicationTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_inner(previous_application, None, window, cx)
    }

    #[cfg(test)]
    pub(crate) fn new_for_test(
        storage_root: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_inner(None, Some(storage_root), window, cx)
    }

    fn new_inner(
        previous_application: Option<platform::ApplicationTarget>,
        storage_root: Option<std::path::PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let isolated = storage_root.is_some();
        let preferences = match &storage_root {
            Some(root) => Preferences::load_from(&root.join("preferences.conf")),
            None => Preferences::load(),
        };
        let external_open_guard = ExternalOpenGuard::default();
        let i18n = I18n::new(preferences.locale);
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.text(Message::SearchPlaceholder))
        });
        let panel_size = preferences.panel_size;
        let action_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.text(Message::SearchActions)));
        let action_subscription = cx.subscribe(&action_input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.action_index = 0;
                this.action_scroll.scroll_to_item(0);
                cx.notify();
            }
        });
        let panel_width_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(i18n.text(Message::SettingsPanelWidth))
                .default_value(panel_size.custom_width.to_string())
                .step(10.)
                .min(f64::from(MIN_PANEL_WIDTH))
                .max(f64::from(MAX_PANEL_WIDTH))
                .validate(|value, _| value.chars().all(|character| character.is_ascii_digit()))
        });
        let panel_height_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(i18n.text(Message::SettingsPanelHeight))
                .default_value(panel_size.custom_height.to_string())
                .step(10.)
                .min(f64::from(MIN_PANEL_HEIGHT))
                .max(f64::from(MAX_PANEL_HEIGHT))
                .validate(|value, _| value.chars().all(|character| character.is_ascii_digit()))
        });
        let update_prompt_focus = cx.focus_handle();
        let input_subscription =
            cx.subscribe(&input, |this, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value().to_string();
                    if let Some(id) = this.editing_shortcut_query {
                        this.plugins.shortcuts_mut().set_query(id, query);
                    } else {
                        this.plugins.set_query(query);
                        this.start_file_search(cx);
                    }
                    this.selected = 0;
                    this.scroll_to_result(0);
                    if this.plugins.active() == PluginId::Clipboard
                        && this.plugins.clipboard().preview_open()
                    {
                        this.plugins.open_clipboard_preview(0);
                    }
                    this.status = None;
                    cx.notify();
                }
                _ => {}
            });
        let panel_width_subscription = cx.subscribe_in(
            &panel_width_input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let Ok(width) = input.read(cx).value().to_string().parse::<u32>() else {
                    return;
                };
                if !(MIN_PANEL_WIDTH..=MAX_PANEL_WIDTH).contains(&width) {
                    return;
                }
                let panel_size = this.plugins.system().panel_size();
                if panel_size.preset != PanelSizePreset::Custom || panel_size.custom_width == width
                {
                    return;
                }
                this.handle_plugin_event(
                    PluginEvent::Settings(SettingsChange::System(SystemChange::CustomPanelSize {
                        width,
                        height: panel_size.custom_height,
                    })),
                    window,
                    cx,
                );
            },
        );
        let panel_height_subscription = cx.subscribe_in(
            &panel_height_input,
            window,
            |this, input, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let Ok(height) = input.read(cx).value().to_string().parse::<u32>() else {
                    return;
                };
                if !(MIN_PANEL_HEIGHT..=MAX_PANEL_HEIGHT).contains(&height) {
                    return;
                }
                let panel_size = this.plugins.system().panel_size();
                if panel_size.preset != PanelSizePreset::Custom
                    || panel_size.custom_height == height
                {
                    return;
                }
                this.handle_plugin_event(
                    PluginEvent::Settings(SettingsChange::System(SystemChange::CustomPanelSize {
                        width: panel_size.custom_width,
                        height,
                    })),
                    window,
                    cx,
                );
            },
        );

        let input_focus = input.focus_handle(cx);
        let main_window_handle = window.window_handle();
        let shell = cx.entity().downgrade();
        let key_subscription = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != main_window_handle {
                return;
            }
            let handled = shell
                .update(cx, |shell, cx| {
                    if shell.update_prompt_is_visible() {
                        if event.keystroke.key == "escape"
                            && let UpdateStatus::Downloaded { version, .. } = &shell.update_status
                        {
                            shell.dismissed_update_prompt = Some(version.clone());
                            cx.notify();
                        }
                        return true;
                    }
                    if shell.action_target.is_some() {
                        return shell.handle_action_key(&event.keystroke, window, cx);
                    }
                    if shell.recording_shortcut.is_none()
                        && Self::clipboard_picker_key(&event.keystroke)
                        && window.focused(cx).is_some()
                        && !shell
                            .plugins
                            .clipboard()
                            .picker_items("", &shell.i18n)
                            .is_empty()
                    {
                        shell.open_clipboard_picker(window, cx);
                        return true;
                    }
                    if shell.plugins.active() == PluginId::Clipboard
                        && event.keystroke.key.eq_ignore_ascii_case("d")
                        && event.keystroke.modifiers.control
                    {
                        let Some(entry) = shell
                            .plugins
                            .clipboard()
                            .current_entries()
                            .get(shell.selected)
                            .map(|entry| (*entry).clone())
                        else {
                            return true;
                        };
                        let i18n = shell.i18n.clone();
                        let display = window.display(cx).or_else(|| cx.primary_display());
                        let display_id = display.as_ref().map(|display| display.id());
                        let image_aspect_ratio = (entry.format == ClipboardFormat::Image)
                            .then(|| clipboard_image_aspect_ratio(&entry))
                            .flatten();
                        let max_window_size = if entry.format == ClipboardFormat::Image {
                            display.as_ref().map_or_else(
                                || size(px(640.), px(480.)),
                                |display| {
                                    let bounds = display.visible_bounds();
                                    size(bounds.size.width * 0.5, bounds.size.height * 0.5)
                                },
                            )
                        } else {
                            size(px(640.), px(480.))
                        };
                        let window_size = image_aspect_ratio.map_or(max_window_size, |ratio| {
                            fit_window_size_to_aspect_ratio(max_window_size, ratio)
                        });
                        let window_min_size =
                            image_aspect_ratio.map_or(size(px(360.), px(240.)), |ratio| {
                                fit_window_size_to_aspect_ratio(size(px(360.), px(240.)), ratio)
                            });
                        let window_bounds = Bounds::centered(display_id, window_size, cx);
                        let options = WindowOptions {
                            window_bounds: Some(WindowBounds::Windowed(window_bounds)),
                            display_id,
                            titlebar: Some(TitlebarOptions {
                                appears_transparent: true,
                                ..Default::default()
                            }),
                            app_owns_titlebar_drag: true,
                            is_resizable: true,
                            is_minimizable: true,
                            window_min_size: Some(window_min_size),
                            window_decorations: Some(WindowDecorations::Client),
                            window_background: if cfg!(target_os = "macos") {
                                WindowBackgroundAppearance::Blurred
                            } else {
                                WindowBackgroundAppearance::Transparent
                            },
                            ..Default::default()
                        };
                        if let Err(error) = gpui_kit::open_window(options, cx, move |window, cx| {
                            platform::set_window_always_on_top(window);
                            if let Some(aspect_ratio) = image_aspect_ratio {
                                platform::set_window_aspect_ratio(window, aspect_ratio);
                            }
                            cx.new(|cx| {
                                ClipboardPinnedView::new(
                                    entry,
                                    i18n,
                                    image_aspect_ratio,
                                    window,
                                    cx,
                                )
                            })
                        }) {
                            eprintln!("failed to open pinned clipboard window: {error}");
                        }
                        return true;
                    }
                    let main_clipboard_preview_is_open = window.window_handle()
                        == main_window_handle
                        && shell.plugins.active() == PluginId::Clipboard
                        && shell.plugins.clipboard().preview_open();
                    if !input_focus.is_focused(window) && !main_clipboard_preview_is_open {
                        return false;
                    }
                    if Self::action_key(&event.keystroke)
                        && matches!(
                            shell.plugins.active(),
                            PluginId::Launcher | PluginId::Clipboard
                        )
                    {
                        let target = if shell.plugins.active() == PluginId::Clipboard {
                            (shell.selected < shell.current_count())
                                .then_some(MenuTarget::Clipboard(shell.selected))
                        } else {
                            shell
                                .plugins
                                .results()
                                .get(shell.selected)
                                .cloned()
                                .map(MenuTarget::Launcher)
                        };
                        if let Some(target) = target {
                            shell.action_target = Some(target);
                            shell.action_index = 0;
                            shell.action_scroll.scroll_to_item(0);
                            shell.action_input.update(cx, |input, cx| {
                                input.set_placeholder(
                                    shell.i18n.text(Message::SearchActions),
                                    window,
                                    cx,
                                );
                                input.set_value("", window, cx);
                            });
                            window.focus(&shell.action_input.focus_handle(cx), cx);
                            cx.notify();
                        }
                        return true;
                    }
                    if let Some(id) = shell.recording_shortcut {
                        if event.keystroke.key == "escape" {
                            shell.recording_shortcut = None;
                            cx.notify();
                            return true;
                        }
                        if let Some(shortcut) = hotkey::recorded_shortcut(&event.keystroke) {
                            if shell.plugins.shortcuts_mut().set_shortcut(id, shortcut) {
                                shell.recording_shortcut = None;
                                shell.editing_shortcut_query = Some(id);
                                shell.reload_shortcut_bindings();
                                let query = shell
                                    .plugins
                                    .shortcuts()
                                    .binding(id)
                                    .map(|binding| binding.query.clone())
                                    .unwrap_or_default();
                                shell.input.update(cx, |input, cx| {
                                    input.set_value(query, window, cx);
                                    input.set_placeholder(
                                        shell.i18n.text(Message::ShortcutTargetPlaceholder),
                                        window,
                                        cx,
                                    );
                                });
                            }
                            cx.notify();
                            return true;
                        }
                    }
                    if shell.editing_shortcut_query.is_some() && event.keystroke.key == "enter" {
                        shell.editing_shortcut_query = None;
                        cx.notify();
                        return true;
                    }
                    if shell.editing_shortcut_query.is_some() && event.keystroke.key == "escape" {
                        shell.editing_shortcut_query = None;
                        cx.notify();
                        return true;
                    }
                    match event.keystroke.key.as_str() {
                        "enter"
                            if shell.plugins.active() == PluginId::Launcher
                                && shell.plugins.launcher().files.is_some()
                                && (event.keystroke.modifiers.shift
                                    || event.keystroke.modifiers.alt
                                    || event.keystroke.modifiers.platform
                                    || event.keystroke.modifiers.control) =>
                        {
                            if let PluginCommand::Action(action) =
                                shell.plugins.activate(shell.selected)
                            {
                                let (path, project) = match action {
                                    CommandAction::Project(path) => (path, true),
                                    CommandAction::Path(path) => (path, false),
                                    _ => return false,
                                };
                                let modifiers = event.keystroke.modifiers;
                                if modifiers.alt {
                                    shell.copy_clipboard_text(path.display().to_string(), cx);
                                } else if modifiers.shift {
                                    shell.activate_command(
                                        CommandAction::RevealPath(path),
                                        window,
                                        cx,
                                    );
                                } else {
                                    shell.activate_command(
                                        CommandAction::OpenWith {
                                            path,
                                            tool: "VS Code".into(),
                                            project,
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            }
                            true
                        }
                        "tab" if shell.plugins.active() == PluginId::Clipboard => {
                            let next_filter = match shell.plugins.clipboard().filter_mode() {
                                ClipboardFilterMode::All => ClipboardFilterMode::Favorites,
                                ClipboardFilterMode::Favorites => ClipboardFilterMode::All,
                            };
                            shell.handle_plugin_event(
                                PluginEvent::ClipboardFilter(next_filter),
                                window,
                                cx,
                            );
                            true
                        }
                        "up" => {
                            shell.move_selection(-1, cx);
                            true
                        }
                        "left"
                            if shell.plugins.active() == PluginId::Launcher
                                && shell.plugins.launcher().query().trim().is_empty() =>
                        {
                            shell.move_selection(-1, cx);
                            true
                        }
                        "down" => {
                            shell.move_selection(1, cx);
                            true
                        }
                        "right" if shell.plugins.active() == PluginId::Clipboard => {
                            if shell.current_count() == 0 {
                                false
                            } else {
                                shell.plugins.open_clipboard_preview(shell.selected);
                                cx.notify();
                                true
                            }
                        }
                        "right"
                            if shell.plugins.active() == PluginId::Launcher
                                && shell.plugins.launcher().query().trim().is_empty() =>
                        {
                            shell.move_selection(1, cx);
                            true
                        }
                        "left"
                            if shell.plugins.active() == PluginId::Clipboard
                                && shell.plugins.clipboard().preview_open() =>
                        {
                            shell.close_clipboard_preview_and_focus_input(window, cx);
                            true
                        }
                        "enter"
                            if shell.plugins.active() == PluginId::Clipboard
                                && event.keystroke.modifiers.shift =>
                        {
                            if let PluginCommand::PasteClipboard(mut item) =
                                shell.plugins.activate(shell.selected)
                            {
                                // Strip native rich-text representations for plain-text paste.
                                item.native = None;
                                shell.paste_clipboard_item(item, window, cx);
                            }
                            true
                        }
                        "enter" => {
                            shell.activate_selected(window, cx);
                            true
                        }
                        "escape" => {
                            if shell.plugins.active() == PluginId::Clipboard
                                && shell.plugins.clipboard().preview_open()
                            {
                                shell.close_clipboard_preview_and_focus_input(window, cx);
                            } else if shell.plugins.active() != PluginId::Launcher {
                                shell.show_launcher(window, cx);
                            } else if !shell.plugins.launcher().query().is_empty() {
                                shell.reset_input(
                                    shell.plugins.input_placeholder(&shell.i18n),
                                    window,
                                    cx,
                                );
                            } else {
                                shell.recording_shortcut = None;
                                shell.editing_shortcut_query = None;
                                shell.hide_panel(window, cx);
                            }
                            true
                        }
                        _ => false,
                    }
                })
                .unwrap_or(false);
            if handled {
                cx.stop_propagation();
            }
        });
        let appearance_subscription = cx.observe_window_appearance(window, |this, window, cx| {
            match this.plugins.system().theme() {
                ThemeChoice::System => Theme::sync_system_appearance(Some(window), cx),
                ThemeChoice::Light => Theme::change(ThemeMode::Light, None, cx),
                ThemeChoice::Dark => Theme::change(ThemeMode::Dark, None, cx),
            }
            apply_scrollbar_colors(cx);
            let accent = this.plugins.system().accent_color();
            apply_accent_color(accent, cx);
            cx.notify();
        });
        let activation_subscription = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.external_open_guard.clear();
                if !this.isolated
                    && this.plugins.active() == PluginId::Launcher
                    && this.plugins.launcher().suggest
                    && this.refresh_suggestions(cx.read_from_clipboard().as_ref(), cx)
                    && this.plugins.launcher().query().is_empty()
                {
                    this.selected = 0;
                    this.scroll_to_result(0);
                }
                if !this.update_prompt_is_visible() {
                    if this.action_target.is_some() {
                        window.focus(&this.action_input.focus_handle(cx), cx);
                    } else {
                        this.focus_active_plugin(window, cx);
                    }
                }
                cx.notify();
            } else if this.isolated {
                // Headless tests keep the panel visible; focus loss is not a hide signal.
            } else if this.external_open_guard.should_preserve_panel() {
                // A link opened an external app; keep the launcher visible while focus moves.
            } else if this
                .panel_activated_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(200))
            {
                // Ignore transient resign-key notifications while the panel is taking focus
                // from another app's text input or IME session.
                if !platform::secure_input_enabled() {
                    cx.activate(true);
                }
                platform::show_panel_window(window);
            } else {
                this.hide_panel(window, cx);
            }
        });

        let event_shell = cx.entity().downgrade();
        let plugin_event_handler = Rc::new(move |event, window: &mut Window, cx: &mut App| {
            let _ = event_shell.update(cx, |shell, cx| {
                shell.handle_plugin_event(event, window, cx);
            });
        });
        let mut plugins = match storage_root {
            Some(root) => PluginManager::load_isolated(
                preferences,
                plugin_event_handler,
                external_open_guard.clone(),
                root,
                window,
                cx,
            ),
            None => PluginManager::load(
                preferences,
                plugin_event_handler,
                external_open_guard.clone(),
                window,
                cx,
            ),
        };
        let global_shortcuts = if isolated {
            None
        } else {
            GlobalShortcuts::register(plugins.shortcuts().bindings()).ok()
        };
        if let Some(shortcuts) = global_shortcuts.as_ref() {
            let launcher_id = shortcuts.launcher_id();
            let shortcut_actions = shortcuts.actions();
            let window_handle = window.window_handle();
            let shortcut_shell = cx.entity().downgrade();
            let (hotkey_tx, mut hotkey_rx) = futures::channel::mpsc::unbounded::<ShortcutAction>();
            hotkey::watch_actions(launcher_id, shortcut_actions, move |action| {
                let _ = hotkey_tx.unbounded_send(action);
            });
            cx.spawn(async move |_, cx| {
                use futures::StreamExt as _;

                while let Some(action) = hotkey_rx.next().await {
                    let alive = window_handle
                        .update(cx, |_, window, cx| {
                            shortcut_shell
                                .update(cx, |shell, cx| match action {
                                    ShortcutAction::ToggleLauncher => {
                                        shell.toggle_panel(window, cx)
                                    }
                                    ShortcutAction::RunBinding(id) => {
                                        if shell.update_prompt_is_visible() {
                                            if !platform::is_panel_visible(window) {
                                                shell.toggle_panel(window, cx);
                                            }
                                            return;
                                        }
                                        shell.run_shortcut_binding(id, window, cx)
                                    }
                                })
                                .is_ok()
                        })
                        .unwrap_or(false);
                    if !alive {
                        break;
                    }
                }
            })
            .detach();
        }
        let shortcut_conflicts = global_shortcuts
            .as_ref()
            .map(|shortcuts| shortcuts.conflicts().to_vec())
            .unwrap_or_default();

        window.focus(&input.focus_handle(cx), cx);

        if !isolated && let Some(item) = cx.read_from_clipboard() {
            plugins.refresh_suggestions(Some(&item));
            if let Some(job) = plugins.launcher_mut().suggestions.take_qr_job() {
                Self::spawn_suggestion_qr_scan(job, cx);
            }
            plugins.capture_clipboard(item);
        }

        if !isolated {
            let scan = cx
                .background_executor()
                .spawn(async { platform::discover_apps() });
            cx.spawn(async move |this, cx| {
                let apps = scan.await;
                let _ = this.update(cx, |shell, cx| {
                    shell.plugins.set_apps(apps);
                    cx.notify();
                });
            })
            .detach();

            let (app_change_tx, mut app_change_rx) = futures::channel::mpsc::unbounded::<()>();
            platform::watch_installed_apps(move || {
                let _ = app_change_tx.unbounded_send(());
            });
            cx.spawn(async move |this, cx| {
                use futures::StreamExt as _;

                while app_change_rx.next().await.is_some() {
                    while app_change_rx.try_recv().is_ok() {}
                    let apps = cx
                        .background_executor()
                        .spawn(async { platform::discover_apps() })
                        .await;
                    let Ok(()) = this.update(cx, |shell, cx| {
                        shell.plugins.set_apps(apps);
                        if shell.plugins.active() == PluginId::Launcher {
                            let count = shell.plugins.results().len();
                            if count == 0 {
                                shell.selected = 0;
                            } else if shell.selected >= count {
                                shell.selected = count - 1;
                            }
                        }
                        cx.notify();
                    }) else {
                        break;
                    };
                }
            })
            .detach();

            let timer = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                loop {
                    timer.timer(Duration::from_millis(700)).await;
                    let Ok(()) = main_window_handle.update(cx, |_, window, cx| {
                        let _ = this.update(cx, |shell, cx| {
                            if let Some(target) = platform::frontmost_application() {
                                shell.previous_application = Some(target);
                            }
                            if !shell.plugins.should_read_clipboard() {
                                return;
                            }
                            let item = cx.read_from_clipboard();
                            let suggestions_changed = shell.refresh_suggestions(item.as_ref(), cx);
                            let changed =
                                item.is_some_and(|item| shell.plugins.capture_clipboard(item));
                            if changed
                                && matches!(shell.action_target, Some(MenuTarget::Clipboard(_)))
                            {
                                shell.close_actions(window, cx);
                            }
                            if (changed && shell.plugins.active() == PluginId::Clipboard)
                                || (suggestions_changed
                                    && shell.plugins.active() == PluginId::Launcher
                                    && shell.plugins.launcher().query().trim().is_empty())
                            {
                                shell.selected = 0;
                                shell.scroll_to_result(0);
                                shell.plugins.update_clipboard_preview(0);
                                cx.notify();
                            }
                        });
                    }) else {
                        break;
                    };
                }
            })
            .detach();
        }

        #[cfg(any(
            target_os = "macos",
            all(target_os = "windows", target_arch = "x86_64")
        ))]
        if !isolated {
            let timer = cx.background_executor().clone();
            cx.spawn(async move |this, cx| {
                timer.timer(Duration::from_secs(5)).await;
                loop {
                    if this
                        .update(cx, |shell, cx| shell.check_for_updates(cx))
                        .is_err()
                    {
                        break;
                    }
                    timer.timer(Duration::from_secs(12 * 60 * 60)).await;
                }
            })
            .detach();
        }

        Self {
            action_input,
            _action_subscription: action_subscription,
            action_target: None,
            action_scroll: ScrollHandle::new(),
            action_index: 0,
            input,
            _input_subscription: input_subscription,
            panel_width_input,
            _panel_width_subscription: panel_width_subscription,
            panel_height_input,
            _panel_height_subscription: panel_height_subscription,
            _key_subscription: key_subscription,
            _appearance_subscription: appearance_subscription,
            _activation_subscription: activation_subscription,
            global_shortcuts,
            results_scroll: ScrollHandle::new(),
            clipboard_results_scroll: UniformListScrollHandle::new(),
            i18n,
            plugins,
            update_prompt_focus,
            previous_update_focus: None,
            update_status: UpdateStatus::default(),
            dismissed_update_prompt: None,
            selected: 0,
            status: None,
            recording_shortcut: None,
            editing_shortcut_query: None,
            shortcut_conflicts,
            previous_application,
            external_open_guard,
            panel_activated_at: None,
            pending_in_app_paste: None,
            isolated,
        }
    }

    #[cfg(test)]
    pub(crate) fn selected_index(&self) -> usize {
        self.selected
    }

    #[cfg(test)]
    pub(crate) fn active_plugin(&self) -> PluginId {
        self.plugins.active()
    }

    #[cfg(test)]
    pub(crate) fn launcher_query(&self) -> &str {
        self.plugins.launcher().query()
    }

    #[cfg(test)]
    pub(crate) fn result_count(&self) -> usize {
        self.plugins.results().len()
    }

    #[cfg(test)]
    pub(crate) fn plugins(&self) -> &PluginManager {
        &self.plugins
    }

    #[cfg(test)]
    pub(crate) fn seed_apps(&mut self, apps: Vec<crate::plugin::protocol::ApplicationEntry>) {
        self.plugins.set_apps(apps);
    }

    #[cfg(test)]
    pub(crate) fn refresh_suggestions_for_test(
        &mut self,
        item: Option<&ClipboardItem>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.refresh_suggestions(item, cx)
    }

    #[cfg(test)]
    pub(crate) fn status_text(&self) -> Option<&str> {
        self.status.as_deref()
    }

    fn refresh_suggestions(
        &mut self,
        item: Option<&ClipboardItem>,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self.plugins.refresh_suggestions(item);
        if let Some(job) = self.plugins.launcher_mut().suggestions.take_qr_job() {
            Self::spawn_suggestion_qr_scan(job, cx);
        }
        changed
    }

    fn spawn_suggestion_qr_scan(job: crate::plugin::launcher::QrScanJob, cx: &mut Context<Self>) {
        let scan = cx
            .background_executor()
            .spawn(async move { crate::qrcode::decode_source(job.source) });
        cx.spawn(async move |this, cx| {
            let decoded = scan.await;
            if decoded.is_empty() {
                return;
            }
            let _ = this.update(cx, |shell, cx| {
                if shell
                    .plugins
                    .launcher_mut()
                    .suggestions
                    .apply_qr_result(job.revision, decoded)
                {
                    if shell.plugins.active() == PluginId::Launcher
                        && shell.plugins.launcher().query().trim().is_empty()
                    {
                        shell.selected = 0;
                        shell.scroll_to_result(0);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn action_key(key: &Keystroke) -> bool {
        key.key.eq_ignore_ascii_case("k")
            && (key.modifiers.platform || key.modifiers.control)
            && !key.modifiers.alt
            && !key.modifiers.shift
    }

    fn clipboard_picker_key(key: &Keystroke) -> bool {
        key.key.eq_ignore_ascii_case("v")
            && (key.modifiers.platform || key.modifiers.control)
            && !key.modifiers.alt
            && !key.modifiers.shift
    }

    fn open_clipboard_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let previous_focus = window.focused(cx);
        self.action_target = Some(MenuTarget::ClipboardPicker(previous_focus));
        self.action_index = 0;
        self.action_scroll.scroll_to_item(0);
        self.action_input.update(cx, |input, cx| {
            input.set_placeholder(
                self.i18n.text(Message::ClipboardPickerPlaceholder),
                window,
                cx,
            );
            input.set_value("", window, cx);
        });
        window.focus(&self.action_input.focus_handle(cx), cx);
        cx.notify();
    }

    fn action_rows(&self, cx: &App) -> Vec<SearchResult> {
        let Some(target) = &self.action_target else {
            return vec![];
        };
        let filter = self.action_input.read(cx).value().trim().to_lowercase();
        if matches!(target, MenuTarget::ClipboardPicker(_)) {
            return self.plugins.clipboard().picker_items(&filter, &self.i18n);
        }
        match target {
            MenuTarget::Launcher(result) => {
                self.plugins.launcher().projects.actions(result, &self.i18n)
            }
            MenuTarget::Clipboard(index) => {
                self.plugins.clipboard().menu_actions(*index, &self.i18n)
            }
            MenuTarget::ClipboardPicker(_) => unreachable!(),
        }
        .into_iter()
        .filter(|row| {
            self.i18n
                .result_title(&row.title)
                .to_lowercase()
                .contains(&filter)
        })
        .collect()
    }

    fn close_actions(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<FocusHandle> {
        let target = self.action_target.take()?;
        let restored = match target {
            MenuTarget::ClipboardPicker(Some(focus)) => {
                window.focus(&focus, cx);
                Some(focus)
            }
            MenuTarget::ClipboardPicker(None) => {
                self.focus_active_plugin(window, cx);
                None
            }
            MenuTarget::Launcher(_) | MenuTarget::Clipboard(_) => {
                let focus = self.input.focus_handle(cx);
                window.focus(&focus, cx);
                Some(focus)
            }
        };
        cx.notify();
        restored
    }

    fn handle_action_key(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_picker = matches!(self.action_target, Some(MenuTarget::ClipboardPicker(_)));
        if key.key == "escape" || (!is_picker && Self::action_key(key)) {
            self.close_actions(window, cx);
            return true;
        }
        if is_picker && Self::clipboard_picker_key(key) {
            if let Some(row) = self.action_rows(cx).into_iter().nth(self.action_index) {
                self.activate_command(row.action, window, cx);
            } else {
                self.close_actions(window, cx);
            }
            return true;
        }
        match key.key.as_str() {
            "up" | "down" => {
                let count = self.action_rows(cx).len();
                if count > 0 {
                    let delta = if key.key == "up" { -1 } else { 1 };
                    self.action_index =
                        (self.action_index as isize + delta).rem_euclid(count as isize) as usize;
                    self.action_scroll.scroll_to_item(self.action_index);
                    cx.notify();
                }
            }
            "enter" => {
                if let Some(row) = self.action_rows(cx).into_iter().nth(self.action_index) {
                    self.activate_command(row.action, window, cx);
                }
            }
            _ => return false,
        }
        true
    }

    fn start_file_search(&mut self, cx: &mut Context<Self>) {
        if self.plugins.active() != PluginId::Launcher {
            return;
        }
        let Some(request) = self.plugins.launcher_mut().begin_search() else {
            return;
        };
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            executor.timer(Duration::from_millis(160)).await;
            if request.cancelled() {
                return;
            }
            let (request, results) = executor
                .spawn(async move {
                    let results = request.run();
                    (request, results)
                })
                .await;
            let Some(results) = results else { return };
            let _ = this.update(cx, |shell, cx| {
                if let Some(search) = &mut shell.plugins.launcher_mut().files {
                    if request.cancelled() {
                        return;
                    }
                    search.finish(&request, results);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn current_count(&self) -> usize {
        self.plugins.current_count()
    }

    fn close_clipboard_preview_and_focus_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.plugins.close_clipboard_preview();
        window.focus(&self.input.focus_handle(cx), cx);
        cx.notify();
    }

    fn update_prompt_is_visible(&self) -> bool {
        matches!(
            &self.update_status,
            UpdateStatus::Downloaded { version, .. }
                if self.dismissed_update_prompt.as_deref() != Some(version.as_str())
        )
    }

    fn launcher_scroll_index(&self, index: usize) -> usize {
        let recent_count = self
            .plugins
            .results()
            .iter()
            .filter(|result| result.kind == crate::plugin::protocol::ResultKind::RecentApplication)
            .count();
        if recent_count == 0 {
            index
        } else if index < recent_count {
            0
        } else {
            index - recent_count + 1
        }
    }

    fn scroll_to_result(&self, index: usize) {
        if self.plugins.active() == PluginId::Clipboard {
            self.clipboard_results_scroll
                .scroll_to_item(index, ScrollStrategy::Nearest);
        } else if self.plugins.active() == PluginId::Launcher {
            let target = self.launcher_scroll_index(index);
            if target == 0 {
                self.results_scroll.set_offset(point(px(0.), px(0.)));
            }
            self.results_scroll.scroll_to_item(target);
        } else {
            self.results_scroll.scroll_to_item(index);
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.current_count();
        if count == 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(count as isize) as usize;
        self.scroll_to_result(self.selected);
        if self.plugins.active() == PluginId::Clipboard {
            self.plugins.update_clipboard_preview(self.selected);
        }
        cx.notify();
    }

    fn activate_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.plugins.activate(self.selected) {
            PluginCommand::Action(action) => {
                self.activate_command(action, window, cx);
            }
            PluginCommand::PasteClipboard(item) => self.paste_clipboard_item(item, window, cx),
            PluginCommand::None => {}
        }
    }

    fn handle_plugin_event(
        &mut self,
        event: PluginEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PluginEvent::Action(action) => {
                self.activate_command(action, window, cx);
            }
            PluginEvent::Back => self.show_launcher(window, cx),
            PluginEvent::PasteClipboard(index) => {
                self.selected = index;
                if let PluginCommand::PasteClipboard(item) = self.plugins.activate(index) {
                    self.paste_clipboard_item(item, window, cx);
                }
            }
            PluginEvent::ClipboardSort(mode) => {
                self.plugins.set_clipboard_sort(mode);
                self.selected = 0;
                self.scroll_to_result(0);
                self.plugins.update_clipboard_preview(0);
                self.status = None;
                cx.notify();
            }
            PluginEvent::ClipboardFilter(mode) => {
                self.plugins.set_clipboard_filter(mode);
                self.selected = 0;
                self.scroll_to_result(0);
                if self.plugins.clipboard().preview_open() {
                    self.plugins.open_clipboard_preview(0);
                }
                self.status = None;
                cx.notify();
            }
            PluginEvent::ToggleClipboardFavorite(index) => {
                if self.plugins.toggle_clipboard_favorite(index) {
                    let preview_open = self.plugins.clipboard().preview_open();
                    self.selected = index.min(self.current_count().saturating_sub(1));
                    self.scroll_to_result(self.selected);
                    if self.current_count() == 0 {
                        self.close_clipboard_preview_and_focus_input(window, cx);
                    } else if preview_open {
                        self.plugins.update_clipboard_preview(self.selected);
                    }
                    self.status = None;
                    cx.notify();
                }
            }
            PluginEvent::ToggleClipboardPreview => {
                if self.plugins.clipboard().preview_open() {
                    self.close_clipboard_preview_and_focus_input(window, cx);
                } else {
                    self.plugins.open_clipboard_preview(self.selected);
                }
                cx.notify();
            }
            PluginEvent::ClearClipboard => {
                self.plugins
                    .clear_clipboard_history(cx.read_from_clipboard());
                self.selected = 0;
                self.status = Some(self.i18n.text(Message::ClipboardCleared).into());
                cx.notify();
            }
            PluginEvent::WriteClipboard(text) => self.copy_clipboard_text(text, cx),
            PluginEvent::ImportClipboard(plugin) => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.plugins.import_clipboard(plugin, text, window, cx);
                }
            }
            PluginEvent::OpenInPlugin { plugin, text } => {
                self.show_plugin(plugin, window, cx);
                self.plugins.import_clipboard(plugin, text, window, cx);
            }
            PluginEvent::Settings(change) => {
                for effect in self.plugins.apply_setting(&change, window, cx) {
                    self.apply_host_effect(effect, window, cx);
                }
                let placeholder = self.plugins.input_placeholder(&self.i18n);
                self.input.update(cx, |input, cx| {
                    input.set_placeholder(placeholder, window, cx);
                });
                let width_placeholder = self.i18n.text(Message::SettingsPanelWidth);
                self.panel_width_input.update(cx, |input, cx| {
                    input.set_placeholder(width_placeholder, window, cx);
                });
                let height_placeholder = self.i18n.text(Message::SettingsPanelHeight);
                self.panel_height_input.update(cx, |input, cx| {
                    input.set_placeholder(height_placeholder, window, cx);
                });
                cx.notify();
            }
            PluginEvent::SettingsSection(section) => {
                self.recording_shortcut = None;
                self.editing_shortcut_query = None;
                self.plugins.select_settings_section(section);
                cx.notify();
            }
            PluginEvent::CheckForUpdates => {
                #[cfg(any(
                    target_os = "macos",
                    all(target_os = "windows", target_arch = "x86_64")
                ))]
                self.check_for_updates(cx);
            }
            PluginEvent::DownloadUpdate { version, url } => {
                #[cfg(any(
                    target_os = "macos",
                    all(target_os = "windows", target_arch = "x86_64")
                ))]
                self.download_update(version, url, cx);
                #[cfg(not(any(
                    target_os = "macos",
                    all(target_os = "windows", target_arch = "x86_64")
                )))]
                let _ = (version, url);
            }
            PluginEvent::InstallUpdate {
                version,
                package_path,
            } => {
                #[cfg(any(
                    target_os = "macos",
                    all(target_os = "windows", target_arch = "x86_64")
                ))]
                self.install_update(version, package_path, cx);
                #[cfg(not(any(
                    target_os = "macos",
                    all(target_os = "windows", target_arch = "x86_64")
                )))]
                let _ = (version, package_path);
            }
            PluginEvent::ShortcutBinding(event) => {
                self.handle_shortcut_binding_event(event, window, cx);
            }
        }
    }

    #[cfg(any(
        target_os = "macos",
        all(target_os = "windows", target_arch = "x86_64")
    ))]
    fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_status.is_busy() {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        cx.notify();

        let request = cx
            .background_executor()
            .spawn(async { crate::update::fetch_latest_release() });
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |shell, cx| match result {
                Ok(releases) => {
                    let update = releases
                        .first()
                        .filter(|release| {
                            is_newer_version(&release.version, env!("CARGO_PKG_VERSION"))
                        })
                        .and_then(|release| {
                            release
                                .download_url
                                .as_ref()
                                .map(|url| (release.version.clone(), url.clone()))
                        });
                    shell.update_status = UpdateStatus::Ready(releases);
                    if let Some((version, url)) = update {
                        shell.download_update(version, url, cx);
                    } else {
                        cx.notify();
                    }
                }
                Err(error) => {
                    shell.update_status = UpdateStatus::Failed(error);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    #[cfg(any(
        target_os = "macos",
        all(target_os = "windows", target_arch = "x86_64")
    ))]
    fn download_update(&mut self, version: String, url: String, cx: &mut Context<Self>) {
        if self.update_status.is_busy() {
            return;
        }
        let releases = self.update_status.releases().unwrap_or_default().to_vec();
        let Some(release) = releases.iter().find(|release| release.version == version) else {
            return;
        };
        if release.download_url.as_deref() != Some(url.as_str()) {
            return;
        }

        self.update_status = UpdateStatus::Downloading {
            releases: releases.clone(),
            version: version.clone(),
        };
        cx.notify();

        let download_version = version.clone();
        let request = cx
            .background_executor()
            .spawn(async move { crate::update::download_update(&download_version, &url) });
        cx.spawn(async move |this, cx| {
            let status = match request.await {
                Ok(package_path) => UpdateStatus::Downloaded {
                    releases,
                    version,
                    package_path,
                },
                Err(error) => UpdateStatus::DownloadFailed { releases, error },
            };
            let _ = this.update(cx, |shell, cx| {
                shell.update_status = status;
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(any(
        target_os = "macos",
        all(target_os = "windows", target_arch = "x86_64")
    ))]
    fn install_update(
        &mut self,
        version: String,
        package_path: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) {
        if self.update_status.is_busy() {
            return;
        }
        let (releases, expected_version, expected_path) = match &self.update_status {
            UpdateStatus::Downloaded {
                releases,
                version,
                package_path,
            }
            | UpdateStatus::InstallFailed {
                releases,
                version,
                package_path,
                ..
            } => (releases.clone(), version.clone(), package_path.clone()),
            _ => return,
        };
        if version != expected_version || package_path != expected_path {
            return;
        }

        match crate::update::install_update_and_restart(&package_path, &version) {
            Ok(()) => {
                self.update_status = UpdateStatus::Installing { releases, version };
                cx.quit();
            }
            Err(error) => {
                self.update_status = UpdateStatus::InstallFailed {
                    releases,
                    version,
                    package_path,
                    error,
                };
                cx.notify();
            }
        }
    }

    fn activate_command(
        &mut self,
        action: crate::plugin::launcher::CommandAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let CommandAction::ClipboardAction(op) = action {
            use crate::plugin::protocol::ClipboardAction::*;
            let Some(MenuTarget::Clipboard(index)) = self.action_target else {
                return false;
            };
            self.close_actions(window, cx);
            match op {
                Paste | Plain => {
                    if let PluginCommand::PasteClipboard(mut item) = self.plugins.activate(index) {
                        if op == Plain {
                            item.native = None;
                        }
                        self.paste_clipboard_item(item, window, cx);
                    }
                }
                Favorite => self.handle_plugin_event(
                    PluginEvent::ToggleClipboardFavorite(index),
                    window,
                    cx,
                ),
                Preview => {
                    self.handle_plugin_event(PluginEvent::ToggleClipboardPreview, window, cx)
                }
                ScanQr => {
                    let Some(source) = self.plugins.clipboard().qr_scan_source(index) else {
                        self.status = Some(self.i18n.text(Message::QrNotFound).into());
                        cx.notify();
                        return true;
                    };
                    let scan = cx
                        .background_executor()
                        .spawn(async move { crate::qrcode::decode_source(source) });
                    cx.spawn(async move |this, cx| {
                        let decoded = scan.await;
                        let _ = this.update(cx, |shell, cx| {
                            if decoded.is_empty() {
                                shell.status = Some(shell.i18n.text(Message::QrNotFound).into());
                            } else {
                                shell.copy_clipboard_text(decoded.join("\n"), cx);
                                shell.status = Some(shell.i18n.text(Message::QrCopied).into());
                            }
                            cx.notify();
                        });
                    })
                    .detach();
                }
                Import(plugin) => {
                    let text = self
                        .plugins
                        .clipboard()
                        .current_entries()
                        .get(index)
                        .map(|entry| entry.content.searchable_text());
                    if let Some(text) = text {
                        self.handle_plugin_event(
                            PluginEvent::OpenInPlugin { plugin, text },
                            window,
                            cx,
                        );
                    }
                }
            }
            return true;
        }
        let restored_focus = self.close_actions(window, cx);
        if let CommandAction::ToggleProject(path) = action {
            let saved = self.plugins.launcher_mut().projects.toggle(path);
            self.status = (!saved).then(|| self.i18n.text(Message::SaveProjectError).into());
            cx.notify();
            return saved;
        }
        if let CommandAction::Project(path) = action {
            let tool = self.plugins.launcher().projects.editor().to_owned();
            return self.activate_command(
                CommandAction::OpenWith {
                    path,
                    tool,
                    project: true,
                },
                window,
                cx,
            );
        }
        if let CommandAction::Suggestion(kind, revision) = action {
            let item = cx.read_from_clipboard();
            self.refresh_suggestions(item.as_ref(), cx);
            let Some(resolved) = self.plugins.launcher().suggestions.resolve(kind, revision) else {
                self.status = Some(self.i18n.text(Message::SuggestionUnavailable).into());
                self.selected = 0;
                cx.notify();
                return false;
            };
            if let CommandAction::OpenPlugin(plugin) = resolved {
                self.plugins.open(plugin, Some(window), cx);
                let text = item.and_then(|item| item.text());
                if plugin == PluginId::Markdown
                    && let Some(text) = text
                {
                    self.plugins.import_clipboard(plugin, text, window, cx);
                } else {
                    self.plugins.prepare_open(plugin, text, window, cx);
                }
                self.reset_input(self.plugins.input_placeholder(&self.i18n), window, cx);
                return true;
            }
            return self.activate_command(resolved, window, cx);
        }
        if let CommandAction::OpenPlugin(plugin) = &action {
            self.plugins.record_launcher_entry_usage(&action);
            self.show_plugin(*plugin, window, cx);
            return true;
        }
        if let CommandAction::CopyText(text) = &action {
            self.copy_clipboard_text(text.clone(), cx);
            self.status = Some(self.i18n.text(Message::ClipboardCopied).into());
            return true;
        }
        if let CommandAction::PasteIntoInput(text) = action {
            let item = ClipboardItem::new_string(text);
            cx.write_to_clipboard(item.clone());
            self.plugins.ignore_clipboard_item(Some(item));
            self.pending_in_app_paste = restored_focus;
            cx.notify();
            return true;
        }
        let result = match &action {
            CommandAction::ClipboardAction(_)
            | CommandAction::Project(_)
            | CommandAction::ToggleProject(_) => unreachable!(),
            CommandAction::OpenWith { path, tool, .. } if tool == "system" => {
                platform::open_path(path)
            }
            CommandAction::OpenWith { path, tool, .. } => platform::open_project_tool(path, tool)
                .map_err(|error| {
                    if error.kind() == std::io::ErrorKind::NotFound {
                        self.i18n.text(Message::EditorMissing).into()
                    } else {
                        error.to_string()
                    }
                }),
            CommandAction::Application(app) => platform::launch_app(app),
            CommandAction::Path(path) => platform::open_path(path),
            CommandAction::RevealPath(path) => platform::reveal_in_file_manager(path),
            CommandAction::Url(url) => platform::open_url(url),
            CommandAction::Suggestion(..)
            | CommandAction::OpenPlugin(_)
            | CommandAction::CopyText(_)
            | CommandAction::PasteIntoInput(_) => unreachable!(),
        };
        let succeeded = result.is_ok();
        if succeeded {
            match &action {
                CommandAction::Application(app) => self.plugins.record_application_usage(app),
                CommandAction::Path(_) => self.plugins.record_launcher_entry_usage(&action),
                CommandAction::OpenWith {
                    path,
                    project: true,
                    ..
                } => self.plugins.launcher_mut().projects.record(path),
                _ => {}
            }
        }
        self.status = Some(match result {
            Ok(()) => self.i18n.text(Message::OpenSuccess).into(),
            Err(error) => self.i18n.open_error(&error),
        });
        cx.notify();
        succeeded
    }

    fn show_launcher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_plugin(PluginId::Launcher, window, cx);
    }

    fn toggle_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if platform::is_panel_visible(window) && window.is_window_active() {
            self.hide_panel(window, cx);
            return;
        }
        if let Some(target) = platform::frontmost_application() {
            self.previous_application = Some(target);
        }
        self.recording_shortcut = None;
        self.editing_shortcut_query = None;
        self.activate_panel_window(window, cx);
        self.focus_active_plugin(window, cx);
    }

    fn activate_panel_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !platform::is_panel_visible(window) {
            platform::center_window_on_pointer(window);
        }
        self.panel_activated_at = Some(Instant::now());
        if !platform::secure_input_enabled() {
            cx.activate(true);
        }
        platform::show_panel_window(window);
        window.activate_window();
        #[cfg(target_os = "macos")]
        {
            let window_handle = window.window_handle();
            let shell = cx.entity().downgrade();
            let timer = cx.background_executor().clone();
            cx.spawn(async move |_, cx| {
                timer.timer(Duration::from_millis(30)).await;
                let _ = window_handle.update(cx, |_, window, cx| {
                    if !platform::is_panel_visible(window) {
                        return;
                    }
                    if !window.is_window_active() {
                        if !platform::secure_input_enabled() {
                            cx.activate(true);
                        }
                        platform::show_panel_window(window);
                        window.activate_window();
                    }
                    let _ = shell.update(cx, |shell, cx| {
                        if !shell.update_prompt_is_visible() {
                            if shell.action_target.is_some() {
                                window.focus(&shell.action_input.focus_handle(cx), cx);
                            } else {
                                shell.focus_active_plugin(window, cx);
                            }
                            cx.notify();
                        }
                    });
                });
            })
            .detach();
        }
    }

    fn run_shortcut_binding(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(target) = platform::frontmost_application() {
            self.previous_application = Some(target);
        }
        let Some((query, auto_copy)) = self
            .plugins
            .shortcuts()
            .binding(id)
            .map(|binding| (binding.query.trim().to_owned(), binding.auto_copy))
            .filter(|(query, _)| !query.is_empty())
        else {
            return;
        };
        if auto_copy && platform::trigger_copy().is_ok() {
            let timer = cx.background_executor().clone();
            let window_handle = window.window_handle();
            let shell = cx.entity().downgrade();
            cx.spawn(async move |_, cx| {
                timer.timer(Duration::from_millis(180)).await;
                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = shell.update(cx, |shell, cx| {
                        shell.execute_shortcut_query(query, window, cx);
                    });
                });
            })
            .detach();
            return;
        }
        self.execute_shortcut_query(query, window, cx);
    }

    fn execute_shortcut_query(
        &mut self,
        query: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_actions(window, cx);
        self.plugins.open(PluginId::Launcher, Some(window), cx);
        self.plugins.clear_queries();
        self.plugins.set_query(query.clone());
        self.start_file_search(cx);
        self.selected = 0;
        self.status = None;
        self.input.update(cx, |input, cx| {
            input.set_value(query, window, cx);
            input.set_placeholder(self.plugins.input_placeholder(&self.i18n), window, cx);
        });

        match self.plugins.activate(0) {
            PluginCommand::Action(action @ CommandAction::OpenPlugin(_)) => {
                self.activate_panel_window(window, cx);
                self.activate_command(action, window, cx);
            }
            PluginCommand::Action(action) => {
                if self.activate_command(action, window, cx) {
                    self.reset_input(self.plugins.input_placeholder(&self.i18n), window, cx);
                } else {
                    self.activate_panel_window(window, cx);
                    window.focus(&self.input.focus_handle(cx), cx);
                    cx.notify();
                }
            }
            PluginCommand::PasteClipboard(_) | PluginCommand::None => {
                self.activate_panel_window(window, cx);
                window.focus(&self.input.focus_handle(cx), cx);
                cx.notify();
            }
        }
    }

    fn handle_shortcut_binding_event(
        &mut self,
        event: ShortcutBindingEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ShortcutBindingEvent::Add => {
                let id = self.plugins.shortcuts_mut().add_binding();
                self.recording_shortcut = Some(id);
                self.editing_shortcut_query = None;
            }
            ShortcutBindingEvent::Record(id) => {
                self.recording_shortcut = Some(id);
                self.editing_shortcut_query = None;
            }
            ShortcutBindingEvent::EditQuery(id) => {
                let Some(query) = self
                    .plugins
                    .shortcuts()
                    .binding(id)
                    .map(|binding| binding.query.clone())
                else {
                    return;
                };
                self.recording_shortcut = None;
                self.editing_shortcut_query = Some(id);
                self.input.update(cx, |input, cx| {
                    input.set_value(query, window, cx);
                    input.set_placeholder(
                        self.i18n.text(Message::ShortcutTargetPlaceholder),
                        window,
                        cx,
                    );
                });
                window.focus(&self.input.focus_handle(cx), cx);
            }
            ShortcutBindingEvent::SetAutoCopy(id, auto_copy) => {
                self.plugins.shortcuts_mut().set_auto_copy(id, auto_copy);
            }
            ShortcutBindingEvent::Remove(id) => {
                self.plugins.shortcuts_mut().remove_binding(id);
                if self.recording_shortcut == Some(id) {
                    self.recording_shortcut = None;
                }
                if self.editing_shortcut_query == Some(id) {
                    self.editing_shortcut_query = None;
                }
                self.reload_shortcut_bindings();
            }
        }
        cx.notify();
    }

    fn reload_shortcut_bindings(&mut self) {
        let bindings = self.plugins.shortcuts().bindings().to_vec();
        if let Some(shortcuts) = self.global_shortcuts.as_mut() {
            shortcuts.set_bindings(&bindings);
            self.shortcut_conflicts = shortcuts.conflicts().to_vec();
        }
    }

    fn show_plugin(&mut self, plugin: PluginId, window: &mut Window, cx: &mut Context<Self>) {
        self.recording_shortcut = None;
        self.editing_shortcut_query = None;
        self.plugins.open(plugin, Some(window), cx);
        // Isolated (test) shells never read the real clipboard.
        let item = if self.isolated {
            None
        } else {
            cx.read_from_clipboard()
        };
        if plugin == PluginId::Launcher {
            self.refresh_suggestions(item.as_ref(), cx);
        }
        let clipboard_text = item.and_then(|item| item.text());
        self.plugins
            .prepare_open(plugin, clipboard_text, window, cx);
        self.reset_input(self.plugins.input_placeholder(&self.i18n), window, cx);
    }

    fn apply_host_effect(
        &mut self,
        effect: HostEffect,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match effect {
            HostEffect::ApplyTheme(theme) => {
                match theme {
                    ThemeChoice::System => Theme::sync_system_appearance(Some(window), cx),
                    ThemeChoice::Light => Theme::change(ThemeMode::Light, None, cx),
                    ThemeChoice::Dark => Theme::change(ThemeMode::Dark, None, cx),
                }
                apply_scrollbar_colors(cx);
                let accent = self.plugins.system().accent_color();
                apply_accent_color(accent, cx);
            }
            HostEffect::ApplyAccentColor(accent) => apply_accent_color(accent, cx),
            HostEffect::ApplyLocale(locale) => self.i18n.set_locale(locale),
            HostEffect::ResizePanel(panel_size) => {
                window.resize(crate::theme::window_size(panel_size));
            }
            HostEffect::LaunchAtLogin(result) => {
                self.status = Some(match result {
                    Ok(true) => self.i18n.text(Message::LaunchAtLoginEnabled).into(),
                    Ok(false) => self.i18n.text(Message::LaunchAtLoginDisabled).into(),
                    Err(error) => self.i18n.launch_at_login_error(&error),
                });
            }
        }
    }

    fn reset_input(
        &mut self,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.plugins.clear_queries();
        self.selected = 0;
        self.status = None;
        self.scroll_to_result(0);
        self.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.set_placeholder(placeholder, window, cx);
        });
        self.focus_active_plugin(window, cx);
        cx.notify();
    }

    fn focus_active_plugin(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = self.plugins.active_focus_handle(cx) {
            window.focus(&focus, cx);
        } else {
            window.focus(&self.input.focus_handle(cx), cx);
        }
    }

    fn copy_clipboard_text(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.status = Some(self.i18n.text(Message::ClipboardCopied).into());
        cx.notify();
    }

    fn write_clipboard_selection(
        &mut self,
        selection: &crate::plugin::clipboard::ClipboardSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut clipboard_written = false;
        if let Some(native) = &selection.native {
            match platform::write_native_clipboard(native) {
                Ok(()) => clipboard_written = true,
                Err(error) => eprintln!("failed to write native clipboard: {error}"),
            }
        }
        if !clipboard_written {
            #[cfg(target_os = "windows")]
            {
                let file_paths = selection
                    .item
                    .entries()
                    .iter()
                    .find_map(|entry| match entry {
                        ClipboardEntry::ExternalPaths(paths) if !paths.paths().is_empty() => {
                            Some(paths.paths().to_vec())
                        }
                        _ => None,
                    });
                if let Some(paths) = file_paths {
                    if let Err(error) = platform::write_file_paths_to_clipboard(window, &paths) {
                        eprintln!("failed to write file paths to clipboard: {error}");
                        return false;
                    }
                } else {
                    cx.write_to_clipboard(selection.item.clone());
                    if let Some(image) =
                        selection
                            .item
                            .entries()
                            .iter()
                            .find_map(|entry| match entry {
                                ClipboardEntry::Image(image) => Some(image),
                                _ => None,
                            })
                    {
                        if let Err(error) = platform::write_image_to_clipboard(window, image) {
                            eprintln!("failed to add a Windows bitmap clipboard format: {error}");
                        }
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = window;
                cx.write_to_clipboard(selection.item.clone());
            }
        }
        true
    }

    fn paste_clipboard_item(
        &mut self,
        selection: crate::plugin::clipboard::ClipboardSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.write_clipboard_selection(&selection, window, cx) {
            return;
        }
        self.plugins.ignore_clipboard_item(Some(selection.item));
        let target_application = self.previous_application;
        #[cfg(target_os = "windows")]
        if let Some(target) = target_application {
            if let Err(error) = platform::activate_application(target) {
                eprintln!("failed to restore previous application: {error}");
            }
        }
        self.hide_panel(window, cx);
        #[cfg(not(target_os = "windows"))]
        if let Some(target) = target_application {
            if let Err(error) = platform::activate_application(target) {
                eprintln!("failed to restore previous application: {error}");
            }
        }
        let timer = cx.background_executor().clone();
        cx.spawn(async move |_, _| {
            if let Some(target) = target_application {
                // Restore the exact window that owned focus before the panel opened.
                let mut restored = false;
                for _ in 0..50 {
                    if platform::is_frontmost_application(target) {
                        restored = true;
                        break;
                    }
                    timer.timer(Duration::from_millis(10)).await;
                }
                if !restored {
                    eprintln!("paste target did not become the frontmost application");
                    return;
                }
            } else {
                timer.timer(Duration::from_millis(80)).await;
            }
            if let Err(error) = platform::trigger_paste() {
                eprintln!("failed to trigger paste: {error}");
            }
        })
        .detach();
    }

    fn hide_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel_activated_at = None;
        self.close_actions(window, cx);
        if self.plugins.active() == PluginId::Clipboard {
            self.plugins.leave_clipboard_page(Some(window), cx);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        cx.hide();
        platform::hide_panel_window(window);
    }
}

impl Render for Jump1Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let drag_state = window.use_state(cx, |_, _| MainWindowDragState { should_move: false });
        let active_preview_source = if self.plugins.active() == PluginId::Clipboard
            && self.plugins.clipboard().preview_open()
        {
            self.plugins.clipboard().preview_source()
        } else {
            None
        };
        self.plugins.sync_clipboard_preview_assets(
            active_preview_source.as_ref(),
            Some(window),
            cx,
        );
        let clipboard_preview_image = active_preview_source.and_then(|source| {
            window
                .use_asset::<AssetLogger<ClipboardPreviewImageAsset>>(&source, cx)
                .and_then(Result::ok)
        });

        let theme = AppTheme::resolve(cx);
        let shell = cx.entity();
        let event_shell = shell.clone();
        let on_event: host_view::EventHandler = Rc::new(move |event, window, cx| {
            let _ = event_shell.update(cx, |shell, cx| {
                shell.handle_plugin_event(event, window, cx);
            });
        });
        let is_clipboard_picker =
            matches!(self.action_target, Some(MenuTarget::ClipboardPicker(_)));
        let content = if self.action_target.is_some() && !is_clipboard_picker {
            let handler = on_event.clone();
            crate::plugin::launcher::view::action_menu(
                &self.action_input,
                &self.action_scroll,
                self.action_rows(cx),
                self.action_index,
                &self.i18n,
                &theme,
                Rc::new(move |action, window, cx| handler(PluginEvent::Action(action), window, cx)),
            )
        } else {
            if !is_clipboard_picker && let Some(focus) = self.pending_in_app_paste.take() {
                cx.defer_in(window, move |_, window, cx| {
                    focus.dispatch_action(&gpui_kit::component::input::Paste, window, cx);
                });
            }
            let base = host_view::render(
                window,
                cx,
                host_view::HostRenderContext {
                    plugins: &self.plugins,
                    input: &self.input,
                    panel_width_input: &self.panel_width_input,
                    panel_height_input: &self.panel_height_input,
                    scroll: &self.results_scroll,
                    clipboard_scroll: &self.clipboard_results_scroll,
                    clipboard_preview_image,
                    selected: self.selected,
                    status: self.status.clone(),
                    i18n: &self.i18n,
                    theme: &theme,
                    on_event: on_event.clone(),
                    recording_shortcut: self.recording_shortcut,
                    editing_shortcut_query: self.editing_shortcut_query,
                    shortcut_conflicts: self.shortcut_conflicts.clone(),
                    update_status: &self.update_status,
                },
            );
            if is_clipboard_picker {
                let handler = on_event.clone();
                let dismiss_shell = shell.downgrade();
                let popover = crate::plugin::launcher::view::clipboard_picker_popover(
                    &self.action_input,
                    &self.action_scroll,
                    self.action_rows(cx),
                    self.action_index,
                    &self.i18n,
                    &theme,
                    Rc::new(move |action, window, cx| {
                        handler(PluginEvent::Action(action), window, cx)
                    }),
                    Rc::new(move |window, cx| {
                        let _ = dismiss_shell.update(cx, |shell, cx| {
                            shell.close_actions(window, cx);
                        });
                    }),
                );
                div()
                    .relative()
                    .size_full()
                    .child(base)
                    .child(popover)
                    .into_any_element()
            } else {
                base
            }
        };
        let update_prompt = match &self.update_status {
            UpdateStatus::Downloaded {
                releases,
                version,
                package_path,
            } if self.dismissed_update_prompt.as_deref() != Some(version.as_str()) => {
                let notes = releases
                    .iter()
                    .find(|release| release.version == *version)
                    .map(|release| release.notes.for_locale(self.i18n.locale()).to_owned())
                    .unwrap_or_default();
                Some((version.clone(), package_path.clone(), notes))
            }
            _ => None,
        };
        if update_prompt.is_some() {
            if !self.update_prompt_focus.contains_focused(window, cx) {
                self.previous_update_focus = window.focused(cx);
                window.focus(&self.update_prompt_focus, cx);
            }
        } else if self.update_prompt_focus.is_focused(window) {
            if let Some(previous_focus) = self.previous_update_focus.take() {
                window.focus(&previous_focus, cx);
            } else {
                window.focus(&self.input.focus_handle(cx), cx);
            }
        }
        let content = if let Some((version, package_path, release_notes)) = update_prompt {
            let dismiss_shell = shell.downgrade();
            let dismiss_version = version.clone();
            let on_install = on_event.clone();
            let version_label =
                format!("v{}", version.strip_prefix('v').unwrap_or(version.as_str()));
            let colors = theme.semantic.colors;
            let spacing = theme.semantic.spacing;
            let typography = &theme.semantic.typography;
            let release_note_items = release_notes
                .lines()
                .filter_map(|line| {
                    let line = line.trim();
                    if line.is_empty() {
                        return None;
                    }
                    let line = line
                        .strip_prefix("- ")
                        .or_else(|| line.strip_prefix("* "))
                        .unwrap_or(line)
                        .to_owned();
                    Some(
                        div()
                            .flex()
                            .items_start()
                            .gap(spacing.sm)
                            .child(div().text_color(colors.accent).child("•"))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .text_size(typography.sm.size)
                                    .text_color(colors.foreground)
                                    .child(line),
                            ),
                    )
                })
                .collect::<Vec<_>>();
            let modal_body = div()
                .flex()
                .flex_col()
                .gap(spacing.md)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(spacing.sm)
                        .child(
                            div()
                                .flex_1()
                                .text_size(typography.md.size)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(
                                    self.i18n
                                        .text(Message::UpdateReadyTitle)
                                        .replace("{version}", &version_label),
                                ),
                        )
                        .child(crate::ui::list::badge(version_label, false, &theme)),
                )
                .child(
                    crate::ui::surface::card(&theme)
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(crate::ui::surface::card_header(
                            self.i18n.text(Message::SettingsReleaseNotes),
                            &theme,
                        ))
                        .child(
                            div()
                                .id("update-ready-notes")
                                .w_full()
                                .max_h(px(220.))
                                .overflow_y_scroll()
                                .p(spacing.md)
                                .flex()
                                .flex_col()
                                .gap(spacing.xs)
                                .children(release_note_items),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .items_center()
                        .gap(spacing.sm)
                        .child(crate::ui::button::button(
                            "update-ready-later",
                            self.i18n.text(Message::UpdateLater),
                            None,
                            crate::ui::button::ButtonVariant::Secondary,
                            false,
                            &theme,
                            move |_, cx| {
                                let version = dismiss_version.clone();
                                let _ = dismiss_shell.update(cx, |shell, cx| {
                                    shell.dismissed_update_prompt = Some(version);
                                    cx.notify();
                                });
                            },
                        ))
                        .child(crate::ui::button::button(
                            "update-ready-install",
                            self.i18n.text(Message::SettingsInstallUpdate),
                            None,
                            crate::ui::button::ButtonVariant::Primary,
                            false,
                            &theme,
                            move |window, cx| {
                                on_install(
                                    PluginEvent::InstallUpdate {
                                        version: version.clone(),
                                        package_path: package_path.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            },
                        )),
                );
            div()
                .relative()
                .size_full()
                .child(content)
                .child(crate::ui::surface::modal(
                    "update-ready-backdrop",
                    "update-ready-dialog",
                    &self.update_prompt_focus,
                    &theme,
                    modal_body,
                ))
                .into_any_element()
        } else {
            content
        };
        let content = div().relative().size_full().child(content).child(
            div()
                .id("main-window-drag-region")
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(theme.metrics.header_top)
                .window_control_area(WindowControlArea::Drag)
                .on_mouse_down_out(window.listener_for(&drag_state, |state, _, _, _| {
                    state.should_move = false;
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    window.listener_for(&drag_state, |state, _, _, _| {
                        state.should_move = true;
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    window.listener_for(&drag_state, |state, _, _, _| {
                        state.should_move = false;
                    }),
                )
                .on_mouse_move(window.listener_for(&drag_state, |state, _, window, _| {
                    if state.should_move {
                        state.should_move = false;
                        window.start_window_move();
                    }
                }))
                .on_double_click(|_, window, _| window.zoom_window()),
        );
        #[cfg(all(feature = "dev-profiler", debug_assertions))]
        let content = content.capture_key_down(|event, window, _| {
            let modifiers = event.keystroke.modifiers;
            if !event.is_held
                && event.keystroke.key.eq_ignore_ascii_case("p")
                && modifiers.control
                && modifiers.shift
                && !modifiers.alt
                && !modifiers.platform
                && !modifiers.function
            {
                window.cycle_debug_frame_overlay_mode();
            }
        });
        #[cfg(target_os = "macos")]
        {
            content
        }
        #[cfg(not(target_os = "macos"))]
        {
            gpui_kit::component::window_border()
                .child(content)
                .into_any_element()
        }
    }
}
