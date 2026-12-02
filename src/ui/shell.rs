//! Clean page shell, header bar, hairline dividers, status dot, and smart physical kbd pills.

use gpui_kit::{prelude::*, *};

use crate::{
    icon::{Glyph, glyph},
    theme::AppTheme,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatusTone {
    Neutral,
    Ok,
    Error,
    Accent,
}

/// Full-size translucent window surface with standard typography.
pub fn page_root(theme: &AppTheme) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .font_family(theme.semantic.typography.sans.clone())
        .bg(theme.materials.window)
        .text_color(theme.semantic.colors.foreground)
}

/// Subtle 1px horizontal hairline divider.
pub fn divider(theme: &AppTheme) -> Div {
    div()
        .w_full()
        .h(theme.metrics.divider)
        .bg(theme.materials.divider)
}

/// Subtle 1px vertical hairline divider.
pub fn vertical_divider(theme: &AppTheme) -> Div {
    div()
        .w(theme.metrics.divider)
        .h_full()
        .bg(theme.materials.divider)
}

/// Small vertical separator between toolbar action groups.
pub fn toolbar_separator(theme: &AppTheme) -> Div {
    div()
        .w(theme.metrics.divider)
        .h(px(14.))
        .mx(px(2.))
        .bg(theme.materials.divider)
}

/// Minimal ghost back button used in sub-page headers.
pub fn back_button(
    id: impl Into<ElementId>,
    theme: &AppTheme,
    on_back: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hover_bg = theme.materials.hover;
    let icon_color = theme.semantic.colors.muted_foreground;
    div()
        .id(id.into())
        .size(theme.metrics.toolbar_button_height)
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.semantic.radius.md)
        .cursor_pointer()
        .hover(move |this| this.bg(hover_bg))
        .on_click(move |_, window, cx| on_back(window, cx))
        .child(glyph(Glyph::ArrowLeft, theme.metrics.icon_md, icon_color))
}

/// Single-row page header container with comfortable breathing room.
pub fn header_bar(theme: &AppTheme) -> Div {
    let spacing = theme.semantic.spacing;
    div()
        .w_full()
        .min_h(theme.metrics.header_height)
        .pt(theme.metrics.header_top)
        .pb(theme.metrics.header_bottom)
        .px(spacing.lg)
        .flex()
        .items_center()
        .gap(spacing.sm)
}

/// Standard page title label inside `header_bar`.
pub fn header_title(title: impl Into<SharedString>, theme: &AppTheme) -> Div {
    let typography = &theme.semantic.typography;
    div()
        .text_size(typography.sm.size)
        .line_height(typography.sm.line_height)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.semantic.colors.foreground)
        .child(title.into())
}

/// Small 6px semantic indicator dot used only when reporting validation/process status.
pub fn status_dot(tone: StatusTone, theme: &AppTheme) -> Div {
    let color = match tone {
        StatusTone::Neutral => theme.semantic.colors.muted_foreground.opacity(0.45),
        StatusTone::Ok => theme.materials.status_ok,
        StatusTone::Error => theme.semantic.colors.destructive,
        StatusTone::Accent => theme.semantic.colors.accent,
    };
    div().size(px(6.)).flex_shrink_0().rounded_full().bg(color)
}

/// Transparent bottom status bar separated only by a hairline divider.
pub fn status_bar(left: impl IntoElement, right: impl IntoElement, theme: &AppTheme) -> Div {
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    div()
        .h(theme.metrics.status_bar_height)
        .px(spacing.lg)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.md)
        .border_t_1()
        .border_color(theme.materials.divider)
        .text_size(typography.xs.size)
        .line_height(typography.xs.line_height)
        .text_color(theme.semantic.colors.muted_foreground)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .items_center()
                .gap(spacing.xs)
                .child(left),
        )
        .child(div().flex_shrink_0().child(right))
}

/// Single physical keycap pill (e.g. `↵`, `Esc`, `⌘K`).
pub fn kbd(key: impl Into<SharedString>, theme: &AppTheme) -> Div {
    let typography = &theme.semantic.typography;
    div()
        .min_w(px(19.))
        .h(px(19.))
        .px(px(5.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(theme.materials.kbd_border)
        .bg(theme.materials.kbd_bg)
        .text_size(px(11.))
        .line_height(typography.xs.line_height)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.semantic.colors.muted_foreground)
        .child(key.into())
}

fn is_key_token(token: &str) -> bool {
    matches!(
        token,
        "↑" | "↓"
            | "←"
            | "→"
            | "↑↓"
            | "↵"
            | "Esc"
            | "Tab"
            | "Enter"
            | "Space"
            | "Shift"
            | "Ctrl"
            | "Alt"
            | "Cmd"
            | "⌘"
            | "⌥"
            | "⌃"
            | "⇧"
    ) || token.contains('+')
        || (token.is_ascii()
            && token.len() <= 8
            && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '+'))
}

/// Renders a dot-separated hint string as clean `[keycap] action` pairs,
/// keeping multi-key arrow groups together and leaving plain text unboxed.
pub fn kbd_hint(raw: &str, theme: &AppTheme) -> Div {
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let segments: Vec<&str> = raw
        .split('·')
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .collect();

    if segments.is_empty() {
        return div();
    }

    let mut row = div().flex().items_center().gap(spacing.md);
    for segment in segments {
        let tokens: Vec<&str> = segment.split_whitespace().collect();
        let key_count = tokens
            .iter()
            .take_while(|token| is_key_token(token))
            .count();

        if key_count > 0 && key_count < tokens.len() {
            let mut key_group = div().flex().items_center().gap(px(2.));
            for key_token in &tokens[..key_count] {
                key_group = key_group.child(kbd((*key_token).to_owned(), theme));
            }
            let label = tokens[key_count..].join(" ");
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(key_group)
                    .child(
                        div()
                            .text_size(typography.xs.size)
                            .text_color(theme.semantic.colors.muted_foreground)
                            .child(label),
                    ),
            );
        } else if key_count == tokens.len() && key_count > 0 {
            let mut key_group = div().flex().items_center().gap(px(2.));
            for key_token in tokens {
                key_group = key_group.child(kbd(key_token.to_owned(), theme));
            }
            row = row.child(key_group);
        } else {
            row = row.child(
                div()
                    .text_size(typography.xs.size)
                    .text_color(theme.semantic.colors.muted_foreground.opacity(0.8))
                    .child(segment.to_owned()),
            );
        }
    }
    row
}
