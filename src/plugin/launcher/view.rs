//! Redesigned Raycast-style Launcher command palette page.

use std::rc::Rc;

use gpui_kit::{
    component::input::{Input, InputState},
    prelude::*,
    *,
};

use crate::{
    i18n::{I18n, Message},
    icon::{Glyph, glyph, tinted_badge},
    theme::AppTheme,
    ui::{
        list::{badge, ellipsis_text, empty_state, list_row, section_heading},
        shell::{divider, kbd_hint, page_root, status_bar},
    },
};

use super::{CommandAction, LauncherPlugin, ResultKind, SearchResult};

pub type ActivateHandler = Rc<dyn for<'a, 'b> Fn(CommandAction, &'a mut Window, &'b mut App)>;

pub fn action_menu(
    input: &Entity<InputState>,
    scroll: &ScrollHandle,
    rows: Vec<SearchResult>,
    selected: usize,
    browser: Option<&crate::plugin::git::browser::Browser>,
    i18n: &I18n,
    theme: &AppTheme,
    activate: ActivateHandler,
) -> AnyElement {
    let count = rows.len();
    page_root(theme)
        .child(search_header(input, theme, browser.is_none()))
        .child(divider(theme))
        .child(
            result_list(scroll, theme)
                .when(count == 0, |list| {
                    list.child(empty_state(
                        Glyph::Search,
                        i18n.text(browser.map_or(Message::EmptyResults, |b| b.empty())),
                        theme,
                    ))
                })
                .children(rows.into_iter().enumerate().map(|(index, row)| {
                    result_row(index, index == selected, row, i18n, theme, activate.clone())
                })),
        )
        .child(status_bar(
            browser.map_or_else(
                || count.to_string(),
                |b| {
                    if b.copied {
                        i18n.text(Message::ClipboardCopied).into()
                    } else {
                        format!("{} · {count}", i18n.git_list(b.list))
                    }
                },
            ),
            kbd_hint(
                browser.map_or(i18n.text(Message::ActionHint), |b| b.hint(i18n)),
                theme,
            ),
            theme,
        ))
        .into_any_element()
}

pub fn render(
    input: &Entity<InputState>,
    scroll: &ScrollHandle,
    launcher: &LauncherPlugin,
    results: Vec<SearchResult>,
    selected: usize,
    status: Option<String>,
    i18n: &I18n,
    theme: &AppTheme,
    on_activate: ActivateHandler,
) -> AnyElement {
    let recent_items: Vec<_> = results
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, result)| result.kind == ResultKind::RecentApplication)
        .collect();
    let recent_cards: Vec<_> = recent_items
        .iter()
        .map(|(index, result)| {
            recent_card(
                *index,
                *index == selected,
                result.clone(),
                i18n,
                theme,
                on_activate.clone(),
            )
            .into_any_element()
        })
        .collect();
    let rows: Vec<_> = results
        .iter()
        .cloned()
        .enumerate()
        .filter(|(_, result)| result.kind != ResultKind::RecentApplication)
        .map(|(index, mut result)| {
            if let CommandAction::Project(path) | CommandAction::GitWorkspace(path) = &result.action
            {
                let projects = &launcher.projects;
                let mut title = i18n.result_title(&result.title);
                if projects.favorite(path) {
                    title.insert_str(0, "★  ");
                } else if projects.recent(path) {
                    title.insert_str(0, "◷  ");
                }
                if let Some((repo, git)) = &projects.git
                    && repo == path
                {
                    title.push_str("   ·   ");
                    title.push_str(&i18n.git_summary(git));
                }
                result.title = crate::plugin::protocol::ResultTitle::Instant(title);
            }
            result_row(
                index,
                index == selected,
                result,
                i18n,
                theme,
                on_activate.clone(),
            )
        })
        .collect();

    let searching = launcher
        .files
        .as_ref()
        .is_some_and(|search| search.pending());
    let status_left = status.unwrap_or_else(|| match &launcher.files {
        Some(_) if searching => i18n.text(Message::FileSearching).into(),
        Some(search) if search.partial => i18n.text(Message::FilePartial).into(),
        Some(_) => results.len().to_string(),
        None => i18n.result_summary(results.len(), launcher.app_count()),
    });

    page_root(theme)
        .child(search_header(input, theme, true))
        .child(divider(theme))
        .child(
            result_list(scroll, theme)
                .when(!recent_cards.is_empty(), |this| {
                    this.child(recent_section(
                        recent_cards,
                        i18n.text(Message::RecentApplications),
                        theme,
                    ))
                })
                .when(rows.is_empty() && recent_items.is_empty(), |this| {
                    this.child(empty_state(
                        Glyph::Search,
                        i18n.text(if searching {
                            Message::FileSearching
                        } else {
                            Message::EmptyResults
                        }),
                        theme,
                    ))
                })
                .children(rows),
        )
        .child(status_bar(
            status_left,
            kbd_hint(
                i18n.text(if launcher.files.is_some() {
                    Message::FileHint
                } else {
                    Message::KeyboardHint
                }),
                theme,
            ),
            theme,
        ))
        .into_any_element()
}

