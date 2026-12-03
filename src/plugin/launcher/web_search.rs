//! Custom prefix-triggered web search engines and their embedded settings panel.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    component::input::{Input, InputState},
    prelude::*,
    *,
};
use serde::{Deserialize, Serialize};

use crate::{
    i18n::{I18n, Locale, Message},
    plugin::{
        protocol::{CommandAction, ResultDetail, ResultKind, ResultTitle, SearchResult},
        storage::PluginStorage,
    },
    theme::AppTheme,
    ui::{
        button::{ButtonVariant, button},
        list::ellipsis_text,
        surface::{card, input_frame},
    },
};

use super::search::percent_encode;

const WEB_SEARCH_FILE: &str = "web-searches.json";

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WebSearchEngine {
    pub id: u64,
    pub prefix: String,
    pub name: String,
    pub url_template: String,
}

impl WebSearchEngine {
    pub fn build_url(&self, keyword: &str) -> String {
        let encoded = percent_encode(keyword);
        if self.url_template.contains("{query}") {
            self.url_template.replace("{query}", &encoded)
        } else {
            format!("{}{}", self.url_template, encoded)
        }
    }
}

pub type SharedWebSearches = Rc<RefCell<Vec<WebSearchEngine>>>;

pub fn default_engines() -> Vec<WebSearchEngine> {
    vec![
        WebSearchEngine {
            id: 1,
            prefix: "gh".to_owned(),
            name: "GitHub".to_owned(),
            url_template: "https://github.com/search?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 2,
            prefix: "mdn".to_owned(),
            name: "MDN".to_owned(),
            url_template: "https://developer.mozilla.org/search?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 3,
            prefix: "npm".to_owned(),
            name: "npm".to_owned(),
            url_template: "https://www.npmjs.com/search?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 4,
            prefix: "cargo".to_owned(),
            name: "crates.io".to_owned(),
            url_template: "https://crates.io/search?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 5,
            prefix: "java".to_owned(),
            name: "Maven Central".to_owned(),
            url_template: "https://central.sonatype.com/search?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 6,
            prefix: "python".to_owned(),
            name: "Python Docs".to_owned(),
            url_template: "https://docs.python.org/3/search.html?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 7,
            prefix: "pypi".to_owned(),
            name: "PyPI".to_owned(),
            url_template: "https://pypi.org/search/?q={query}".to_owned(),
        },
        WebSearchEngine {
            id: 8,
            prefix: "bd".to_owned(),
            name: "百度".to_owned(),
            url_template: "https://www.baidu.com/s?wd={query}".to_owned(),
        },
    ]
}

pub fn load_engines(storage: Option<&PluginStorage>) -> Vec<WebSearchEngine> {
    let Some(text) = storage.and_then(|storage| storage.read_text(WEB_SEARCH_FILE)) else {
        return default_engines();
    };
    serde_json::from_str(&text).unwrap_or_else(|_| default_engines())
}

pub fn save_engines(storage: Option<&PluginStorage>, engines: &[WebSearchEngine]) {
    let Some(storage) = storage else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(engines) {
        let _ = storage.write_text_atomic(WEB_SEARCH_FILE, &json);
    }
}

pub fn match_web_search(query: &str, engines: &[WebSearchEngine]) -> Option<SearchResult> {
    let trimmed = query.trim();
    let (prefix, rest) = trimmed.split_once(char::is_whitespace)?;
    let keyword = rest.trim();
    if prefix.is_empty() || keyword.is_empty() {
        return None;
    }

    let engine = engines
        .iter()
        .find(|engine| engine.prefix.eq_ignore_ascii_case(prefix))?;
    let url = engine.build_url(keyword);
    Some(SearchResult {
        title: ResultTitle::SearchCustomWeb {
            engine: engine.name.clone(),
            query: keyword.to_owned(),
        },
        detail: ResultDetail::Literal(url.clone()),
        kind: ResultKind::Web,
        icon_path: None,
        action: CommandAction::Url(url),
    })
}

