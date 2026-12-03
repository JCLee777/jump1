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

/// Single-line text element that measures actual shaped width (including CJK fallback fonts)
/// and truncates with `…` accurately when overflowing its container.
pub fn ellipsis_text(text: impl Into<SharedString>) -> EllipsisText {
    EllipsisText { text: text.into() }
}

pub struct EllipsisText {
    text: SharedString,
}

impl IntoElement for EllipsisText {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for EllipsisText {
    type RequestLayoutState = Pixels;
    type PrepaintState = Option<(ShapedLine, Pixels)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let line_height = text_style.line_height_in_pixels(window.rem_size());
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = line_height.into();
        style.min_size.width = px(0.).into();
        (window.request_layout(style, [], cx), line_height)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        line_height: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        if self.text.is_empty() || bounds.size.width <= px(0.) {
            return None;
        }
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let make_run = |len: usize| {
            [TextRun {
                len,
                font: text_style.font(),
                color: text_style.color,
                background_color: text_style.background_color,
                underline: text_style.underline,
                strikethrough: text_style.strikethrough,
            }]
        };

        let text_system = window.text_system();
        let full_runs = make_run(self.text.len());
        let full_line = text_system.shape_line(self.text.clone(), font_size, &full_runs, None);
        if full_line.width <= bounds.size.width {
            return Some((full_line, *line_height));
        }

        let char_offsets: Vec<usize> = self.text.char_indices().map(|(i, _)| i).collect();
        let mut lo = 0usize;
        let mut hi = char_offsets.len();
        let mut best: Option<ShapedLine> = None;

        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let byte_end = if mid == char_offsets.len() {
                self.text.len()
            } else {
                char_offsets[mid]
            };
            let prefix = self.text[..byte_end].trim_end();
            let candidate: SharedString = format!("{prefix}…").into();
            let runs = make_run(candidate.len());
            let shaped = text_system.shape_line(candidate, font_size, &runs, None);
            if shaped.width <= bounds.size.width {
                best = Some(shaped);
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }

        let final_line = best.unwrap_or_else(|| {
            let fallback: SharedString = "…".into();
            let runs = make_run(fallback.len());
            text_system.shape_line(fallback, font_size, &runs, None)
        });
        Some((final_line, *line_height))
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some((shaped, line_height)) = prepaint {
            let _ = shaped.paint(
                bounds.origin,
                *line_height,
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}
