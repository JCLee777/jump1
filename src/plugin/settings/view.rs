//! Settings plugin view.

use std::rc::Rc;

use gpui_kit::{
    component::input::{Input, InputState, NumberInput},
    prelude::*,
    *,
};

use crate::{
    hotkey,
    i18n::{I18n, Locale, Message},
    icon::{Glyph, tinted_badge},
    plugin::{
        PluginId,
        shortcuts::{ShortcutBinding, ShortcutBindingEvent},
    },
    theme::{AccentColor, AppTheme, PanelSizePreset},
    ui::{
        button::{ButtonVariant, button, segmented_group, segmented_item},
        list::{badge, ellipsis_text, section_heading},
        shell::{back_button, divider, header_title, kbd_hint},
        surface::{card, input_frame},
        toggle::toggle_switch,
    },
    update::{UpdateStatus, is_newer_version},
};

use super::{SettingDefinition, SettingsChange, SettingsSection};
use crate::plugin::system::{SystemChange, SystemPlugin, ThemeChoice};

pub type BackHandler = Rc<dyn for<'a, 'b> Fn(&'a mut Window, &'b mut App)>;
pub type ChangeHandler = Rc<dyn for<'a, 'b> Fn(SettingsChange, &'a mut Window, &'b mut App)>;
pub type SectionHandler = Rc<dyn for<'a, 'b> Fn(SettingsSection, &'a mut Window, &'b mut App)>;
pub type ShortcutHandler =
    Rc<dyn for<'a, 'b> Fn(ShortcutBindingEvent, &'a mut Window, &'b mut App)>;
pub type CheckUpdatesHandler = Rc<dyn for<'a, 'b> Fn(&'a mut Window, &'b mut App)>;
pub type OpenReleaseHandler = Rc<dyn for<'a, 'b> Fn(String, &'a mut Window, &'b mut App)>;
pub type DownloadUpdateHandler =
    Rc<dyn for<'a, 'b> Fn(String, String, &'a mut Window, &'b mut App)>;
pub type InstallUpdateHandler =
    Rc<dyn for<'a, 'b> Fn(String, std::path::PathBuf, &'a mut Window, &'b mut App)>;