pub struct WebSearchSettingsPanel {
    engines: SharedWebSearches,
    storage: Option<PluginStorage>,
    locale: Locale,
    prefix_input: Entity<InputState>,
    name_input: Entity<InputState>,
    url_input: Entity<InputState>,
    error: Option<Message>,
}

impl WebSearchSettingsPanel {
    pub fn new(
        engines: SharedWebSearches,
        storage: Option<PluginStorage>,
        locale: Locale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let i18n = I18n::new(locale);
        let prefix_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.text(Message::WebSearchPrefixPlaceholder))
        });
        let name_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.text(Message::WebSearchNamePlaceholder))
        });
        let url_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.text(Message::WebSearchUrlPlaceholder))
        });
        Self {
            engines,
            storage,
            locale,
            prefix_input,
            name_input,
            url_input,
            error: None,
        }
    }

    pub fn set_locale(&mut self, locale: Locale, window: &mut Window, cx: &mut Context<Self>) {
        self.locale = locale;
        let i18n = I18n::new(locale);
        self.prefix_input.update(cx, |input, cx| {
            input.set_placeholder(i18n.text(Message::WebSearchPrefixPlaceholder), window, cx);
        });
        self.name_input.update(cx, |input, cx| {
            input.set_placeholder(i18n.text(Message::WebSearchNamePlaceholder), window, cx);
        });
        self.url_input.update(cx, |input, cx| {
            input.set_placeholder(i18n.text(Message::WebSearchUrlPlaceholder), window, cx);
        });
        cx.notify();
    }

    fn add_engine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prefix = self
            .prefix_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let name = self.name_input.read(cx).value().trim().to_owned();
        let url_template = self.url_input.read(cx).value().trim().to_owned();

        if prefix.is_empty()
            || prefix.chars().any(char::is_whitespace)
            || name.is_empty()
            || !(url_template.starts_with("https://") || url_template.starts_with("http://"))
        {
            self.error = Some(Message::WebSearchInvalidInput);
            cx.notify();
            return;
        }

        {
            let mut engines = self.engines.borrow_mut();
            if engines
                .iter()
                .any(|engine| engine.prefix.eq_ignore_ascii_case(&prefix))
            {
                self.error = Some(Message::WebSearchDuplicatePrefix);
                cx.notify();
                return;
            }
            let next_id = engines
                .iter()
                .map(|engine| engine.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            engines.push(WebSearchEngine {
                id: next_id,
                prefix,
                name,
                url_template,
            });
            save_engines(self.storage.as_ref(), &engines);
        }

        self.error = None;
        self.prefix_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.name_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.url_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    fn remove_engine(&mut self, id: u64, cx: &mut Context<Self>) {
        {
            let mut engines = self.engines.borrow_mut();
            engines.retain(|engine| engine.id != id);
            save_engines(self.storage.as_ref(), &engines);
        }
        self.error = None;
        cx.notify();
    }
}

