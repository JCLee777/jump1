//! Codec & JWT / Hash tool page UI.

use gpui_kit::{
    component::input::{InputEvent, Textarea, TextareaState},
    prelude::*,
    *,
};

use crate::{
    i18n::{I18n, Locale, Message},
    icon::Glyph,
    plugin::{PluginEvent, PluginEventHandler},
    theme::AppTheme,
    ui::{
        button::{ButtonVariant, button, segmented_group, segmented_item},
        list::{badge, empty_state},
        shell::{
            StatusTone, back_button, divider, header_bar, header_title, kbd_hint, page_root,
            status_bar, status_dot,
        },
        surface::{card, card_header},
    },
};

use super::engine::{
    CodecDirection, CodecError, CodecMode, DecodedJwt, JwtExpiration, base64_decode_utf8,
    base64_encode, compute_hashes, decode_jwt, detect_mode, url_decode, url_encode,
};

#[derive(Clone, Copy, Eq, PartialEq)]
enum PageNotice {
    Copied,
}

pub struct CodecPage {
    source: Entity<TextareaState>,
    mode: CodecMode,
    direction: CodecDirection,
    hash_uppercase: bool,
    notice: Option<PageNotice>,
    locale: Locale,
    on_event: PluginEventHandler,
    _source_subscription: Subscription,
    _escape_subscription: Subscription,
}

impl CodecPage {
    pub fn new(
        locale: Locale,
        on_event: PluginEventHandler,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let source = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(I18n::new(locale).text(Message::CodecInputPlaceholder))
                .auto_grow(5, 10)
        });
        let source_subscription = cx.subscribe(&source, |page, _, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            page.notice = None;
            cx.notify();
        });
        let source_focus = source.focus_handle(cx);
        let back_handler = on_event.clone();
        let escape_subscription = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" && source_focus.is_focused(window) {
                back_handler(PluginEvent::Back, window, cx);
                cx.stop_propagation();
            }
        });

        Self {
            source,
            mode: CodecMode::Base64,
            direction: CodecDirection::Encode,
            hash_uppercase: false,
            notice: None,
            locale,
            on_event,
            _source_subscription: source_subscription,
            _escape_subscription: escape_subscription,
        }
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.source.focus_handle(cx)
    }

    #[cfg(test)]
    pub(crate) fn source_text(&self, cx: &App) -> String {
        self.source.read(cx).value().to_string()
    }

    #[cfg(test)]
    pub(crate) fn output_text(&self, cx: &App) -> String {
        self.compute_text_output(&self.source_text(cx))
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn mode_direction(&self) -> (CodecMode, CodecDirection) {
        (self.mode, self.direction)
    }

    pub fn set_locale(&mut self, locale: Locale, window: &mut Window, cx: &mut Context<Self>) {
        self.locale = locale;
        self.source.update(cx, |source, cx| {
            source.set_placeholder(
                I18n::new(locale).text(Message::CodecInputPlaceholder),
                window,
                cx,
            );
        });
        cx.notify();
    }

    /// Populates the input (e.g. from Clipboard) and auto-selects the best matching mode.
    pub fn set_source_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let (mode, direction) = detect_mode(&text);
        self.mode = mode;
        self.direction = direction;
        self.notice = None;
        self.source
            .update(cx, |source, cx| source.set_value(text, window, cx));
        cx.notify();
    }

    fn compute_text_output(&self, input: &str) -> Result<String, CodecError> {
        match (self.mode, self.direction) {
            (CodecMode::Base64, CodecDirection::Encode) => Ok(base64_encode(input.as_bytes())),
            (CodecMode::Base64, CodecDirection::Decode) => base64_decode_utf8(input),
            (CodecMode::Url, CodecDirection::Encode) => Ok(url_encode(input)),
            (CodecMode::Url, CodecDirection::Decode) => url_decode(input),
            _ => Ok(String::new()),
        }
    }

    fn swap_io(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.source.read(cx).value().to_string();
        if current.is_empty() {
            return;
        }
        if let Ok(output) = self.compute_text_output(&current) {
            self.direction = match self.direction {
                CodecDirection::Encode => CodecDirection::Decode,
                CodecDirection::Decode => CodecDirection::Encode,
            };
            self.notice = None;
            self.source
                .update(cx, |source, cx| source.set_value(output, window, cx));
            cx.notify();
        }
    }

    fn copy_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = Some(PageNotice::Copied);
        (self.on_event)(PluginEvent::WriteClipboard(text), window, cx);
        cx.notify();
    }
}