#[allow(clippy::too_many_arguments)]
pub fn render(
    input: &Entity<InputState>,
    panel_width_input: &Entity<InputState>,
    panel_height_input: &Entity<InputState>,
    plugin_settings: Vec<SettingDefinition>,
    shortcut_bindings: Vec<ShortcutBinding>,
    recording_shortcut: Option<u64>,
    editing_query: Option<u64>,
    shortcut_conflicts: Vec<u64>,
    selected_section: SettingsSection,
    system: &SystemPlugin,
    i18n: &I18n,
    theme: &AppTheme,
    on_back: BackHandler,
    on_change: ChangeHandler,
    on_section: SectionHandler,
    on_shortcut: ShortcutHandler,
    update_status: &UpdateStatus,
    on_check_updates: CheckUpdatesHandler,
    on_open_release: OpenReleaseHandler,
    on_download_update: DownloadUpdateHandler,
    on_install_update: InstallUpdateHandler,
    web_search_settings: Entity<crate::plugin::launcher::web_search::WebSearchSettingsPanel>,
    translate_settings: Entity<crate::plugin::translate::view::TranslateSettingsPanel>,
) -> AnyElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let mut plugin_ids = Vec::new();
    for setting in &plugin_settings {
        if !plugin_ids.contains(&setting.plugin) {
            plugin_ids.push(setting.plugin);
        }
    }
    if !plugin_ids.contains(&PluginId::Translate) {
        plugin_ids.push(PluginId::Translate);
    }
    let selected_plugin = match selected_section {
        SettingsSection::Plugin(plugin) => Some(plugin),
        _ => None,
    };
    let content_id = match selected_section {
        SettingsSection::General => "settings-content-general".to_owned(),
        SettingsSection::Shortcuts => "settings-content-shortcuts".to_owned(),
        SettingsSection::Plugin(plugin) => format!("settings-content-{}", plugin.slug()),
    };
    let (content_title, content_description) = match selected_section {
        SettingsSection::General => (
            i18n.text(Message::SettingsGeneral),
            i18n.text(Message::SettingsGeneralDescription),
        ),
        SettingsSection::Shortcuts => (
            i18n.text(Message::ShortcutBindings),
            i18n.text(Message::ShortcutBindingsDescription),
        ),
        SettingsSection::Plugin(plugin) => {
            let (title, description, _) = plugin_presentation(plugin, i18n);
            (title, description)
        }
    };

    div()
        .size_full()
        .flex()
        .font_family(typography.sans.clone())
        .bg(theme.materials.window)
        .text_color(colors.foreground)
        .child(
            div()
                .w(theme.metrics.settings_sidebar_width)
                .h_full()
                .flex()
                .flex_col()
                .px(spacing.sm)
                .pt(theme.metrics.header_top)
                .pb(spacing.sm)
                .border_r_1()
                .border_color(theme.materials.divider)
                .bg(theme.materials.sidebar)
                .child(
                    div()
                        .h(px(36.))
                        .px(spacing.xs)
                        .flex()
                        .items_center()
                        .gap(spacing.sm)
                        .mb(spacing.sm)
                        .child(back_button("settings-back", theme, move |window, cx| {
                            on_back(window, cx);
                        }))
                        .child(header_title(i18n.text(Message::SettingsName), theme)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(section_heading(i18n.text(Message::SettingsSystem), theme))
                        .child(sidebar_item(
                            "settings-general",
                            i18n.text(Message::SettingsGeneral),
                            Glyph::Appearance,
                            selected_section == SettingsSection::General,
                            SettingsSection::General,
                            &on_section,
                            theme,
                        ))
                        .child(sidebar_item(
                            "settings-shortcuts",
                            i18n.text(Message::ShortcutBindings),
                            Glyph::Application,
                            selected_section == SettingsSection::Shortcuts,
                            SettingsSection::Shortcuts,
                            &on_section,
                            theme,
                        ))
                        .child(div().h(spacing.sm))
                        .child(section_heading(i18n.text(Message::SettingsPlugins), theme))
                        .children(plugin_ids.into_iter().map(|plugin| {
                            let (title, _, icon) = plugin_presentation(plugin, i18n);
                            sidebar_item(
                                plugin.slug(),
                                title,
                                icon,
                                selected_section == SettingsSection::Plugin(plugin),
                                SettingsSection::Plugin(plugin),
                                &on_section,
                                theme,
                            )
                        })),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .px(spacing.xs)
                        .pt(spacing.sm)
                        .border_t_1()
                        .border_color(theme.materials.divider)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(badge(
                            format!("v{}", env!("CARGO_PKG_VERSION")),
                            false,
                            theme,
                        ))
                        .child(kbd_hint(i18n.text(Message::SettingsKeyboardHint), theme)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .flex()
                .flex_col()
                .px(spacing.xl)
                .pt(theme.metrics.header_top)
                .gap(spacing.md)
                .child(content_heading(content_title, content_description, theme))
                .child(
                    div()
                        .id(content_id)
                        .w_full()
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .pb(spacing.xl)
                        .when(selected_section == SettingsSection::General, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(spacing.md)
                                    .child(
                                        card(theme)
                                            .child(setting_row(
                                                i18n.text(Message::SettingsTheme),
                                                [
                                                    (
                                                        ThemeChoice::System,
                                                        "theme-system",
                                                        i18n.text(Message::ThemeSystem),
                                                    ),
                                                    (
                                                        ThemeChoice::Light,
                                                        "theme-light",
                                                        i18n.text(Message::ThemeLight),
                                                    ),
                                                    (
                                                        ThemeChoice::Dark,
                                                        "theme-dark",
                                                        i18n.text(Message::ThemeDark),
                                                    ),
                                                ],
                                                system.theme(),
                                                &on_change,
                                                theme,
                                            ))
                                            .child(inset_divider(theme))
                                            .child(accent_color_row(
                                                system.accent_color(),
                                                i18n,
                                                &on_change,
                                                theme,
                                            ))
                                            .child(inset_divider(theme))
                                            .child(setting_row(
                                                i18n.text(Message::SettingsLanguage),
                                                [
                                                    (
                                                        Locale::ZhCn,
                                                        "language-zh-cn",
                                                        i18n.text(Message::LanguageChinese),
                                                    ),
                                                    (
                                                        Locale::EnUs,
                                                        "language-en-us",
                                                        i18n.text(Message::LanguageEnglish),
                                                    ),
                                                ],
                                                system.locale(),
                                                &on_change,
                                                theme,
                                            ))
                                            .child(inset_divider(theme))
                                            .child(setting_row(
                                                i18n.text(Message::SettingsPanelSize),
                                                [
                                                    (
                                                        PanelSizePreset::Small,
                                                        "panel-size-small",
                                                        i18n.text(Message::PanelSizeSmall),
                                                    ),
                                                    (
                                                        PanelSizePreset::Medium,
                                                        "panel-size-medium",
                                                        i18n.text(Message::PanelSizeMedium),
                                                    ),
                                                    (
                                                        PanelSizePreset::Large,
                                                        "panel-size-large",
                                                        i18n.text(Message::PanelSizeLarge),
                                                    ),
                                                    (
                                                        PanelSizePreset::Custom,
                                                        "panel-size-custom",
                                                        i18n.text(Message::PanelSizeCustom),
                                                    ),
                                                ],
                                                system.panel_size().preset,
                                                &on_change,
                                                theme,
                                            ))
                                            .when(
                                                system.panel_size().preset
                                                    == PanelSizePreset::Custom,
                                                |this| {
                                                    this.child(panel_dimensions_row(
                                                        panel_width_input,
                                                        panel_height_input,
                                                        i18n,
                                                        theme,
                                                    ))
                                                },
                                            )
                                            .child(inset_divider(theme))
                                            .child(boolean_setting_row(
                                                "settings-launch-at-login",
                                                i18n.text(Message::SettingsLaunchAtLogin),
                                                i18n.text(
                                                    Message::SettingsLaunchAtLoginDescription,
                                                ),
                                                system.launch_at_login(),
                                                SystemChange::LaunchAtLogin,
                                                &on_change,
                                                theme,
                                            )),
                                    )
                                    .when(
                                        cfg!(any(
                                            target_os = "macos",
                                            all(target_os = "windows", target_arch = "x86_64")
                                        )),
                                        |this| {
                                            this.child(update_panel(
                                                update_status,
                                                env!("CARGO_PKG_VERSION"),
                                                i18n,
                                                theme,
                                                &on_check_updates,
                                                &on_open_release,
                                                &on_download_update,
                                                &on_install_update,
                                            ))
                                        },
                                    ),
                            )
                        })
                        .when_some(selected_plugin, |this, plugin| {
                            this.child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(spacing.md)
                                    .children(
                                        plugin_settings
                                            .into_iter()
                                            .filter(|setting| setting.plugin == plugin)
                                            .map(|setting| {
                                                plugin_setting_row(setting, &on_change, theme)
                                            }),
                                    )
                                    .when(plugin == PluginId::Launcher, |this| {
                                        this.child(web_search_settings.clone().into_any_element())
                                    })
                                    .when(plugin == PluginId::Translate, |this| {
                                        this.child(
                                            card(theme).p(spacing.md).child(
                                                translate_settings.clone().into_any_element(),
                                            ),
                                        )
                                    }),
                            )
                        })
                        .when(selected_section == SettingsSection::Shortcuts, |this| {
                            this.child(shortcut_bindings_panel(
                                input,
                                shortcut_bindings,
                                recording_shortcut,
                                editing_query,
                                shortcut_conflicts,
                                i18n,
                                theme,
                                &on_shortcut,
                            ))
                        }),
                ),
        )
        .into_any_element()
}

