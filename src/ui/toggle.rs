//! Native macOS NSSwitch-style pill toggle.

use gpui_kit::{prelude::*, *};

use crate::theme::AppTheme;

/// Native macOS 34x19 pill toggle with elevated circular thumb.
pub fn toggle_switch(
    id: impl Into<ElementId>,
    checked: bool,
    theme: &AppTheme,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let track_bg = if checked {
        theme.materials.selection_accent
    } else {
        theme.materials.toggle_track_off
    };
    let track_hover = if checked {
        theme.materials.selection_accent.opacity(0.88)
    } else {
        theme.materials.toggle_track_off.opacity(0.84)
    };
    let thumb_color = theme.materials.toggle_thumb;

    div()
        .id(id.into())
        .w(px(34.))
        .h(px(19.))
        .p(px(2.))
        .rounded_full()
        .flex()
        .items_center()
        .when(checked, |this| this.justify_end())
        .when(!checked, |this| this.justify_start())
        .bg(track_bg)
        .cursor_pointer()
        .hover(move |this| this.bg(track_hover))
        .on_click(move |_, window, cx| on_toggle(!checked, window, cx))
        .child(
            div()
                .size(px(15.))
                .rounded_full()
                .bg(thumb_color)
                .shadow_sm(),
        )
}
