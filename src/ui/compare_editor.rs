//! Seamless Zed-style dual-pane code editor & diff workbench shared by JSON and YAML plugins.

use gpui_kit::{
    component::input::{Editor, EditorState},
    prelude::*,
    *,
};

use crate::{
    icon::Glyph,
    theme::AppTheme,
    ui::{
        button::{ButtonVariant, icon_button},
        shell::{
            StatusTone, back_button, divider, header_bar, header_title, kbd_hint, page_root,
            status_bar, status_dot, toolbar_separator, vertical_divider,
        },
    },
};

pub struct CompareEditorProps<'a> {
    pub back_id: &'static str,
    pub title: &'static str,
    pub left_label: &'static str,
    pub right_label: &'static str,
    pub compare_mode: bool,
    pub diff_count: usize,
    pub active_diff: Option<usize>,
    pub prev_diff_id: &'static str,
    pub next_diff_id: &'static str,
    pub status_message: String,
    pub status_tone: StatusTone,
    pub hint_text: &'static str,
    pub left_editor: &'a Entity<EditorState>,
    pub right_editor: &'a Entity<EditorState>,
    pub left_editor_id: &'static str,
    pub right_editor_id: &'static str,
}

pub fn render_compare_editor(
    props: CompareEditorProps<'_>,
    primary_actions: Vec<AnyElement>,
    utility_actions: Vec<AnyElement>,
    theme: &AppTheme,
    on_back: impl Fn(&mut Window, &mut App) + 'static,
    on_prev_diff: impl Fn(&mut Window, &mut App) + 'static,
    on_next_diff: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;

    let mut header = header_bar(theme)
        .child(back_button(props.back_id, theme, on_back))
        .child(header_title(props.title, theme))
        .child(div().flex_1())
        .children(primary_actions);

    if props.compare_mode {
        let has_differences = props.diff_count > 0;
        let diff_counter = if has_differences {
            let current = props.active_diff.map(|index| index + 1).unwrap_or(0);
            format!("{current} / {}", props.diff_count)
        } else {
            "0 / 0".to_owned()
        };
        header = header
            .child(toolbar_separator(theme))
            .child(icon_button(
                props.prev_diff_id,
                Glyph::ArrowUp,
                None,
                ButtonVariant::Ghost,
                !has_differences,
                theme,
                on_prev_diff,
            ))
            .child(
                div()
                    .px(px(4.))
                    .font_family(typography.mono.clone())
                    .text_size(px(11.))
                    .text_color(colors.muted_foreground)
                    .child(diff_counter),
            )
            .child(icon_button(
                props.next_diff_id,
                Glyph::ArrowDown,
                None,
                ButtonVariant::Ghost,
                !has_differences,
                theme,
                on_next_diff,
            ));
    }

    if !utility_actions.is_empty() {
        header = header
            .child(toolbar_separator(theme))
            .children(utility_actions);
    }

    let editor_pane =
        |editor: &Entity<EditorState>, id: &'static str, label: Option<&'static str>| {
            let mut container = div()
                .id(id)
                .test_support()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .flex()
                .flex_col()
                .overflow_hidden();
            if let Some(label) = label {
                container = container.child(
                    div()
                        .h(px(28.))
                        .px(spacing.md)
                        .flex()
                        .items_center()
                        .border_b_1()
                        .border_color(theme.materials.divider)
                        .text_size(px(11.))
                        .line_height(typography.xs.line_height)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors.muted_foreground)
                        .child(label),
                );
            }
            container.child(
                Editor::new(editor)
                    .appearance(false)
                    .bordered(false)
                    .flex_1()
                    .min_h(px(0.))
                    .w_full(),
            )
        };

    let status_left = div()
        .flex()
        .items_center()
        .gap(spacing.xs)
        .child(status_dot(props.status_tone, theme))
        .child(
            div()
                .text_color(if props.status_tone == StatusTone::Error {
                    colors.destructive
                } else {
                    colors.muted_foreground
                })
                .child(props.status_message),
        );

    page_root(theme)
        .child(header)
        .child(divider(theme))
        .child(
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .child(editor_pane(
                    props.left_editor,
                    props.left_editor_id,
                    props.compare_mode.then_some(props.left_label),
                ))
                .when(props.compare_mode, |this| {
                    this.child(vertical_divider(theme)).child(editor_pane(
                        props.right_editor,
                        props.right_editor_id,
                        Some(props.right_label),
                    ))
                }),
        )
        .child(status_bar(
            status_left,
            kbd_hint(props.hint_text, theme),
            theme,
        ))
}