fn inset_divider(theme: &AppTheme) -> Div {
    div()
        .h(theme.metrics.divider)
        .ml(theme.semantic.spacing.md)
        .bg(theme.materials.divider)
}

fn update_panel(
    status: &UpdateStatus,
    current_version: &str,
    i18n: &I18n,
    theme: &AppTheme,
    on_check: &CheckUpdatesHandler,
    on_open_release: &OpenReleaseHandler,
    on_download_update: &DownloadUpdateHandler,
    on_install_update: &InstallUpdateHandler,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let releases = status.releases();
    let latest = releases.and_then(|releases| releases.first());
    let has_update =
        latest.is_some_and(|release| is_newer_version(&release.version, current_version));
    let state_text = match status {
        UpdateStatus::NotChecked => i18n.text(Message::SettingsNeverChecked).to_owned(),
        UpdateStatus::Checking => i18n.text(Message::SettingsCheckingUpdates).to_owned(),
        UpdateStatus::Failed(error) => {
            format!("{}: {error}", i18n.text(Message::SettingsCheckFailed))
        }
        UpdateStatus::Ready(releases) => match releases.first() {
            Some(_) if has_update => i18n.text(Message::SettingsUpdateAvailable).to_owned(),
            Some(_) => i18n.text(Message::SettingsUpToDate).to_owned(),
            None => i18n.text(Message::SettingsNoReleases).to_owned(),
        },
        UpdateStatus::Downloading { .. } => {
            i18n.text(Message::SettingsDownloadingUpdate).to_owned()
        }
        UpdateStatus::Downloaded { .. } => i18n.text(Message::SettingsUpdateDownloaded).to_owned(),
        UpdateStatus::Installing { .. } => i18n.text(Message::SettingsInstallingUpdate).to_owned(),
        UpdateStatus::DownloadFailed { error, .. } => {
            format!("{}: {error}", i18n.text(Message::SettingsDownloadFailed))
        }
        UpdateStatus::InstallFailed { error, .. } => {
            format!("{}: {error}", i18n.text(Message::SettingsInstallFailed))
        }
    };
    let is_busy = status.is_busy();
    let check_label = if matches!(status, UpdateStatus::Checking) {
        i18n.text(Message::SettingsCheckingUpdates)
    } else {
        i18n.text(Message::SettingsCheckForUpdates)
    };
    let check_callback = on_check.clone();

    let mut panel = card(theme)
        .flex()
        .flex_col()
        .gap(spacing.sm)
        .p(spacing.md)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(spacing.md)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(spacing.xxs)
                        .child(
                            div()
                                .text_size(typography.sm.size)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(i18n.text(Message::SettingsUpdatesTitle)),
                        )
                        .child(
                            div()
                                .text_size(typography.xs.size)
                                .text_color(colors.muted_foreground)
                                .child(format!(
                                    "{}：v{current_version}",
                                    i18n.text(Message::SettingsCurrentVersion)
                                )),
                        ),
                )
                .child(button(
                    "settings-check-updates",
                    check_label,
                    None,
                    ButtonVariant::Secondary,
                    is_busy,
                    theme,
                    move |window, cx| check_callback(window, cx),
                )),
        )
        .child(
            div()
                .text_size(typography.xs.size)
                .text_color(colors.muted_foreground)
                .child(state_text),
        );

    if let Some(release) =
        latest.filter(|_| has_update || matches!(status, UpdateStatus::InstallFailed { .. }))
    {
        enum UpdateButtonAction {
            OpenRelease(String),
            Download(String, String),
            Install(String, std::path::PathBuf),
            Disabled,
        }
        let (button_label, button_action) = match status {
            UpdateStatus::Downloading { version, .. } if version == &release.version => (
                i18n.text(Message::SettingsDownloadingUpdate),
                UpdateButtonAction::Disabled,
            ),
            UpdateStatus::Installing { version, .. } if version == &release.version => (
                i18n.text(Message::SettingsInstallingUpdate),
                UpdateButtonAction::Disabled,
            ),
            UpdateStatus::Downloaded {
                version,
                package_path,
                ..
            } if version == &release.version => (
                i18n.text(Message::SettingsInstallUpdate),
                UpdateButtonAction::Install(version.clone(), package_path.clone()),
            ),
            UpdateStatus::InstallFailed { version, .. } if version == &release.version => (
                i18n.text(Message::SettingsOpenRelease),
                UpdateButtonAction::OpenRelease(release.release_url.clone()),
            ),
            _ if release.download_url.is_some() => (
                i18n.text(Message::SettingsDownloadUpdate),
                UpdateButtonAction::Download(
                    release.version.clone(),
                    release.download_url.clone().unwrap_or_default(),
                ),
            ),
            _ => (
                i18n.text(Message::SettingsOpenRelease),
                UpdateButtonAction::OpenRelease(release.release_url.clone()),
            ),
        };
        let update_button = match button_action {
            UpdateButtonAction::OpenRelease(url) => {
                let callback = on_open_release.clone();
                button(
                    "settings-update-action",
                    button_label,
                    None,
                    ButtonVariant::Primary,
                    false,
                    theme,
                    move |window, cx| callback(url.clone(), window, cx),
                )
            }
            UpdateButtonAction::Download(version, url) => {
                let callback = on_download_update.clone();
                button(
                    "settings-update-action",
                    button_label,
                    None,
                    ButtonVariant::Primary,
                    false,
                    theme,
                    move |window, cx| callback(version.clone(), url.clone(), window, cx),
                )
            }
            UpdateButtonAction::Install(version, package_path) => {
                let callback = on_install_update.clone();
                button(
                    "settings-update-action",
                    button_label,
                    None,
                    ButtonVariant::Primary,
                    false,
                    theme,
                    move |window, cx| callback(version.clone(), package_path.clone(), window, cx),
                )
            }
            UpdateButtonAction::Disabled => button(
                "settings-update-action",
                button_label,
                None,
                ButtonVariant::Primary,
                true,
                theme,
                |_, _| {},
            ),
        };

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(spacing.md)
                .child(
                    div()
                        .text_size(typography.xs.size)
                        .text_color(colors.accent)
                        .font_weight(FontWeight::MEDIUM)
                        .child(format!(
                            "v{}",
                            release
                                .version
                                .strip_prefix('v')
                                .unwrap_or(&release.version)
                        )),
                )
                .child(update_button),
        );

        let notes = release.notes.for_locale(i18n.locale());
        if !notes.is_empty() && has_update {
            panel = panel.child(divider(theme)).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(spacing.xs)
                    .child(
                        div()
                            .text_size(typography.xs.size)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n.text(Message::SettingsReleaseNotes)),
                    )
                    .child(
                        div()
                            .text_size(typography.xs.size)
                            .line_height(typography.xs.line_height)
                            .text_color(colors.muted_foreground)
                            .child(notes.to_owned()),
                    ),
            );
        }
    }

    let fallback_url = match status {
        UpdateStatus::Failed(_) => Some("https://github.com/JCLee777/jump1/releases".to_owned()),
        UpdateStatus::DownloadFailed { .. } => latest.map(|release| release.release_url.clone()),
        _ => None,
    };
    if let Some(url) = fallback_url {
        let callback = on_open_release.clone();
        panel = panel.child(
            div()
                .id("settings-open-releases")
                .text_size(typography.xs.size)
                .text_color(colors.primary)
                .cursor_pointer()
                .on_click(move |_, window, cx| callback(url.clone(), window, cx))
                .child(i18n.text(Message::SettingsOpenRelease)),
        );
    }

    panel
}

