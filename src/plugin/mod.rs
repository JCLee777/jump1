//! Built-in plugin identities and implementations.

pub mod api;
pub mod clipboard;
pub mod codec;
pub mod compare;
pub mod host_view;
pub mod json;
pub mod launcher;
pub mod markdown;
pub mod protocol;
pub mod settings;
pub mod shortcuts;
pub mod storage;
pub mod system;
pub mod translate;
pub mod yaml;

use std::{
    rc::Rc,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use gpui_kit::{App, AppContext as _, ClipboardItem, Entity, FocusHandle, Window};

use self::{
    api::{Plugin, PluginKind, PluginLifecycle, PluginManifest},
    clipboard::{ClipboardPlugin, ClipboardPreviewImageSource},
    codec::CodecPlugin,
    json::JsonPlugin,
    launcher::LauncherPlugin,
    markdown::MarkdownPlugin,
    protocol::{CommandAction, HostEffect, ResultDetail, ResultKind, ResultTitle, SearchResult},
    settings::{SettingDefinition, SettingsChange, SettingsPlugin, SettingsSection},
    shortcuts::{ShortcutBindingEvent, ShortcutPlugin},
    storage::PluginStorage,
    system::SystemPlugin,
    translate::TranslatePlugin,
    yaml::YamlPlugin,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PluginId {
    Launcher,
    Clipboard,
    Json,
    Yaml,
    Markdown,
    Translate,
    Codec,
    Settings,
    System,
    Shortcuts,
}

impl PluginId {
    pub fn slug(self) -> &'static str {
        match self {
            Self::Launcher => "launcher",
            Self::Clipboard => "clipboard",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Markdown => "markdown",
            Self::Translate => "translate",
            Self::Codec => "codec",
            Self::Settings => "settings",
            Self::System => "system",
            Self::Shortcuts => "shortcuts",
        }
    }
}

#[derive(Default)]
pub struct PluginRegistry {
    manifests: Vec<PluginManifest>,
    lifecycles: Vec<(PluginId, PluginLifecycle)>,
}

impl PluginRegistry {
    pub fn register(&mut self, manifest: PluginManifest) {
        if !self.contains(manifest.id) {
            self.lifecycles
                .push((manifest.id, PluginLifecycle::Registered));
            self.manifests.push(manifest);
        }
    }

    pub fn set_lifecycle(&mut self, id: PluginId, lifecycle: PluginLifecycle) {
        if let Some((_, state)) = self.lifecycles.iter_mut().find(|(plugin, _)| *plugin == id) {
            *state = lifecycle;
        }
    }

    pub fn lifecycle(&self, id: PluginId) -> Option<&PluginLifecycle> {
        self.lifecycles
            .iter()
            .find(|(plugin, _)| *plugin == id)
            .map(|(_, state)| state)
    }

    pub fn contains(&self, id: PluginId) -> bool {
        self.manifests.iter().any(|manifest| manifest.id == id)
    }

    pub fn manifest(&self, id: PluginId) -> Option<&PluginManifest> {
        self.manifests.iter().find(|manifest| manifest.id == id)
    }
}

pub enum PluginCommand {
    None,
    Action(CommandAction),
    PasteClipboard(clipboard::ClipboardSelection),
}

pub enum PluginEvent {
    Action(CommandAction),
    Back,
    PasteClipboard(usize),
    ClipboardSort(clipboard::ClipboardSortMode),
    ClipboardFilter(clipboard::ClipboardFilterMode),
    ToggleClipboardFavorite(usize),
    ToggleClipboardPreview,
    ClearClipboard,
    WriteClipboard(String),
    ImportClipboard(PluginId),
    OpenInPlugin {
        plugin: PluginId,
        text: String,
    },
    Settings(SettingsChange),
    SettingsSection(SettingsSection),
    CheckForUpdates,
    DownloadUpdate {
        version: String,
        url: String,
    },
    InstallUpdate {
        version: String,
        package_path: std::path::PathBuf,
    },
    ShortcutBinding(ShortcutBindingEvent),
}

#[derive(Clone, Default)]
pub(crate) struct ExternalOpenGuard(Arc<Mutex<Option<Instant>>>);

impl ExternalOpenGuard {
    pub(crate) fn mark_opening(&self) {
        if let Ok(mut deadline) = self.0.lock() {
            *deadline = Some(Instant::now() + Duration::from_secs(5));
        }
    }

    pub(crate) fn should_preserve_panel(&self) -> bool {
        let Ok(mut deadline) = self.0.lock() else {
            return false;
        };
        if deadline.is_some_and(|deadline| Instant::now() < deadline) {
            true
        } else {
            *deadline = None;
            false
        }
    }

    pub(crate) fn clear(&self) {
        if let Ok(mut deadline) = self.0.lock() {
            *deadline = None;
        }
    }
}

pub type PluginEventHandler = Rc<dyn for<'a, 'b> Fn(PluginEvent, &'a mut Window, &'b mut App)>;

pub struct PluginManager {
    registry: PluginRegistry,
    active: PluginId,
    on_event: PluginEventHandler,
    external_open_guard: ExternalOpenGuard,
    launcher: LauncherPlugin,
    launcher_storage: Option<PluginStorage>,
    web_search_settings: Option<Entity<launcher::web_search::WebSearchSettingsPanel>>,
    clipboard: ClipboardPlugin,
    json: Option<JsonPlugin>,
    yaml: Option<YamlPlugin>,
    markdown: Option<MarkdownPlugin>,
    translate: Option<TranslatePlugin>,
    codec: Option<CodecPlugin>,
    settings: SettingsPlugin,
    system: SystemPlugin,
    shortcuts: ShortcutPlugin,
    /// Isolated data root for tests; `None` uses the platform data directory.
    storage_root: Option<std::path::PathBuf>,
}

impl PluginManager {
    pub fn load(
        preferences: crate::state::Preferences,
        on_event: PluginEventHandler,
        external_open_guard: ExternalOpenGuard,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self::load_with_storage_root(preferences, on_event, external_open_guard, None, window, cx)
    }

    /// Load with every plugin's storage rooted under `storage_root` instead of
    /// the platform data directory. Used by tests to stay off real user data.
    pub(crate) fn load_isolated(
        preferences: crate::state::Preferences,
        on_event: PluginEventHandler,
        external_open_guard: ExternalOpenGuard,
        storage_root: std::path::PathBuf,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self::load_with_storage_root(
            preferences,
            on_event,
            external_open_guard,
            Some(storage_root),
            window,
            cx,
        )
    }

    fn storage_for(root: &Option<std::path::PathBuf>, plugin: PluginId) -> Option<PluginStorage> {
        match root {
            Some(root) => Some(PluginStorage::for_plugin_in(root, plugin)),
            None => PluginStorage::for_plugin(plugin),
        }
    }

    fn load_with_storage_root(
        preferences: crate::state::Preferences,
        on_event: PluginEventHandler,
        external_open_guard: ExternalOpenGuard,
        storage_root: Option<std::path::PathBuf>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self {
        let launcher_storage = Self::storage_for(&storage_root, PluginId::Launcher);
        let launcher = LauncherPlugin::load(launcher_storage.clone());
        let clipboard =
            ClipboardPlugin::load(Self::storage_for(&storage_root, PluginId::Clipboard));
        let settings = SettingsPlugin::new();
        let system = SystemPlugin::new(
            preferences.theme,
            preferences.accent_color,
            preferences.locale,
            storage_root.is_none() && crate::platform::launch_at_login_enabled(),
            preferences.panel_size,
        );
        let shortcuts = ShortcutPlugin::load(Self::storage_for(&storage_root, PluginId::Shortcuts));
        let mut registry = PluginRegistry::default();
        registry.register(launcher.manifest());
        registry.register(clipboard.manifest());
        registry.register(PluginManifest {
            id: PluginId::Json,
            name: "JSON",
            version: "0.1.0",
            kind: PluginKind::Page,
            permissions: &[],
        });
        registry.register(PluginManifest {
            id: PluginId::Yaml,
            name: "YAML",
            version: "0.1.0",
            kind: PluginKind::Page,
            permissions: &[],
        });
        registry.register(PluginManifest {
            id: PluginId::Markdown,
            name: "Markdown",
            version: "0.1.0",
            kind: PluginKind::Page,
            permissions: &[],
        });
        registry.register(PluginManifest {
            id: PluginId::Translate,
            name: "Translate",
            version: "0.1.0",
            kind: PluginKind::Page,
            permissions: &[api::PluginPermission::Network],
        });
        registry.register(PluginManifest {
            id: PluginId::Codec,
            name: "Codec",
            version: "0.1.0",
            kind: PluginKind::Page,
            permissions: &[],
        });
        registry.register(settings.manifest());
        registry.register(system.manifest());
        registry.register(shortcuts.manifest());
        let mut manager = Self {
            registry,
            active: PluginId::Launcher,
            on_event,
            external_open_guard,
            launcher,
            launcher_storage,
            web_search_settings: None,
            clipboard,
            json: None,
            yaml: None,
            markdown: None,
            translate: None,
            codec: None,
            settings,
            system,
            shortcuts,
            storage_root,
        };
        manager.load_plugins();
        let _ = manager.activate_plugin(PluginId::System);
        let _ = manager.activate_plugin(PluginId::Clipboard);
        let _ = manager.activate_plugin(PluginId::Shortcuts);
        let _ = manager.activate_plugin(PluginId::Launcher);
        manager
    }

    fn ensure_plugin(&mut self, plugin: PluginId, window: &mut Window, cx: &mut App) {
        let locale = self.system.locale();
        match plugin {
            PluginId::Json if self.json.is_none() => {
                let mut instance = JsonPlugin::load(
                    Self::storage_for(&self.storage_root, PluginId::Json),
                    locale,
                    self.on_event.clone(),
                    window,
                    cx,
                );
                let result = instance.on_load();
                self.json = Some(instance);
                self.record_lifecycle_result(PluginId::Json, result, PluginLifecycle::Loaded);
            }
            PluginId::Yaml if self.yaml.is_none() => {
                let mut instance = YamlPlugin::load(
                    Self::storage_for(&self.storage_root, PluginId::Yaml),
                    locale,
                    self.on_event.clone(),
                    window,
                    cx,
                );
                let result = instance.on_load();
                self.yaml = Some(instance);
                self.record_lifecycle_result(PluginId::Yaml, result, PluginLifecycle::Loaded);
            }
            PluginId::Markdown if self.markdown.is_none() => {
                let mut instance = MarkdownPlugin::load(
                    Self::storage_for(&self.storage_root, PluginId::Markdown),
                    locale,
                    self.on_event.clone(),
                    self.external_open_guard.clone(),
                    window,
                    cx,
                );
                let result = instance.on_load();
                self.markdown = Some(instance);
                self.record_lifecycle_result(PluginId::Markdown, result, PluginLifecycle::Loaded);
            }
            PluginId::Translate if self.translate.is_none() => {
                let mut instance = TranslatePlugin::load(
                    Self::storage_for(&self.storage_root, PluginId::Translate),
                    locale,
                    self.on_event.clone(),
                    window,
                    cx,
                );
                let result = instance.on_load();
                self.translate = Some(instance);
                self.record_lifecycle_result(PluginId::Translate, result, PluginLifecycle::Loaded);
            }
            PluginId::Codec if self.codec.is_none() => {
                let mut instance = CodecPlugin::new(locale, self.on_event.clone(), window, cx);
                let result = instance.on_load();
                self.codec = Some(instance);
                self.record_lifecycle_result(PluginId::Codec, result, PluginLifecycle::Loaded);
            }
            PluginId::Settings => {
                if self.web_search_settings.is_none() {
                    let web_searches = self.launcher.web_searches();
                    let storage = self.launcher_storage.clone();
                    self.web_search_settings = Some(cx.new(|cx| {
                        launcher::web_search::WebSearchSettingsPanel::new(
                            web_searches,
                            storage,
                            locale,
                            window,
                            cx,
                        )
                    }));
                }
                self.ensure_plugin(PluginId::Json, window, cx);
                self.ensure_plugin(PluginId::Yaml, window, cx);
                self.ensure_plugin(PluginId::Translate, window, cx);
            }
            _ => {}
        }
    }

    pub fn active(&self) -> PluginId {
        self.active
    }

    pub fn input_placeholder(&self, i18n: &crate::i18n::I18n) -> &'static str {
        match self.active {
            PluginId::Launcher => i18n.text(crate::i18n::Message::SearchPlaceholder),
            PluginId::Clipboard => i18n.text(crate::i18n::Message::ClipboardSearchPlaceholder),
            PluginId::Json => i18n.text(crate::i18n::Message::JsonName),
            PluginId::Yaml => i18n.text(crate::i18n::Message::YamlName),
            PluginId::Markdown => i18n.text(crate::i18n::Message::MarkdownName),
            PluginId::Translate => i18n.text(crate::i18n::Message::TranslateName),
            PluginId::Codec => i18n.text(crate::i18n::Message::CodecName),
            PluginId::Settings | PluginId::System | PluginId::Shortcuts => {
                i18n.text(crate::i18n::Message::SettingsName)
            }
        }
    }

    pub fn launcher(&self) -> &LauncherPlugin {
        &self.launcher
    }

    pub fn launcher_mut(&mut self) -> &mut LauncherPlugin {
        &mut self.launcher
    }

    pub fn refresh_suggestions(&mut self, item: Option<&ClipboardItem>) -> bool {
        self.launcher.suggest
            && self
                .launcher
                .suggestions
                .update(item.filter(|_| !crate::platform::native_clipboard_is_concealed()))
    }

    pub fn web_search_settings(
        &self,
    ) -> Option<&Entity<launcher::web_search::WebSearchSettingsPanel>> {
        self.web_search_settings.as_ref()
    }

    pub fn clipboard(&self) -> &ClipboardPlugin {
        &self.clipboard
    }

    pub fn open_clipboard_preview(&mut self, index: usize) {
        self.clipboard.open_preview(index);
    }

    pub fn close_clipboard_preview(&mut self) {
        self.clipboard.close_preview();
    }

    pub fn update_clipboard_preview(&mut self, index: usize) {
        self.clipboard.update_preview_image(index);
    }

    pub(crate) fn sync_clipboard_preview_assets(
        &mut self,
        active: Option<&ClipboardPreviewImageSource>,
        current_window: Option<&mut Window>,
        cx: &mut App,
    ) {
        self.clipboard
            .sync_preview_assets(active, current_window, cx);
    }

    pub fn leave_clipboard_page(&mut self, current_window: Option<&mut Window>, cx: &mut App) {
        self.clipboard.leave_page(current_window, cx);
    }

    pub fn json(&self) -> Option<&JsonPlugin> {
        self.json.as_ref()
    }

    pub fn yaml(&self) -> Option<&YamlPlugin> {
        self.yaml.as_ref()
    }

    pub fn markdown(&self) -> Option<&MarkdownPlugin> {
        self.markdown.as_ref()
    }

    pub fn translate(&self) -> Option<&TranslatePlugin> {
        self.translate.as_ref()
    }

    pub fn codec(&self) -> Option<&CodecPlugin> {
        self.codec.as_ref()
    }

    pub fn system(&self) -> &SystemPlugin {
        &self.system
    }

    pub fn settings(&self) -> &SettingsPlugin {
        &self.settings
    }

    pub fn shortcuts(&self) -> &ShortcutPlugin {
        &self.shortcuts
    }

    pub fn shortcuts_mut(&mut self) -> &mut ShortcutPlugin {
        &mut self.shortcuts
    }

    pub fn set_apps(&mut self, apps: Vec<protocol::ApplicationEntry>) {
        self.launcher.set_apps(apps);
    }

    pub fn select_settings_section(&mut self, section: SettingsSection) {
        self.settings.select_section(section);
    }

    pub fn set_query(&mut self, query: String) {
        match self.active {
            PluginId::Launcher => self.launcher.set_query(query),
            PluginId::Clipboard => self.clipboard.set_query(query),
            PluginId::Json => {}
            PluginId::Yaml => {}
            PluginId::Markdown => {}
            PluginId::Translate => {}
            PluginId::Codec => {}
            PluginId::Settings => {}
            PluginId::System => {}
            PluginId::Shortcuts => {}
        }
    }

    pub fn clear_queries(&mut self) {
        self.launcher.clear_query();
        self.clipboard.clear_query();
    }

    pub fn current_count(&self) -> usize {
        match self.active {
            PluginId::Launcher => self.results().len(),
            PluginId::Clipboard => self.clipboard.current_entries().len(),
            PluginId::Json => 0,
            PluginId::Yaml => 0,
            PluginId::Markdown => 0,
            PluginId::Translate => 0,
            PluginId::Codec => 0,
            PluginId::Settings => 0,
            PluginId::System => 0,
            PluginId::Shortcuts => 0,
        }
    }

    pub fn results(&self) -> Vec<SearchResult> {
        let mut results = self.launcher.results();
        if self.launcher.files.is_some() {
            return results;
        }
        let mut plugin_results = Vec::new();
        let keep_plugin_searchable = !self.launcher.query().trim().is_empty();
        if self.registry.contains(PluginId::Clipboard)
            && (keep_plugin_searchable
                || self.launcher.is_plugin_entry_visible(PluginId::Clipboard))
            && ClipboardPlugin::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::ClipboardPlugin,
                detail: ResultDetail::ClipboardPlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Clipboard),
            });
        }
        if self.registry.contains(PluginId::Settings)
            && (keep_plugin_searchable || self.launcher.is_plugin_entry_visible(PluginId::Settings))
            && crate::plugin::settings::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::SettingsPlugin,
                detail: ResultDetail::SettingsPlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Settings),
            });
        }
        if self.registry.contains(PluginId::Json)
            && (keep_plugin_searchable || self.launcher.is_plugin_entry_visible(PluginId::Json))
            && JsonPlugin::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::JsonPlugin,
                detail: ResultDetail::JsonPlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Json),
            });
        }
        if self.registry.contains(PluginId::Yaml)
            && (keep_plugin_searchable || self.launcher.is_plugin_entry_visible(PluginId::Yaml))
            && YamlPlugin::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::YamlPlugin,
                detail: ResultDetail::YamlPlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Yaml),
            });
        }
        if self.registry.contains(PluginId::Markdown)
            && (keep_plugin_searchable || self.launcher.is_plugin_entry_visible(PluginId::Markdown))
            && MarkdownPlugin::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::MarkdownPlugin,
                detail: ResultDetail::MarkdownPlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Markdown),
            });
        }
        if self.registry.contains(PluginId::Translate)
            && (keep_plugin_searchable
                || self.launcher.is_plugin_entry_visible(PluginId::Translate))
            && TranslatePlugin::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::TranslatePlugin,
                detail: ResultDetail::TranslatePlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Translate),
            });
        }
        if self.registry.contains(PluginId::Codec)
            && (keep_plugin_searchable || self.launcher.is_plugin_entry_visible(PluginId::Codec))
            && CodecPlugin::matches_launcher_query(self.launcher.query())
        {
            plugin_results.push(SearchResult {
                title: ResultTitle::CodecPlugin,
                detail: ResultDetail::CodecPlugin,
                kind: ResultKind::Plugin,
                icon_path: None,
                action: CommandAction::OpenPlugin(PluginId::Codec),
            });
        }
        let insertion = results
            .iter()
            .position(|result| result.kind == ResultKind::Web)
            .unwrap_or(results.len());
        results.splice(insertion..insertion, plugin_results);
        self.launcher.sort_home_entries(&mut results);
        results
    }

    pub fn activate(&mut self, index: usize) -> PluginCommand {
        match self.active {
            PluginId::Launcher => self
                .results()
                .get(index)
                .map(|result| result.action.clone())
                .map(PluginCommand::Action)
                .unwrap_or(PluginCommand::None),
            PluginId::Clipboard => self
                .clipboard
                .activate_entry(index)
                .map(PluginCommand::PasteClipboard)
                .unwrap_or(PluginCommand::None),
            PluginId::Json => PluginCommand::None,
            PluginId::Yaml => PluginCommand::None,
            PluginId::Markdown => PluginCommand::None,
            PluginId::Translate => PluginCommand::None,
            PluginId::Codec => PluginCommand::None,
            PluginId::Settings => PluginCommand::None,
            PluginId::System => PluginCommand::None,
            PluginId::Shortcuts => PluginCommand::None,
        }
    }

    pub fn open(
        &mut self,
        plugin: PluginId,
        mut current_window: Option<&mut Window>,
        cx: &mut App,
    ) {
        if !self.registry.contains(plugin) || self.active == plugin {
            return;
        }
        if let Some(window) = current_window.as_deref_mut() {
            self.ensure_plugin(plugin, window, cx);
        }
        let previous = self.active;
        if !self.runs_in_background(previous) {
            self.suspend_plugin(previous);
        }
        let ready = matches!(
            self.registry.lifecycle(plugin),
            Some(PluginLifecycle::Active)
        ) || self.activate_plugin(plugin);
        if ready {
            if previous == PluginId::Clipboard && plugin != PluginId::Clipboard {
                self.clipboard.leave_page(current_window, cx);
            }
            self.active = plugin;
        } else if !self.runs_in_background(previous) {
            let _ = self.activate_plugin(previous);
        }
    }

    fn runs_in_background(&self, plugin: PluginId) -> bool {
        self.registry.manifest(plugin).is_some_and(|manifest| {
            matches!(manifest.kind, PluginKind::Service | PluginKind::Hybrid)
        })
    }

    fn load_plugins(&mut self) {
        for plugin in [
            PluginId::Launcher,
            PluginId::Clipboard,
            PluginId::Settings,
            PluginId::System,
            PluginId::Shortcuts,
        ] {
            let result = match plugin {
                PluginId::Launcher => self.launcher.on_load(),
                PluginId::Clipboard => self.clipboard.on_load(),
                PluginId::Settings => self.settings.on_load(),
                PluginId::System => self.system.on_load(),
                PluginId::Shortcuts => self.shortcuts.on_load(),
                _ => Ok(()),
            };
            self.record_lifecycle_result(plugin, result, PluginLifecycle::Loaded);
        }
    }

    fn activate_plugin(&mut self, plugin: PluginId) -> bool {
        if matches!(
            self.registry.lifecycle(plugin),
            Some(PluginLifecycle::Failed(_)) | Some(PluginLifecycle::Stopped)
        ) {
            return false;
        }
        let result = match plugin {
            PluginId::Launcher => self.launcher.on_activate(),
            PluginId::Clipboard => self.clipboard.on_activate(),
            PluginId::Json => self.json.as_mut().map_or(Ok(()), Plugin::on_activate),
            PluginId::Yaml => self.yaml.as_mut().map_or(Ok(()), Plugin::on_activate),
            PluginId::Markdown => self.markdown.as_mut().map_or(Ok(()), Plugin::on_activate),
            PluginId::Translate => self.translate.as_mut().map_or(Ok(()), Plugin::on_activate),
            PluginId::Codec => self.codec.as_mut().map_or(Ok(()), Plugin::on_activate),
            PluginId::Settings => self.settings.on_activate(),
            PluginId::System => self.system.on_activate(),
            PluginId::Shortcuts => self.shortcuts.on_activate(),
        };
        let activated = result.is_ok();
        self.record_lifecycle_result(plugin, result, PluginLifecycle::Active);
        activated
    }

    fn suspend_plugin(&mut self, plugin: PluginId) {
        let result = match plugin {
            PluginId::Launcher => self.launcher.on_suspend(),
            PluginId::Clipboard => self.clipboard.on_suspend(),
            PluginId::Json => self.json.as_mut().map_or(Ok(()), Plugin::on_suspend),
            PluginId::Yaml => self.yaml.as_mut().map_or(Ok(()), Plugin::on_suspend),
            PluginId::Markdown => self.markdown.as_mut().map_or(Ok(()), Plugin::on_suspend),
            PluginId::Translate => self.translate.as_mut().map_or(Ok(()), Plugin::on_suspend),
            PluginId::Codec => self.codec.as_mut().map_or(Ok(()), Plugin::on_suspend),
            PluginId::Settings => self.settings.on_suspend(),
            PluginId::System => self.system.on_suspend(),
            PluginId::Shortcuts => self.shortcuts.on_suspend(),
        };
        self.record_lifecycle_result(plugin, result, PluginLifecycle::Suspended);
    }

    fn record_lifecycle_result(
        &mut self,
        plugin: PluginId,
        result: Result<(), String>,
        success: PluginLifecycle,
    ) {
        self.registry.set_lifecycle(
            plugin,
            result.map_or_else(PluginLifecycle::Failed, |_| success),
        );
    }

    pub fn should_read_clipboard(&mut self) -> bool {
        if matches!(
            self.registry.lifecycle(PluginId::Clipboard),
            Some(PluginLifecycle::Active)
        ) {
            self.clipboard.should_read_clipboard()
        } else {
            false
        }
    }

    pub fn capture_clipboard(&mut self, item: ClipboardItem) -> bool {
        if matches!(
            self.registry.lifecycle(PluginId::Clipboard),
            Some(PluginLifecycle::Active)
        ) {
            self.clipboard.capture(item)
        } else {
            false
        }
    }

    pub fn set_clipboard_sort(&mut self, mode: clipboard::ClipboardSortMode) {
        self.clipboard.set_sort_mode(mode);
    }

    pub fn set_clipboard_filter(&mut self, mode: clipboard::ClipboardFilterMode) {
        self.clipboard.set_filter_mode(mode);
    }

    pub fn toggle_clipboard_favorite(&mut self, index: usize) -> bool {
        self.clipboard.toggle_favorite(index)
    }

    pub fn clear_clipboard_history(&mut self, current_clipboard: Option<ClipboardItem>) {
        self.clipboard.clear(current_clipboard);
    }

    pub fn ignore_clipboard_item(&mut self, item: Option<ClipboardItem>) {
        self.clipboard.ignore_item(item);
    }

    pub fn setting_definitions(&self, i18n: &crate::i18n::I18n) -> Vec<SettingDefinition> {
        let mut definitions = self.launcher.setting_definitions(i18n);
        definitions.extend(self.clipboard.setting_definitions(i18n));
        if let Some(json) = &self.json {
            definitions.extend(json.setting_definitions(i18n));
        }
        if let Some(yaml) = &self.yaml {
            definitions.extend(yaml.setting_definitions(i18n));
        }
        definitions
    }

    pub fn record_application_usage(&mut self, application: &protocol::ApplicationEntry) {
        self.launcher.record_application(application);
    }

    pub fn record_launcher_entry_usage(&mut self, action: &protocol::CommandAction) {
        self.launcher.record_entry_usage(action);
    }

    pub fn apply_setting(
        &mut self,
        change: &SettingsChange,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<HostEffect> {
        match change {
            SettingsChange::System(change) => match change {
                crate::plugin::system::SystemChange::Theme(theme) => {
                    self.system.apply(*change);
                    self.save_system_preferences();
                    vec![HostEffect::ApplyTheme(*theme)]
                }
                crate::plugin::system::SystemChange::AccentColor(accent) => {
                    self.system.apply(*change);
                    self.save_system_preferences();
                    vec![HostEffect::ApplyAccentColor(*accent)]
                }
                crate::plugin::system::SystemChange::Locale(locale) => {
                    self.system.apply(*change);
                    self.save_system_preferences();
                    if let Some(json) = &self.json {
                        json.set_locale(*locale, cx);
                    }
                    if let Some(yaml) = &self.yaml {
                        yaml.set_locale(*locale, cx);
                    }
                    if let Some(markdown) = &self.markdown {
                        markdown.set_locale(*locale, cx);
                    }
                    if let Some(codec) = &self.codec {
                        codec.set_locale(*locale, window, cx);
                    }
                    if let Some(web_search_settings) = &self.web_search_settings {
                        web_search_settings
                            .update(cx, |panel, cx| panel.set_locale(*locale, window, cx));
                    }
                    vec![HostEffect::ApplyLocale(*locale)]
                }
                crate::plugin::system::SystemChange::PanelSizePreset(_)
                | crate::plugin::system::SystemChange::CustomPanelSize { .. } => {
                    self.system.apply(*change);
                    self.save_system_preferences();
                    vec![HostEffect::ResizePanel(self.system.panel_size())]
                }
                crate::plugin::system::SystemChange::LaunchAtLogin(enabled) => {
                    // Isolated (test) loads must not touch the real login item.
                    let result = if self.storage_root.is_some() {
                        Ok(())
                    } else {
                        crate::platform::set_launch_at_login(*enabled)
                    };
                    if result.is_ok() {
                        self.system.apply(*change);
                    }
                    vec![HostEffect::LaunchAtLogin(result.map(|_| *enabled))]
                }
            },
            SettingsChange::Plugin { plugin, key, value } => match plugin {
                PluginId::Launcher => {
                    self.launcher.apply_setting(key, value);
                    Vec::new()
                }
                PluginId::Clipboard => {
                    self.clipboard.apply_setting(key, value);
                    Vec::new()
                }
                PluginId::Json => {
                    self.ensure_plugin(PluginId::Json, window, cx);
                    if let Some(json) = &mut self.json {
                        json.apply_setting(key, value, window, cx);
                    }
                    Vec::new()
                }
                PluginId::Yaml => {
                    self.ensure_plugin(PluginId::Yaml, window, cx);
                    if let Some(yaml) = &mut self.yaml {
                        yaml.apply_setting(key, value, window, cx);
                    }
                    Vec::new()
                }
                _ => Vec::new(),
            },
        }
    }

    fn save_system_preferences(&self) {
        let preferences = crate::state::Preferences {
            theme: self.system.theme(),
            accent_color: self.system.accent_color(),
            locale: self.system.locale(),
            panel_size: self.system.panel_size(),
        };
        match &self.storage_root {
            Some(root) => preferences.save_to(&root.join("preferences.conf")),
            None => preferences.save(),
        }
    }

    pub fn active_focus_handle(&self, cx: &App) -> Option<FocusHandle> {
        match self.active {
            PluginId::Json => self.json.as_ref().map(|p| p.focus_handle(cx)),
            PluginId::Yaml => self.yaml.as_ref().map(|p| p.focus_handle(cx)),
            PluginId::Markdown => self.markdown.as_ref().map(|p| p.focus_handle(cx)),
            PluginId::Translate => self.translate.as_ref().map(|p| p.focus_handle(cx)),
            PluginId::Codec => self.codec.as_ref().map(|p| p.focus_handle(cx)),
            _ => None,
        }
    }

    pub fn import_clipboard(
        &mut self,
        plugin: PluginId,
        text: String,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.ensure_plugin(plugin, window, cx);
        if plugin == PluginId::Json {
            if let Some(json) = &self.json {
                json.import_text(text, window, cx);
            }
        } else if plugin == PluginId::Yaml {
            if let Some(yaml) = &self.yaml {
                yaml.import_text(text, window, cx);
            }
        } else if plugin == PluginId::Markdown {
            if let Some(markdown) = &self.markdown {
                markdown.import_text(text, window, cx);
            }
        } else if plugin == PluginId::Translate {
            if let Some(translate) = &self.translate {
                translate.import_text(text, window, cx);
            }
        } else if plugin == PluginId::Codec {
            if let Some(codec) = &self.codec {
                codec.set_source_text(text, window, cx);
            }
        }
    }

    pub fn prepare_open(
        &mut self,
        plugin: PluginId,
        clipboard_text: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.ensure_plugin(plugin, window, cx);
        if plugin == PluginId::Json {
            if let (Some(json), Some(text)) = (&self.json, clipboard_text) {
                json.open_with_text(text, window, cx);
            }
        } else if plugin == PluginId::Yaml {
            if let (Some(yaml), Some(text)) = (&self.yaml, clipboard_text) {
                yaml.open_with_text(text, window, cx);
            }
        } else if plugin == PluginId::Translate {
            if let (Some(translate), Some(text)) = (
                &self.translate,
                clipboard_text.filter(|text| !text.trim().is_empty()),
            ) {
                translate.import_text(text, window, cx);
            }
        } else if plugin == PluginId::Codec {
            if let (Some(codec), Some(text)) = (
                &self.codec,
                clipboard_text.filter(|text| !text.trim().is_empty()),
            ) {
                codec.set_source_text(text, window, cx);
            }
        }
    }
}