fn error_message(error: CodecError, i18n: &I18n) -> &'static str {
    match error {
        CodecError::InvalidBase64 => i18n.text(Message::CodecInvalidBase64),
        CodecError::InvalidUtf8 => i18n.text(Message::CodecInvalidUtf8),
        CodecError::InvalidUrlEncoding => i18n.text(Message::CodecInvalidUrl),
        CodecError::InvalidJwtFormat | CodecError::InvalidJwtJson => {
            i18n.text(Message::CodecInvalidJwt)
        }
    }
}

fn render_jwt_view(jwt: DecodedJwt, page: Entity<CodecPage>, i18n: &I18n, theme: &AppTheme) -> Div {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let radius = theme.semantic.radius;
    let typography = &theme.semantic.typography;

    let mut chips = div().flex().flex_wrap().items_center().gap(spacing.xs);

    if let Some(alg) = jwt.algorithm {
        chips = chips.child(badge(format!("alg: {alg}"), false, theme));
    }
    if let Some(exp_status) = jwt.expiration {
        let (label, color) = match exp_status {
            JwtExpiration::Valid => (i18n.text(Message::CodecJwtValid), rgb(0x34c759)),
            JwtExpiration::Expired => (i18n.text(Message::CodecJwtExpired), rgb(0xff3b30)),
        };
        chips = chips.child(
            div()
                .px(px(7.))
                .py(px(2.))
                .rounded(radius.sm)
                .bg(color.opacity(0.16))
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(label),
        );
    }
    if let Some(exp) = jwt.expires_at {
        chips = chips.child(badge(format!("exp: {exp}"), false, theme));
    }
    if let Some(iat) = jwt.issued_at {
        chips = chips.child(badge(format!("iat: {iat}"), false, theme));
    }
    if let Some(nbf) = jwt.not_before {
        chips = chips.child(badge(format!("nbf: {nbf}"), false, theme));
    }
    if let Some(iss) = jwt.issuer {
        chips = chips.child(badge(format!("iss: {iss}"), false, theme));
    }
    if let Some(sub) = jwt.subject {
        chips = chips.child(badge(format!("sub: {sub}"), false, theme));
    }

    let copy_label = i18n.text(Message::CodecCopy);
    let header_copy = jwt.header_json.clone();
    let payload_copy = jwt.payload_json.clone();
    let page_for_header = page.clone();
    let page_for_payload = page;

    let section_box = |id: &'static str,
                       title: &'static str,
                       body: String,
                       on_copy: Option<(String, Entity<CodecPage>)>| {
        let header_row = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(colors.muted_foreground)
                    .child(title),
            )
            .when_some(on_copy, |this, (text, entity)| {
                this.child(button(
                    id,
                    copy_label,
                    Some(Glyph::Copy),
                    ButtonVariant::Ghost,
                    false,
                    theme,
                    move |window, cx| {
                        entity.update(cx, |p, cx| p.copy_text(text.clone(), window, cx));
                    },
                ))
            });

        div().flex().flex_col().gap(px(4.)).child(header_row).child(
            div()
                .p(spacing.sm)
                .rounded(radius.sm)
                .bg(theme.materials.input_bg)
                .border_1()
                .border_color(theme.materials.border_subtle)
                .font_family(typography.mono.clone())
                .text_size(typography.xs.size)
                .line_height(typography.sm.line_height)
                .text_color(colors.foreground)
                .child(body),
        )
    };

    div()
        .flex()
        .flex_col()
        .gap(spacing.sm)
        .child(chips)
        .child(section_box(
            "codec-copy-jwt-header",
            i18n.text(Message::CodecJwtHeader),
            jwt.header_json,
            Some((header_copy, page_for_header)),
        ))
        .child(section_box(
            "codec-copy-jwt-payload",
            i18n.text(Message::CodecJwtPayload),
            jwt.payload_json,
            Some((payload_copy, page_for_payload)),
        ))
        .when(!jwt.signature.is_empty(), |this| {
            this.child(section_box(
                "codec-copy-jwt-sig",
                i18n.text(Message::CodecJwtSignature),
                jwt.signature,
                None,
            ))
        })
}

