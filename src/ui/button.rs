//! Native macOS Push Buttons, toolbar icon buttons, and NSSegmentedControl.

use gpui_kit::{prelude::*, *};

use crate::{
    icon::{Glyph, glyph},
    theme::AppTheme,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Active,
    DangerGhost,
}

/// macOS-style interactive button with crisp 6px radius and native depth.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: Option<Glyph>,
    variant: ButtonVariant,
    disabled: bool,
    theme: &AppTheme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let colors = theme.semantic.colors;
    let typography = &theme.semantic.typography;
    let accent = theme.materials.selection_accent;
    let accent_fg = theme.materials.selection_foreground;

    let (bg, border, text_color, icon_color, hover_bg) = match variant {
        ButtonVariant::Primary => (accent, accent, accent_fg, accent_fg, accent.opacity(0.88)),
        ButtonVariant::Secondary => (
            theme.materials.button_secondary_bg,
            theme.materials.button_secondary_border,
            colors.foreground,
            colors.muted_foreground,
            theme.materials.hover,
        ),
        ButtonVariant::Ghost => (
            transparent_black(),
            transparent_black(),
            colors.foreground.opacity(0.82),
            colors.muted_foreground,
            theme.materials.hover,
        ),
        ButtonVariant::Active => (accent, accent, accent_fg, accent_fg, accent.opacity(0.88)),
        ButtonVariant::DangerGhost => (
            transparent_black(),
            transparent_black(),
            colors.muted_foreground,
            colors.muted_foreground,
            theme.materials.danger_soft,
        ),
    };

    let hover_text = match variant {
        ButtonVariant::Ghost => Some(colors.foreground),
        ButtonVariant::DangerGhost => Some(colors.destructive),
        _ => None,
    };

    div()
        .id(id.into())
        .test_support()
        .h(theme.metrics.toolbar_button_height)
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .rounded(px(6.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .when(
            matches!(
                variant,
                ButtonVariant::Primary | ButtonVariant::Secondary | ButtonVariant::Active
            ),
            |this| this.shadow_xs(),
        )
        .text_size(px(12.))
        .line_height(typography.xs.line_height)
        .font_weight(
            if matches!(variant, ButtonVariant::Primary | ButtonVariant::Active) {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            },
        )
        .text_color(text_color)
        .when(disabled, |this| this.opacity(0.4))
        .when(!disabled, |this| {
            this.cursor_pointer()
                .hover(move |this| {
                    let this = this.bg(hover_bg);
                    if let Some(color) = hover_text {
                        this.text_color(color)
                    } else {
                        this
                    }
                })
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .when_some(icon, |this, icon| {
            this.child(glyph(icon, theme.metrics.icon_sm, icon_color))
        })
        .child(label.into())
        .into_any_element()
}

struct UiTooltip {
    label: SharedString,
}

impl Render for UiTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppTheme::resolve(cx);
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .border_1()
            .border_color(theme.materials.border_subtle)
            .bg(theme.materials.elevated)
            .shadow_md()
            .font_family(theme.semantic.typography.sans.clone())
            .text_size(px(11.))
            .line_height(theme.semantic.typography.xs.line_height)
            .text_color(theme.semantic.colors.foreground)
            .child(self.label.clone())
    }
}

/// Square icon-only macOS toolbar button with optional hover tooltip.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: Glyph,
    tooltip: Option<&'static str>,
    variant: ButtonVariant,
    disabled: bool,
    theme: &AppTheme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let colors = theme.semantic.colors;
    let accent = theme.materials.selection_accent;
    let accent_fg = theme.materials.selection_foreground;

    let (bg, border, icon_color, hover_bg) = match variant {
        ButtonVariant::Primary => (accent, accent, accent_fg, accent.opacity(0.88)),
        ButtonVariant::Secondary => (
            theme.materials.button_secondary_bg,
            theme.materials.button_secondary_border,
            colors.foreground,
            theme.materials.hover,
        ),
        ButtonVariant::Ghost => (
            transparent_black(),
            transparent_black(),
            colors.muted_foreground,
            theme.materials.hover,
        ),
        ButtonVariant::Active => (accent, accent, accent_fg, accent.opacity(0.88)),
        ButtonVariant::DangerGhost => (
            transparent_black(),
            transparent_black(),
            colors.muted_foreground,
            theme.materials.danger_soft,
        ),
    };

    div()
        .id(id.into())
        .test_support()
        .size(theme.metrics.toolbar_button_height)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .border_1()
        .border_color(border)
        .bg(bg)
        .when(
            matches!(
                variant,
                ButtonVariant::Primary | ButtonVariant::Secondary | ButtonVariant::Active
            ),
            |this| this.shadow_xs(),
        )
        .when(disabled, |this| this.opacity(0.36))
        .when(!disabled, |this| {
            this.cursor_pointer()
                .hover(move |this| this.bg(hover_bg))
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .when_some(tooltip, |this, label| {
            this.tooltip(move |_, cx| {
                cx.new(|_| UiTooltip {
                    label: label.into(),
                })
                .into()
            })
        })
        .child(glyph(icon, theme.metrics.icon_sm, icon_color))
        .into_any_element()
}

/// Native macOS NSSegmentedControl track.
pub fn segmented_group(theme: &AppTheme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(px(7.))
        .bg(theme.materials.control)
}

/// Native macOS NSSegmentedControl option thumb.
pub fn segmented_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &AppTheme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let colors = theme.semantic.colors;
    let typography = &theme.semantic.typography;
    let selected_bg = theme.materials.selection_accent;
    let selected_fg = theme.materials.selection_foreground;
    let hover_bg = theme.materials.hover;

    div()
        .id(id.into())
        .test_support()
        .h(px(22.))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(5.))
        .cursor_pointer()
        .text_size(px(12.))
        .line_height(typography.xs.line_height)
        .font_weight(if selected {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .bg(if selected {
            selected_bg
        } else {
            transparent_black()
        })
        .text_color(if selected {
            selected_fg
        } else {
            colors.muted_foreground
        })
        .when(selected, |this| this.shadow_xs())
        .hover(move |this| {
            if selected {
                this.bg(selected_bg.opacity(0.90))
            } else {
                this.bg(hover_bg).text_color(colors.foreground)
            }
        })
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(label.into())
        .into_any_element()
}