fn search_header(input: &Entity<InputState>, theme: &AppTheme, padded: bool) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    div()
        .w_full()
        .when(padded, |this| this.pt(theme.metrics.header_top))
        .pb(spacing.xs)
        .px(spacing.lg)
        .child(
            div()
                .h(theme.metrics.search_height)
                .flex()
                .items_center()
                .gap(spacing.md)
                .px(spacing.xs)
                .child(glyph(
                    Glyph::Search,
                    theme.metrics.search_icon,
                    colors.muted_foreground.opacity(0.85),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(18.))
                        .child(Input::new(input).appearance(false).w_full().bordered(false)),
                ),
        )
}

fn result_row(
    index: usize,
    selected: bool,
    result: SearchResult,
    i18n: &I18n,
    theme: &AppTheme,
    on_activate: ActivateHandler,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let typography = &theme.semantic.typography;
    let icon = result_icon(&result, selected, theme);
    let title = i18n.result_title(&result.title);
    let detail = i18n.result_detail(&result.detail);
    let kind = i18n.result_kind(result.kind);
    let compact = matches!(
        result.kind,
        ResultKind::Application | ResultKind::Suggestion
    );
    let action = result.action;

    let mut text = div()
        .flex_1()
        .min_w(px(0.))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(px(1.))
        .child(
            div()
                .w_full()
                .text_size(typography.sm.size)
                .line_height(typography.sm.line_height)
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .child(ellipsis_text(title)),
        );
    if !compact {
        text = text.child(
            div()
                .w_full()
                .text_size(px(11.))
                .line_height(typography.xs.line_height)
                .text_color(if selected {
                    theme.materials.selection_foreground.opacity(0.82)
                } else {
                    colors.muted_foreground
                })
                .child(ellipsis_text(detail)),
        );
    }

    let mut row = list_row(format!("launcher-result-{index}"), selected, theme)
        .on_click(move |_, window, cx| on_activate(action.clone(), window, cx))
        .child(
            div()
                .size(theme.metrics.result_icon_box)
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon),
        )
        .child(text);

    if result.kind != ResultKind::Application {
        row = row.child(badge(kind, selected, theme));
    }
    if selected {
        row = row.child(
            div()
                .px(px(5.))
                .py(px(1.))
                .rounded(px(4.))
                .bg(theme.materials.selection_foreground.opacity(0.18))
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.materials.selection_foreground)
                .child("↵"),
        );
    }

    row
}

fn recent_section(
    cards: Vec<AnyElement>,
    title: &'static str,
    theme: &AppTheme,
) -> impl IntoElement {
    let spacing = theme.semantic.spacing;
    div()
        .w_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(spacing.xs)
        .pb(spacing.md)
        .mb(spacing.xs)
        .border_b_1()
        .border_color(theme.materials.divider)
        .child(section_heading(title, theme))
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap(spacing.xs)
                .px(spacing.xs)
                .children(cards),
        )
}