fn plugin_presentation(plugin: PluginId, i18n: &I18n) -> (&'static str, &'static str, Glyph) {
    let (title, description, icon) = match plugin {
        PluginId::Launcher => (
            Message::SettingsLauncher,
            Message::SettingsLauncherDescription,
            Glyph::Search,
        ),
        PluginId::Clipboard => (
            Message::ClipboardName,
            Message::ClipboardDescription,
            Glyph::Clipboard,
        ),
        PluginId::Json => (Message::JsonName, Message::JsonDescription, Glyph::Json),
        PluginId::Yaml => (Message::YamlName, Message::YamlDescription, Glyph::Yaml),
        PluginId::Markdown => (
            Message::MarkdownName,
            Message::MarkdownDescription,
            Glyph::Markdown,
        ),
        PluginId::Translate => (
            Message::TranslateName,
            Message::TranslateSettingsDescription,
            Glyph::Translate,
        ),
        PluginId::Codec => (Message::CodecName, Message::CodecDescription, Glyph::Codec),
        _ => (
            Message::SettingsPlugins,
            Message::SettingsPluginsDescription,
            Glyph::Plugins,
        ),
    };
    (i18n.text(title), i18n.text(description), icon)
}

#[allow(clippy::too_many_arguments)]
fn sidebar_item(
    id: &'static str,
    title: &'static str,
    icon: Glyph,
    active: bool,
    section: SettingsSection,
    on_section: &SectionHandler,
    theme: &AppTheme,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let callback = on_section.clone();
    let selected_background = theme.materials.selection;
    let selected_foreground = theme.materials.selection_foreground;
    let hover_background = theme.materials.hover;

    div()
        .id(id)
        .w_full()
        .h(theme.metrics.settings_sidebar_item_height)
        .px(px(8.))
        .flex()
        .items_center()
        .gap(spacing.sm)
        .rounded(px(7.))
        .cursor_pointer()
        .bg(if active {
            selected_background
        } else {
            transparent_black()
        })
        .text_color(if active {
            selected_foreground
        } else {
            colors.foreground
        })
        .hover(move |this| {
            this.bg(if active {
                selected_background
            } else {
                hover_background
            })
        })
        .on_click(move |_, window, cx| callback(section, window, cx))
        .child(tinted_badge(
            icon,
            theme.metrics.settings_sidebar_icon_box,
            theme.metrics.settings_sidebar_icon,
            active,
            theme,
        ))
        .child(
            div()
                .text_size(px(13.))
                .line_height(typography.sm.line_height)
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .child(title),
        )
}