fn render_hash_view(
    input: &str,
    uppercase: bool,
    page: Entity<CodecPage>,
    i18n: &I18n,
    theme: &AppTheme,
) -> Div {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let radius = theme.semantic.radius;
    let typography = &theme.semantic.typography;
    let digest = compute_hashes(input);
    let md5 = if uppercase {
        digest.md5.to_uppercase()
    } else {
        digest.md5
    };
    let sha256 = if uppercase {
        digest.sha256.to_uppercase()
    } else {
        digest.sha256
    };
    let copy_label = i18n.text(Message::CodecCopy);

    let hash_row =
        |id: &'static str, label: &'static str, value: String, entity: Entity<CodecPage>| {
            let to_copy = value.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.muted_foreground)
                                .child(label),
                        )
                        .child(button(
                            id,
                            copy_label,
                            Some(Glyph::Copy),
                            ButtonVariant::Ghost,
                            false,
                            theme,
                            move |window, cx| {
                                entity.update(cx, |p, cx| p.copy_text(to_copy.clone(), window, cx));
                            },
                        )),
                )
                .child(
                    div()
                        .p(spacing.sm)
                        .rounded(radius.sm)
                        .bg(theme.materials.input_bg)
                        .border_1()
                        .border_color(theme.materials.border_subtle)
                        .font_family(typography.mono.clone())
                        .text_size(typography.xs.size)
                        .line_height(typography.sm.line_height)
                        .text_color(colors.foreground)
                        .child(value),
                )
        };

    div()
        .flex()
        .flex_col()
        .gap(spacing.md)
        .child(hash_row(
            "codec-copy-md5",
            "MD5 (128-bit)",
            md5,
            page.clone(),
        ))
        .child(hash_row(
            "codec-copy-sha256",
            "SHA-256 (256-bit)",
            sha256,
            page,
        ))
}

