//! Native macOS Grouped Inset cards, input frames, and sheet modals.

use gpui_kit::{prelude::*, *};

use crate::theme::AppTheme;

/// Native macOS System Settings Grouped Inset card (10px radius, clean surface, hairline border).
pub fn card(theme: &AppTheme) -> Div {
    div()
        .w_full()
        .rounded(px(10.))
        .border_1()
        .border_color(theme.materials.border_subtle)
        .bg(theme.materials.surface)
}

/// Compact header strip mounted inside the top of a card.
pub fn card_header(title: impl Into<SharedString>, theme: &AppTheme) -> Div {
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    div()
        .w_full()
        .h(px(34.))
        .px(spacing.md)
        .flex()
        .items_center()
        .justify_between()
        .gap(spacing.sm)
        .border_b_1()
        .border_color(theme.materials.divider)
        .child(
            div()
                .text_size(px(12.))
                .line_height(typography.xs.line_height)
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.semantic.colors.muted_foreground)
                .child(title.into()),
        )
}

/// Styled macOS text input frame with optional System Accent focus border.
pub fn input_frame(focused: bool, theme: &AppTheme) -> Div {
    div()
        .rounded(px(6.))
        .border_1()
        .border_color(if focused {
            theme.materials.selection_accent
        } else {
            theme.materials.border_subtle
        })
        .bg(theme.materials.input_bg)
}

/// Centered macOS sheet-style modal dialog.
pub fn modal(
    backdrop_id: impl Into<ElementId>,
    dialog_id: impl Into<ElementId>,
    focus_handle: &FocusHandle,
    theme: &AppTheme,
    content: Div,
) -> Stateful<Div> {
    div()
        .id(backdrop_id.into())
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.materials.overlay_backdrop)
        .occlude()
        .on_click(|_, _, _| {})
        .child(
            div()
                .id(dialog_id.into())
                .w(theme.metrics.modal_width)
                .track_focus(focus_handle)
                .flex()
                .flex_col()
                .gap(theme.semantic.spacing.md)
                .p(theme.semantic.spacing.lg)
                .rounded(px(12.))
                .border_1()
                .border_color(theme.materials.border_highlight)
                .bg(theme.materials.elevated)
                .shadow_lg()
                .on_click(|_, _, _| {})
                .child(content),
        )
}