fn content_heading(
    title: &'static str,
    description: &'static str,
    theme: &AppTheme,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;

    div()
        .flex()
        .flex_col()
        .gap(spacing.xxs)
        .child(
            div()
                .text_size(typography.lg.size)
                .line_height(typography.lg.line_height)
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .text_size(typography.xs.size)
                .line_height(typography.xs.line_height)
                .text_color(colors.muted_foreground)
                .child(description),
        )
}

fn setting_row<T: Copy + Eq + 'static, const N: usize>(
    title: &'static str,
    options: [(T, &'static str, &'static str); N],
    selected: T,
    on_change: &ChangeHandler,
    theme: &AppTheme,
) -> impl IntoElement
where
    SettingsChange: From<T>,
{
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;

    div()
        .w_full()
        .min_h(theme.metrics.setting_row_height)
        .px(spacing.lg)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.xl)
        .child(
            div()
                .text_size(typography.sm.size)
                .line_height(typography.sm.line_height)
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .child(segmented_options(options, selected, on_change, theme))
}

fn accent_color_row(
    selected: AccentColor,
    i18n: &I18n,
    on_change: &ChangeHandler,
    theme: &AppTheme,
) -> impl IntoElement {
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let options = [
        AccentColor::Blue,
        AccentColor::Purple,
        AccentColor::Pink,
        AccentColor::Orange,
        AccentColor::Green,
        AccentColor::Teal,
    ];

    div()
        .w_full()
        .min_h(theme.metrics.setting_row_height)
        .px(spacing.lg)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.md)
        .child(
            div()
                .text_size(typography.sm.size)
                .line_height(typography.sm.line_height)
                .font_weight(FontWeight::MEDIUM)
                .child(i18n.text(Message::SettingsAccentColor)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(spacing.xs)
                .children(options.into_iter().map(|accent| {
                    let active = accent == selected;
                    let color = accent.color();
                    let callback = on_change.clone();
                    div()
                        .id(format!("accent-color-{}", accent.key()))
                        .test_support()
                        .size(theme.metrics.accent_swatch_hit_size)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_2()
                        .border_color(if active { color } else { transparent_black() })
                        .cursor_pointer()
                        .hover(move |this| {
                            if active {
                                this
                            } else {
                                this.bg(theme.materials.hover)
                            }
                        })
                        .on_click(move |_, window, cx| {
                            callback(
                                SettingsChange::System(SystemChange::AccentColor(accent)),
                                window,
                                cx,
                            )
                        })
                        .child(
                            div()
                                .size(theme.metrics.accent_swatch_size)
                                .rounded_full()
                                .bg(color)
                                .shadow_xs(),
                        )
                        .into_any_element()
                })),
        )
}

