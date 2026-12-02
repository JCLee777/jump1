//! Native macOS Spotlight-style list rows, source-list headings, quiet tags, and empty states.

use gpui_kit::{prelude::*, *};

use crate::{
    icon::{Glyph, glyph},
    theme::AppTheme,
};

/// macOS Source List section heading.
pub fn section_heading(title: impl Into<SharedString>, theme: &AppTheme) -> Div {
    let typography = &theme.semantic.typography;
    div()
        .px(px(10.))
        .py(px(3.))
        .text_size(px(11.))
        .line_height(typography.xs.line_height)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.semantic.colors.muted_foreground.opacity(0.75))
        .child(title.into())
}

/// Centered empty-state display.
pub fn empty_state(icon: Glyph, message: impl Into<SharedString>, theme: &AppTheme) -> Div {
    let typography = &theme.semantic.typography;
    div()
        .w_full()
        .py(px(48.))
        .px(theme.semantic.spacing.xl)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme.semantic.spacing.sm)
        .child(glyph(
            icon,
            px(24.),
            theme.semantic.colors.muted_foreground.opacity(0.35),
        ))
        .child(
            div()
                .text_size(px(13.))
                .line_height(typography.sm.line_height)
                .text_color(theme.semantic.colors.muted_foreground)
                .child(message.into()),
        )
}

/// Quiet metadata tag that adapts cleanly to Apple solid selection rows.
pub fn badge(label: impl Into<SharedString>, on_selection: bool, theme: &AppTheme) -> Div {
    let typography = &theme.semantic.typography;
    div()
        .px(px(6.))
        .py(px(2.))
        .rounded(px(5.))
        .bg(if on_selection {
            theme.materials.selection_foreground.opacity(0.18)
        } else {
            transparent_black()
        })
        .text_size(px(11.))
        .line_height(typography.xs.line_height)
        .font_weight(if on_selection {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(if on_selection {
            theme.materials.selection_foreground
        } else {
            theme.semantic.colors.muted_foreground.opacity(0.75)
        })
        .child(label.into())
}

/// Native macOS Spotlight/Finder list row: transparent at rest, solid Apple System Accent
/// rounded highlight with crisp white text when selected.
pub fn list_row(id: impl Into<ElementId>, selected: bool, theme: &AppTheme) -> Stateful<Div> {
    let spacing = theme.semantic.spacing;
    let selected_bg = theme.materials.selection;
    let selected_fg = theme.materials.selection_foreground;
    let hover_bg = theme.materials.hover;

    div()
        .id(id.into())
        .w_full()
        .h(theme.metrics.result_row_height)
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(spacing.sm)
        .rounded(px(7.))
        .px(px(10.))
        .cursor_pointer()
        .bg(if selected {
            selected_bg
        } else {
            transparent_black()
        })
        .text_color(if selected {
            selected_fg
        } else {
            theme.semantic.colors.foreground
        })
        .hover(move |this| this.bg(if selected { selected_bg } else { hover_bg }))
}