impl Drop for PluginManager {
    fn drop(&mut self) {
        for plugin in [
            PluginId::Launcher,
            PluginId::Clipboard,
            PluginId::Json,
            PluginId::Yaml,
            PluginId::Markdown,
            PluginId::Translate,
            PluginId::Codec,
            PluginId::Settings,
            PluginId::System,
            PluginId::Shortcuts,
        ] {
            let result = match plugin {
                PluginId::Launcher => self.launcher.on_shutdown(),
                PluginId::Clipboard => self.clipboard.on_shutdown(),
                PluginId::Json => self.json.as_mut().map_or(Ok(()), Plugin::on_shutdown),
                PluginId::Yaml => self.yaml.as_mut().map_or(Ok(()), Plugin::on_shutdown),
                PluginId::Markdown => self.markdown.as_mut().map_or(Ok(()), Plugin::on_shutdown),
                PluginId::Translate => self.translate.as_mut().map_or(Ok(()), Plugin::on_shutdown),
                PluginId::Codec => self.codec.as_mut().map_or(Ok(()), Plugin::on_shutdown),
                PluginId::Settings => self.settings.on_shutdown(),
                PluginId::System => self.system.on_shutdown(),
                PluginId::Shortcuts => self.shortcuts.on_shutdown(),
            };
            self.record_lifecycle_result(plugin, result, PluginLifecycle::Stopped);
        }
    }
}