fn panel_dimensions_row(
    width_input: &Entity<InputState>,
    height_input: &Entity<InputState>,
    i18n: &I18n,
    theme: &AppTheme,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let width_label = div()
        .text_size(typography.xs.size)
        .text_color(colors.muted_foreground)
        .child(i18n.text(Message::SettingsPanelWidth));
    let height_label = div()
        .text_size(typography.xs.size)
        .text_color(colors.muted_foreground)
        .child(i18n.text(Message::SettingsPanelHeight));

    div()
        .w_full()
        .min_h(px(76.))
        .px(spacing.lg)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.xl)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(spacing.xxs)
                .child(
                    div()
                        .text_size(typography.sm.size)
                        .font_weight(FontWeight::MEDIUM)
                        .child(i18n.text(Message::SettingsPanelSizeCustomDimensions)),
                )
                .child(
                    div()
                        .text_size(typography.xs.size)
                        .text_color(colors.muted_foreground)
                        .child(i18n.text(Message::SettingsPanelSizeDescription)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(spacing.sm)
                .child(
                    NumberInput::new(width_input)
                        .w(px(144.))
                        .prefix(width_label)
                        .suffix("px")
                        .bg(theme.materials.input_bg),
                )
                .child(
                    NumberInput::new(height_input)
                        .w(px(144.))
                        .prefix(height_label)
                        .suffix("px")
                        .bg(theme.materials.input_bg),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn boolean_setting_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    checked: bool,
    change: fn(bool) -> SystemChange,
    on_change: &ChangeHandler,
    theme: &AppTheme,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let callback = on_change.clone();

    div()
        .w_full()
        .min_h(px(76.))
        .px(spacing.lg)
        .py(spacing.md)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.xl)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(spacing.xxs)
                .child(
                    div()
                        .text_size(typography.sm.size)
                        .line_height(typography.sm.line_height)
                        .font_weight(FontWeight::MEDIUM)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(typography.xs.size)
                        .line_height(typography.xs.line_height)
                        .text_color(colors.muted_foreground)
                        .child(description),
                ),
        )
        .child(toggle_switch(
            id,
            checked,
            theme,
            move |checked, window, cx| {
                callback(SettingsChange::System(change(checked)), window, cx)
            },
        ))
}

fn segmented_options<T: Copy + Eq + 'static, const N: usize>(
    options: [(T, &'static str, &'static str); N],
    selected: T,
    on_change: &ChangeHandler,
    theme: &AppTheme,
) -> impl IntoElement
where
    SettingsChange: From<T>,
{
    segmented_group(theme).children(options.into_iter().map(|(value, id, label)| {
        let active = value == selected;
        let callback = on_change.clone();
        segmented_item(id, label, active, theme, move |window, cx| {
            callback(SettingsChange::from(value), window, cx)
        })
    }))
}