impl Render for WebSearchSettingsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppTheme::resolve(cx);
        let i18n = I18n::new(self.locale);
        let colors = theme.semantic.colors;
        let spacing = theme.semantic.spacing;
        let typography = &theme.semantic.typography;
        let panel = cx.entity();
        let engines = self.engines.borrow().clone();
        let total = engines.len();

        let add_panel = panel.clone();

        card(&theme)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(spacing.md)
                    .py(spacing.sm)
                    .border_b_1()
                    .border_color(theme.materials.divider)
                    .flex()
                    .flex_col()
                    .gap(spacing.xxs)
                    .child(
                        div()
                            .text_size(typography.sm.size)
                            .line_height(typography.sm.line_height)
                            .font_weight(FontWeight::MEDIUM)
                            .child(i18n.text(Message::WebSearchTitle)),
                    )
                    .child(
                        div()
                            .text_size(typography.xs.size)
                            .line_height(typography.xs.line_height)
                            .text_color(colors.muted_foreground)
                            .child(i18n.text(Message::WebSearchDescription)),
                    ),
            )
            .children(engines.into_iter().enumerate().map(|(index, engine)| {
                let remove_panel = panel.clone();
                let id = engine.id;
                let is_last = index + 1 == total;
                div()
                    .w_full()
                    .min_h(px(44.))
                    .px(spacing.md)
                    .py(spacing.xs)
                    .flex()
                    .items_center()
                    .gap(spacing.sm)
                    .when(!is_last, |this| {
                        this.border_b_1().border_color(theme.materials.divider)
                    })
                    .child(
                        div()
                            .w(px(56.))
                            .h(px(24.))
                            .px(px(6.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(5.))
                            .bg(theme.materials.control)
                            .font_family(typography.mono.clone())
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors.foreground)
                            .child(engine.prefix),
                    )
                    .child(
                        div()
                            .w(px(88.))
                            .flex_shrink_0()
                            .text_size(px(13.))
                            .line_height(typography.sm.line_height)
                            .font_weight(FontWeight::MEDIUM)
                            .child(ellipsis_text(engine.name)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(12.))
                            .line_height(typography.xs.line_height)
                            .text_color(colors.muted_foreground)
                            .child(ellipsis_text(engine.url_template)),
                    )
                    .child(
                        div()
                            .id(format!("web-search-remove-{id}"))
                            .size(theme.metrics.toolbar_button_height)
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_color(colors.muted_foreground)
                            .hover(move |this| {
                                this.bg(theme.materials.danger_soft)
                                    .text_color(colors.destructive)
                            })
                            .on_click(move |_, _, cx| {
                                remove_panel.update(cx, |panel, cx| panel.remove_engine(id, cx));
                            })
                            .child("×"),
                    )
            }))
            .child(
                div()
                    .px(spacing.md)
                    .py(spacing.sm)
                    .border_t_1()
                    .border_color(theme.materials.divider)
                    .flex()
                    .flex_col()
                    .gap(spacing.xs)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(spacing.xs)
                            .child(
                                input_frame(false, &theme)
                                    .w(px(74.))
                                    .h(theme.metrics.control_height)
                                    .px(spacing.xs)
                                    .flex()
                                    .items_center()
                                    .child(
                                        Input::new(&self.prefix_input)
                                            .appearance(false)
                                            .w_full()
                                            .bordered(false),
                                    ),
                            )
                            .child(
                                input_frame(false, &theme)
                                    .w(px(108.))
                                    .h(theme.metrics.control_height)
                                    .px(spacing.xs)
                                    .flex()
                                    .items_center()
                                    .child(
                                        Input::new(&self.name_input)
                                            .appearance(false)
                                            .w_full()
                                            .bordered(false),
                                    ),
                            )
                            .child(
                                input_frame(false, &theme)
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h(theme.metrics.control_height)
                                    .px(spacing.xs)
                                    .flex()
                                    .items_center()
                                    .child(
                                        Input::new(&self.url_input)
                                            .appearance(false)
                                            .w_full()
                                            .bordered(false),
                                    ),
                            )
                            .child(button(
                                "web-search-add",
                                i18n.text(Message::WebSearchAdd),
                                None,
                                ButtonVariant::Primary,
                                false,
                                &theme,
                                move |window, cx| {
                                    add_panel.update(cx, |panel, cx| panel.add_engine(window, cx));
                                },
                            )),
                    )
                    .when_some(self.error, |this, error| {
                        this.child(
                            div()
                                .text_size(typography.xs.size)
                                .text_color(colors.destructive)
                                .child(i18n.text(error)),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{default_engines, match_web_search};
    use crate::plugin::protocol::{CommandAction, ResultTitle};

    #[test]
    fn matches_prefix_case_insensitively() {
        let engines = default_engines();
        let result = match_web_search("GH gpui kit", &engines).expect("should match GitHub");
        assert!(matches!(
            result.title,
            ResultTitle::SearchCustomWeb { ref engine, ref query }
                if engine == "GitHub" && query == "gpui kit"
        ));
        assert!(matches!(
            result.action,
            CommandAction::Url(ref url) if url == "https://github.com/search?q=gpui%20kit"
        ));
    }

    #[test]
    fn requires_keyword_after_prefix() {
        let engines = default_engines();
        assert!(match_web_search("gh", &engines).is_none());
        assert!(match_web_search("gh   ", &engines).is_none());
        assert!(match_web_search("unknown foo", &engines).is_none());
    }
}