impl Render for CodecPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppTheme::resolve(cx);
        let i18n = I18n::new(self.locale);
        let colors = theme.semantic.colors;
        let spacing = theme.semantic.spacing;
        let typography = &theme.semantic.typography;
        let page = cx.entity();
        let on_back = self.on_event.clone();
        let source = self.source.read(cx).value().to_string();
        let source_chars = source.chars().count();
        let has_input = !source.is_empty();

        let mode_tabs = segmented_group(&theme)
            .child(segmented_item(
                "codec-mode-base64",
                "Base64",
                self.mode == CodecMode::Base64,
                &theme,
                {
                    let page = page.clone();
                    move |_, cx| {
                        page.update(cx, |p, cx| {
                            p.mode = CodecMode::Base64;
                            p.notice = None;
                            cx.notify();
                        });
                    }
                },
            ))
            .child(segmented_item(
                "codec-mode-url",
                "URL",
                self.mode == CodecMode::Url,
                &theme,
                {
                    let page = page.clone();
                    move |_, cx| {
                        page.update(cx, |p, cx| {
                            p.mode = CodecMode::Url;
                            p.notice = None;
                            cx.notify();
                        });
                    }
                },
            ))
            .child(segmented_item(
                "codec-mode-jwt",
                "JWT",
                self.mode == CodecMode::Jwt,
                &theme,
                {
                    let page = page.clone();
                    move |_, cx| {
                        page.update(cx, |p, cx| {
                            p.mode = CodecMode::Jwt;
                            p.notice = None;
                            cx.notify();
                        });
                    }
                },
            ))
            .child(segmented_item(
                "codec-mode-hash",
                "Hash",
                self.mode == CodecMode::Hash,
                &theme,
                {
                    let page = page.clone();
                    move |_, cx| {
                        page.update(cx, |p, cx| {
                            p.mode = CodecMode::Hash;
                            p.notice = None;
                            cx.notify();
                        });
                    }
                },
            ));

        let mut header = header_bar(&theme)
            .child(back_button("codec-back", &theme, move |window, cx| {
                on_back(PluginEvent::Back, window, cx);
            }))
            .child(header_title(i18n.text(Message::CodecName), &theme))
            .child(mode_tabs)
            .child(div().flex_1());

        if matches!(self.mode, CodecMode::Base64 | CodecMode::Url) {
            let dir_toggle = segmented_group(&theme)
                .child(segmented_item(
                    "codec-dir-encode",
                    i18n.text(Message::CodecEncode),
                    self.direction == CodecDirection::Encode,
                    &theme,
                    {
                        let page = page.clone();
                        move |_, cx| {
                            page.update(cx, |p, cx| {
                                p.direction = CodecDirection::Encode;
                                p.notice = None;
                                cx.notify();
                            });
                        }
                    },
                ))
                .child(segmented_item(
                    "codec-dir-decode",
                    i18n.text(Message::CodecDecode),
                    self.direction == CodecDirection::Decode,
                    &theme,
                    {
                        let page = page.clone();
                        move |_, cx| {
                            page.update(cx, |p, cx| {
                                p.direction = CodecDirection::Decode;
                                p.notice = None;
                                cx.notify();
                            });
                        }
                    },
                ));

            header = header.child(dir_toggle).child(button(
                "codec-swap",
                i18n.text(Message::CodecSwap),
                None,
                ButtonVariant::Secondary,
                !has_input,
                &theme,
                {
                    let page = page.clone();
                    move |window, cx| {
                        page.update(cx, |p, cx| p.swap_io(window, cx));
                    }
                },
            ));
        } else if self.mode == CodecMode::Hash {
            let case_toggle = segmented_group(&theme)
                .child(segmented_item(
                    "codec-hash-lower",
                    "abc",
                    !self.hash_uppercase,
                    &theme,
                    {
                        let page = page.clone();
                        move |_, cx| {
                            page.update(cx, |p, cx| {
                                p.hash_uppercase = false;
                                cx.notify();
                            });
                        }
                    },
                ))
                .child(segmented_item(
                    "codec-hash-upper",
                    "ABC",
                    self.hash_uppercase,
                    &theme,
                    {
                        let page = page.clone();
                        move |_, cx| {
                            page.update(cx, |p, cx| {
                                p.hash_uppercase = true;
                                cx.notify();
                            });
                        }
                    },
                ));
            header = header.child(case_toggle);
        }

        // Compute reactive output for the right card.
        let mut status_error: Option<&'static str> = None;
        let mut copyable_output: Option<String> = None;

        let output_body: Stateful<Div> = if !has_input {
            div()
                .id("codec-output-empty")
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .flex()
                .items_center()
                .justify_center()
                .child(empty_state(
                    Glyph::Codec,
                    i18n.text(Message::CodecOutputEmpty),
                    &theme,
                ))
        } else {
            let content = match self.mode {
                CodecMode::Base64 | CodecMode::Url => match self.compute_text_output(&source) {
                    Ok(output) => {
                        copyable_output = Some(output.clone());
                        div()
                            .font_family(typography.mono.clone())
                            .text_size(typography.sm.size)
                            .line_height(typography.sm.line_height)
                            .text_color(colors.foreground)
                            .child(output)
                    }
                    Err(err) => {
                        let msg = error_message(err, &i18n);
                        status_error = Some(msg);
                        div()
                            .text_size(typography.sm.size)
                            .text_color(colors.destructive)
                            .child(msg)
                    }
                },
                CodecMode::Jwt => match decode_jwt(&source) {
                    Ok(jwt) => render_jwt_view(jwt, page.clone(), &i18n, &theme),
                    Err(err) => {
                        let msg = error_message(err, &i18n);
                        status_error = Some(msg);
                        div()
                            .text_size(typography.sm.size)
                            .text_color(colors.destructive)
                            .child(msg)
                    }
                },
                CodecMode::Hash => {
                    render_hash_view(&source, self.hash_uppercase, page.clone(), &i18n, &theme)
                }
            };

            div()
                .id("codec-output-scroll")
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .p(spacing.md)
                .overflow_y_scroll()
                .child(content)
        };

        let status_tone = if status_error.is_some() {
            StatusTone::Error
        } else if self.notice == Some(PageNotice::Copied) {
            StatusTone::Ok
        } else {
            StatusTone::Neutral
        };
        let status_text = if let Some(err) = status_error {
            err
        } else if self.notice == Some(PageNotice::Copied) {
            i18n.text(Message::CodecCopied)
        } else {
            i18n.text(Message::CodecDescription)
        };

        let status_left = div()
            .flex()
            .items_center()
            .gap(spacing.xs)
            .child(status_dot(status_tone, &theme))
            .child(
                div()
                    .text_color(if status_error.is_some() {
                        colors.destructive
                    } else {
                        colors.muted_foreground
                    })
                    .child(status_text),
            );

        let clear_source = self.source.clone();
        let page_for_clear = page.clone();

        page_root(&theme)
            .child(header)
            .child(divider(&theme))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .p(spacing.md)
                    .flex()
                    .gap(spacing.md)
                    .child(
                        card(&theme)
                            .id("codec-source-card")
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                card_header(i18n.text(Message::CodecInputLabel), &theme).child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(spacing.xs)
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(colors.muted_foreground.opacity(0.75))
                                                .child(format!("{source_chars}")),
                                        )
                                        .when(has_input, |this| {
                                            this.child(button(
                                                "codec-clear",
                                                i18n.text(Message::CodecClear),
                                                None,
                                                ButtonVariant::Ghost,
                                                false,
                                                &theme,
                                                move |window, cx| {
                                                    clear_source.update(cx, |src, cx| {
                                                        src.set_value("", window, cx);
                                                    });
                                                    page_for_clear.update(cx, |p, cx| {
                                                        p.notice = None;
                                                        cx.notify();
                                                    });
                                                },
                                            ))
                                        }),
                                ),
                            )
                            .child(
                                div().flex_1().min_h(px(0.)).child(
                                    Textarea::new(&self.source)
                                        .h(relative(1.))
                                        .px(spacing.md)
                                        .py(spacing.sm)
                                        .appearance(false)
                                        .bordered(false),
                                ),
                            ),
                    )
                    .child(
                        card(&theme)
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                card_header(i18n.text(Message::CodecOutputLabel), &theme)
                                    .when_some(copyable_output, |this, text| {
                                        let page = page.clone();
                                        this.child(button(
                                            "codec-copy-output",
                                            i18n.text(Message::CodecCopy),
                                            Some(Glyph::Copy),
                                            ButtonVariant::Ghost,
                                            false,
                                            &theme,
                                            move |window, cx| {
                                                page.update(cx, |p, cx| {
                                                    p.copy_text(text.clone(), window, cx);
                                                });
                                            },
                                        ))
                                    }),
                            )
                            .child(output_body),
                    ),
            )
            .child(status_bar(
                status_left,
                kbd_hint(i18n.text(Message::SettingsKeyboardHint), &theme),
                &theme,
            ))
    }
}