fn plugin_setting_row(
    setting: SettingDefinition,
    on_change: &ChangeHandler,
    theme: &AppTheme,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let plugin = setting.plugin;
    let key = setting.key;
    let visibility_setting = setting.options.len() == 2
        && setting.options.iter().any(|(value, _)| value == "show")
        && setting.options.iter().any(|(value, _)| value == "hide");
    let is_visible = setting.selected == "show";

    card(theme)
        .when(key == "project_editor", |row| row.flex_col())
        .min_h(theme.metrics.setting_row_height)
        .px(spacing.md)
        .py(spacing.sm)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.lg)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(spacing.xxs)
                .child(
                    div()
                        .text_size(typography.sm.size)
                        .line_height(typography.sm.line_height)
                        .font_weight(FontWeight::MEDIUM)
                        .child(setting.title),
                )
                .child(
                    div()
                        .text_size(typography.xs.size)
                        .line_height(typography.xs.line_height)
                        .text_color(colors.muted_foreground)
                        .child(setting.description),
                ),
        )
        .child(
            div()
                .when(visibility_setting, |this| {
                    let callback = on_change.clone();
                    this.flex().items_center().child(toggle_switch(
                        format!("setting-{key}"),
                        is_visible,
                        theme,
                        move |checked, window, cx| {
                            callback(
                                SettingsChange::Plugin {
                                    plugin,
                                    key: key.to_owned(),
                                    value: if checked { "show" } else { "hide" }.to_owned(),
                                },
                                window,
                                cx,
                            )
                        },
                    ))
                })
                .when(!visibility_setting, |this| {
                    this.child(
                        segmented_group(theme)
                            .when(key == "project_editor", |group| group.flex_wrap().w_full())
                            .children(setting.options.into_iter().map(|(value, label)| {
                                let active = value == setting.selected;
                                let callback = on_change.clone();
                                segmented_item(
                                    format!("setting-{key}-{value}"),
                                    label,
                                    active,
                                    theme,
                                    move |window, cx| {
                                        callback(
                                            SettingsChange::Plugin {
                                                plugin,
                                                key: key.to_owned(),
                                                value: value.clone(),
                                            },
                                            window,
                                            cx,
                                        )
                                    },
                                )
                            })),
                    )
                }),
        )
}

#[allow(clippy::too_many_arguments)]
fn shortcut_bindings_panel(
    input: &Entity<InputState>,
    bindings: Vec<ShortcutBinding>,
    recording_shortcut: Option<u64>,
    editing_query: Option<u64>,
    shortcut_conflicts: Vec<u64>,
    i18n: &I18n,
    theme: &AppTheme,
    on_shortcut: &ShortcutHandler,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let add_handler = on_shortcut.clone();

    div()
        .flex()
        .flex_col()
        .gap(spacing.sm)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(spacing.sm)
                .px(spacing.md)
                .text_size(typography.xs.size)
                .line_height(typography.xs.line_height)
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors.muted_foreground)
                .child(
                    div()
                        .w(theme.metrics.shortcut_key_width)
                        .child(i18n.text(Message::ShortcutKeyColumn)),
                )
                .child(
                    div()
                        .flex_1()
                        .child(i18n.text(Message::ShortcutTargetColumn)),
                )
                .child(
                    div()
                        .w(theme.metrics.shortcut_copy_width)
                        .text_center()
                        .child(i18n.text(Message::ShortcutAutoCopyColumn)),
                )
                .child(div().w(theme.metrics.toolbar_button_height)),
        )
        .child(
            card(theme)
                .when(bindings.is_empty(), |this| {
                    this.child(
                        div()
                            .p(spacing.xl)
                            .text_size(typography.sm.size)
                            .text_color(colors.muted_foreground)
                            .child(i18n.text(Message::ShortcutBindingsEmpty)),
                    )
                })
                .children({
                    let total = bindings.len();
                    bindings
                        .into_iter()
                        .enumerate()
                        .map(move |(index, binding)| {
                            let conflicted = shortcut_conflicts.contains(&binding.id);
                            let is_last = index + 1 == total;
                            shortcut_binding_row(
                                input,
                                binding,
                                recording_shortcut,
                                editing_query,
                                conflicted,
                                is_last,
                                i18n,
                                theme,
                                on_shortcut,
                            )
                        })
                }),
        )
        .child(div().flex().child(button(
            "shortcut-binding-add",
            i18n.text(Message::ShortcutBindingAdd),
            None,
            ButtonVariant::Secondary,
            false,
            theme,
            move |window, cx| add_handler(ShortcutBindingEvent::Add, window, cx),
        )))
}