fn recent_card(
    index: usize,
    selected: bool,
    result: SearchResult,
    i18n: &I18n,
    theme: &AppTheme,
    on_activate: ActivateHandler,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let selected_background = theme.materials.selection;
    let selected_foreground = theme.materials.selection_foreground;
    let hover_background = theme.materials.hover;
    let icon = result_icon(&result, selected, theme);
    let title = i18n.result_title(&result.title);
    let action = result.action;

    div()
        .id(format!("launcher-recent-{index}"))
        .w(theme.metrics.recent_application_tile_width)
        .h(theme.metrics.recent_application_tile_height)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .px(spacing.xs)
        .rounded(px(8.))
        .cursor_pointer()
        .bg(if selected {
            selected_background
        } else {
            transparent_black()
        })
        .text_color(if selected {
            selected_foreground
        } else {
            colors.foreground
        })
        .hover(move |this| {
            this.bg(if selected {
                selected_background
            } else {
                hover_background
            })
        })
        .on_click(move |_, window, cx| on_activate(action.clone(), window, cx))
        .child(icon)
        .child(
            div()
                .w_full()
                .text_center()
                .text_size(px(11.))
                .line_height(typography.xs.line_height)
                .font_weight(if selected {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if selected {
                    selected_foreground
                } else {
                    colors.foreground.opacity(0.82)
                })
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(title),
        )
}

fn result_icon(result: &SearchResult, selected: bool, theme: &AppTheme) -> AnyElement {
    let fallback_glyph = match result.kind {
        ResultKind::Application | ResultKind::RecentApplication => Glyph::Application,
        ResultKind::Instant => Glyph::Copy,
        ResultKind::Git => match result.action {
            CommandAction::RevealPath(_) => Glyph::File,
            CommandAction::Project(_) => Glyph::Folder,
            _ => Glyph::Copy,
        },
        ResultKind::Suggestion => Glyph::Clipboard,
        ResultKind::File => Glyph::File,
        ResultKind::Folder | ResultKind::Project => Glyph::Folder,
        ResultKind::Path | ResultKind::QuickAction => Glyph::Folder,
        ResultKind::Plugin => match result.title {
            crate::plugin::protocol::ResultTitle::JsonPlugin => Glyph::Json,
            crate::plugin::protocol::ResultTitle::YamlPlugin => Glyph::Yaml,
            crate::plugin::protocol::ResultTitle::MarkdownPlugin => Glyph::Markdown,
            crate::plugin::protocol::ResultTitle::TranslatePlugin => Glyph::Translate,
            crate::plugin::protocol::ResultTitle::CodecPlugin => Glyph::Codec,
            crate::plugin::protocol::ResultTitle::SettingsPlugin => Glyph::Appearance,
            _ => Glyph::Clipboard,
        },
        ResultKind::Web => Glyph::Web,
    };
    let box_size = theme.metrics.result_icon_box;
    let icon_size = px(15.);
    if let Some(path) = result.icon_path.clone() {
        let image_size = theme.metrics.application_icon;
        let fallback_theme = theme.clone();
        let loading_theme = theme.clone();
        img(path)
            .size(image_size)
            .with_loading(move || {
                tinted_badge(
                    fallback_glyph,
                    box_size,
                    icon_size,
                    selected,
                    &loading_theme,
                )
                .into_any_element()
            })
            .with_fallback(move || {
                tinted_badge(
                    fallback_glyph,
                    box_size,
                    icon_size,
                    selected,
                    &fallback_theme,
                )
                .into_any_element()
            })
            .into_any_element()
    } else {
        tinted_badge(fallback_glyph, box_size, icon_size, selected, theme).into_any_element()
    }
}

fn result_list(scroll: &ScrollHandle, theme: &AppTheme) -> Stateful<Div> {
    let spacing = theme.semantic.spacing;
    div()
        .id("results-scroll")
        .track_scroll(scroll)
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .px(spacing.md)
        .py(spacing.sm)
        .flex()
        .flex_col()
        .gap(px(2.))
}