#[allow(clippy::too_many_arguments)]
fn shortcut_binding_row(
    input: &Entity<InputState>,
    binding: ShortcutBinding,
    recording_shortcut: Option<u64>,
    editing_query: Option<u64>,
    conflicted: bool,
    is_last: bool,
    i18n: &I18n,
    theme: &AppTheme,
    on_shortcut: &ShortcutHandler,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let id = binding.id;
    let record_handler = on_shortcut.clone();
    let edit_handler = on_shortcut.clone();
    let remove_handler = on_shortcut.clone();
    let copy_handler = on_shortcut.clone();
    let recording = recording_shortcut == Some(id);
    let editing = editing_query == Some(id);
    let shortcut = if recording {
        i18n.text(Message::ShortcutRecording).into()
    } else if binding.shortcut.is_empty() {
        i18n.text(Message::ShortcutRecord).into()
    } else {
        hotkey::shortcut_label(&binding.shortcut)
    };
    let shortcut = if conflicted {
        format!("{shortcut} · {}", i18n.text(Message::ShortcutConflict))
    } else {
        shortcut
    };

    div()
        .w_full()
        .min_h(px(50.))
        .px(spacing.md)
        .flex()
        .items_center()
        .gap(spacing.sm)
        .when(!is_last, |this| {
            this.border_b_1().border_color(theme.materials.divider)
        })
        .child(
            input_frame(recording || conflicted, theme)
                .id(format!("shortcut-record-{id}"))
                .w(theme.metrics.shortcut_key_width)
                .h(theme.metrics.control_height)
                .px(spacing.sm)
                .flex()
                .items_center()
                .justify_center()
                .when(conflicted, |this| this.border_color(colors.destructive))
                .cursor_pointer()
                .font_family(typography.mono.clone())
                .text_size(typography.xs.size)
                .text_color(if conflicted {
                    colors.destructive
                } else if recording {
                    colors.accent
                } else {
                    colors.foreground
                })
                .on_click(move |_, window, cx| {
                    record_handler(ShortcutBindingEvent::Record(id), window, cx)
                })
                .child(shortcut),
        )
        .child(
            input_frame(editing, theme)
                .id(format!("shortcut-query-{id}"))
                .h(theme.metrics.control_height)
                .flex_1()
                .min_w(px(0.))
                .px(spacing.sm)
                .flex()
                .items_center()
                .cursor_text()
                .on_click(move |_, window, cx| {
                    edit_handler(ShortcutBindingEvent::EditQuery(id), window, cx)
                })
                .when(editing, |this| {
                    this.child(Input::new(input).appearance(false).w_full().bordered(false))
                })
                .when(!editing, |this| {
                    this.child(
                        div()
                            .w_full()
                            .text_size(typography.sm.size)
                            .line_height(typography.sm.line_height)
                            .text_color(if binding.query.is_empty() {
                                colors.muted_foreground
                            } else {
                                colors.foreground
                            })
                            .child(ellipsis_text(if binding.query.is_empty() {
                                i18n.text(Message::ShortcutTargetPlaceholder).to_owned()
                            } else {
                                binding.query
                            })),
                    )
                }),
        )
        .child(
            div()
                .w(theme.metrics.shortcut_copy_width)
                .flex()
                .items_center()
                .justify_center()
                .child(toggle_switch(
                    format!("shortcut-copy-{id}"),
                    binding.auto_copy,
                    theme,
                    move |checked, window, cx| {
                        copy_handler(ShortcutBindingEvent::SetAutoCopy(id, checked), window, cx)
                    },
                )),
        )
        .child(
            div()
                .id(format!("shortcut-remove-{id}"))
                .size(theme.metrics.toolbar_button_height)
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.semantic.radius.md)
                .cursor_pointer()
                .text_color(colors.muted_foreground)
                .hover(move |this| {
                    this.bg(colors.destructive.opacity(0.12))
                        .text_color(colors.destructive)
                })
                .on_click(move |_, window, cx| {
                    remove_handler(ShortcutBindingEvent::Remove(id), window, cx)
                })
                .child("×"),
        )
}

impl From<ThemeChoice> for SettingsChange {
    fn from(value: ThemeChoice) -> Self {
        Self::System(SystemChange::Theme(value))
    }
}

impl From<Locale> for SettingsChange {
    fn from(value: Locale) -> Self {
        Self::System(SystemChange::Locale(value))
    }
}

impl From<PanelSizePreset> for SettingsChange {
    fn from(value: PanelSizePreset) -> Self {
        Self::System(SystemChange::PanelSizePreset(value))
    }
}
