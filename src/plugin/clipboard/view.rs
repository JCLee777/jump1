//! Clipboard plugin page. Navigation stays in the application shell.

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

#[cfg(not(target_os = "windows"))]
use gpui_kit::base::InteractiveElementExt as _;
use gpui_kit::base::{
    TextSelection, TextSelectionHandle, TextSelectionRegistration, TextSelectionRun,
};
use gpui_kit::{
    BorderStyle, Corners, Edges, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, LayoutId, PaintQuad, SharedString, TextLayout,
    component::input::{Editor, EditorState, Input, InputState},
    component::{
        Rope,
        highlighter::{LanguageRegistry, SyntaxHighlighter},
    },
    prelude::*,
    *,
};

use crate::{
    i18n::{I18n, Message},
    icon::{Glyph, glyph, tinted_badge},
    theme::{AppTheme, fit_window_size_to_aspect_ratio},
    ui::{
        button::{ButtonVariant, button, icon_button, segmented_group, segmented_item},
        list::{badge, ellipsis_text, empty_state, list_row},
        shell::{
            back_button, divider, header_bar, kbd_hint, page_root, status_bar, toolbar_separator,
            vertical_divider,
        },
    },
};

use super::{
    ClipboardContent, ClipboardEntry, ClipboardFilterMode, ClipboardFormat,
    ClipboardPreviewImageAsset, ClipboardSortMode, preview_image_source,
};

pub(crate) struct ClipboardPinnedView {
    entry: ClipboardEntry,
    i18n: I18n,
    image_source: Option<super::ClipboardPreviewImageSource>,
    image_aspect_ratio: Option<f32>,
    text_editor: Option<Entity<EditorState>>,
}

impl ClipboardPinnedView {
    pub(crate) fn new(
        entry: ClipboardEntry,
        i18n: I18n,
        image_aspect_ratio: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let image_source = preview_image_source(&entry);
        let text_editor = clipboard_text_editor_config(&entry).map(|config| {
            cx.new(|cx| create_clipboard_editor_state(window, cx, config.text, config.language))
        });
        Self {
            entry,
            i18n,
            image_source,
            image_aspect_ratio,
            text_editor,
        }
    }
}

struct ClipboardTextEditorConfig {
    text: String,
    language: &'static str,
}

fn clipboard_text_editor_config(entry: &ClipboardEntry) -> Option<ClipboardTextEditorConfig> {
    let ClipboardContent::Text(text) = &entry.content else {
        return None;
    };
    let preview_text = text.to_string();
    let language = preview_language(&preview_text, entry.format).unwrap_or("plaintext");
    Some(ClipboardTextEditorConfig {
        text: preview_text,
        language,
    })
}

fn create_clipboard_editor_state(
    window: &mut Window,
    cx: &mut Context<EditorState>,
    text: String,
    language: &'static str,
) -> EditorState {
    EditorState::new(window, cx)
        .language(language)
        .line_number(false)
        .indent_guides(false)
        .soft_wrap(true)
        .folding(false)
        .searchable(false)
        .default_value(text)
}

#[cfg(not(target_os = "windows"))]
struct ClipboardPinnedDragState {
    should_move: bool,
}

#[cfg(not(target_os = "windows"))]
impl Render for ClipboardPinnedDragState {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct ClipboardSelectableText {
    id: ElementId,
    text: SharedString,
    styled_text: StyledText,
    selection_color: Hsla,
}

struct ClipboardSelectableTextState {
    handle: TextSelectionHandle,
    refresh_subscribed: bool,
}

impl ClipboardSelectableText {
    fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        highlights: Vec<(std::ops::Range<usize>, HighlightStyle)>,
        selection_color: Hsla,
    ) -> Self {
        let text = text.into();
        Self {
            id: id.into(),
            styled_text: StyledText::new(text.clone()).with_highlights(highlights),
            text,
            selection_color,
        }
    }

    fn paint_selection(
        layout: &TextLayout,
        range: std::ops::Range<usize>,
        color: Hsla,
        window: &mut Window,
    ) {
        let (Some(start), Some(end)) = (
            layout.position_for_index(range.start),
            layout.position_for_index(range.end),
        ) else {
            return;
        };
        let line_height = layout.line_height();
        let layout_bounds = layout.bounds();
        let selection_bounds = if start.y == end.y {
            vec![Bounds::from_corners(
                start,
                point(end.x, end.y + line_height),
            )]
        } else {
            let mut selection_bounds = vec![Bounds::from_corners(
                start,
                point(layout_bounds.right(), start.y + line_height),
            )];
            if end.y > start.y + line_height {
                selection_bounds.push(Bounds::from_corners(
                    point(layout_bounds.left(), start.y + line_height),
                    point(layout_bounds.right(), end.y),
                ));
            }
            selection_bounds.push(Bounds::from_corners(
                point(layout_bounds.left(), end.y),
                point(end.x, end.y + line_height),
            ));
            selection_bounds
        };

        for bounds in selection_bounds {
            window.paint_quad(PaintQuad {
                bounds,
                background: color.into(),
                corner_radii: Corners::default(),
                border_widths: Edges::default(),
                border_color: transparent_black(),
                border_style: BorderStyle::default(),
            });
        }
    }
}

impl Element for ClipboardSelectableText {
    type RequestLayoutState = TextSelectionHandle;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let (handle, subscribe_to_refresh) = window.with_element_state(
            global_id.expect("ClipboardSelectableText must have a stable element id"),
            |retained: Option<ClipboardSelectableTextState>, _| {
                let mut state = retained.unwrap_or_else(|| ClipboardSelectableTextState {
                    handle: TextSelectionHandle::new(self.text.clone(), cx),
                    refresh_subscribed: false,
                });
                let subscribe_to_refresh = !state.refresh_subscribed;
                state.refresh_subscribed = true;
                ((state.handle.clone(), subscribe_to_refresh), state)
            },
        );
        if subscribe_to_refresh {
            handle.refresh_window_on_change(window, cx).detach();
        }
        let (layout_id, ()) = self
            .styled_text
            .request_layout(global_id, inspector_id, window, cx);
        (layout_id, handle)
    }

    fn prepaint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.styled_text
            .prepaint(global_id, inspector_id, bounds, &mut (), window, cx);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let registration = TextSelectionRegistration::new(hitbox.clone(), bounds)
            .with_text_bounds(vec![bounds])
            .with_rendered_element(handle, window, cx);
        handle.register(registration, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        global_id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        handle: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout = self.styled_text.layout().clone();
        let selected_text_before = TextSelection::selected_text(window, cx);
        let projection = handle.update_runs(
            &[TextSelectionRun::new(
                self.text.clone(),
                layout.clone(),
                bounds,
            )],
            cx,
        );
        if selected_text_before != TextSelection::selected_text(window, cx) {
            window.refresh();
        }
        for range in projection.ranges().iter().flatten().cloned() {
            Self::paint_selection(&layout, range, self.selection_color, window);
        }
        self.styled_text.paint(
            global_id,
            inspector_id,
            bounds,
            &mut (),
            &mut (),
            window,
            cx,
        );
    }
}

impl Render for ClipboardPinnedView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = AppTheme::resolve(cx);
        let colors = theme.semantic.colors;
        let spacing = theme.semantic.spacing;
        let typography = &theme.semantic.typography;
        let radius = theme.semantic.radius;
        let note_background = note_background(&theme);
        let is_image_preview = matches!(&self.entry.content, ClipboardContent::Image { .. })
            || matches!(
                &self.entry.content,
                ClipboardContent::Files(paths)
                    if paths.len() == 1 && self.entry.format == ClipboardFormat::Image
            );
        #[cfg(not(target_os = "windows"))]
        let drag_state =
            window.use_state(cx, |_, _| ClipboardPinnedDragState { should_move: false });
        let image = self.image_source.as_ref().and_then(|source| {
            window
                .use_asset::<AssetLogger<ClipboardPreviewImageAsset>>(source, cx)
                .and_then(Result::ok)
        });
        if is_image_preview
            && self.image_aspect_ratio.is_none()
            && let Some(image) = image.as_ref()
        {
            let dimensions = image.size(0);
            let width = u32::from(dimensions.width) as f32;
            let height = u32::from(dimensions.height) as f32;
            let aspect_ratio = width / height;
            if aspect_ratio.is_finite() && aspect_ratio > 0. {
                self.image_aspect_ratio = Some(aspect_ratio);
                crate::platform::set_window_aspect_ratio(window, aspect_ratio);
                let viewport_size = window.viewport_size();
                let fitted_size = fit_window_size_to_aspect_ratio(viewport_size, aspect_ratio);
                if (f32::from(viewport_size.width) - f32::from(fitted_size.width)).abs() > 1.
                    || (f32::from(viewport_size.height) - f32::from(fitted_size.height)).abs() > 1.
                {
                    window.resize(fitted_size);
                }
            }
        }
        let preview = if is_image_preview {
            image
                .map(pinned_image_preview)
                .unwrap_or_else(|| div().size_full().into_any_element())
        } else if let Some(editor) = &self.text_editor {
            clipboard_text_editor(editor, &theme)
        } else {
            preview_content(&self.entry, image, &self.i18n, &theme, true)
        };
        #[cfg(target_os = "windows")]
        let title_bar = component::TitleBar::new().into_any_element();
        #[cfg(not(target_os = "windows"))]
        let title_bar = div()
            .id("clipboard-pinned-drag-bar")
            .h(px(38.))
            .window_control_area(WindowControlArea::Drag)
            .on_mouse_down_out(
                window.listener_for(&drag_state, |state, _, _, _| state.should_move = false),
            )
            .on_mouse_down(
                MouseButton::Left,
                window.listener_for(&drag_state, |state, _, _, _| {
                    state.should_move = true;
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                window.listener_for(&drag_state, |state, _, _, _| {
                    state.should_move = false;
                }),
            )
            .on_mouse_move(window.listener_for(&drag_state, |state, _, window, _| {
                if state.should_move {
                    state.should_move = false;
                    window.start_window_move();
                }
            }))
            .on_double_click(|_, window, _| window.titlebar_double_click())
            .into_any_element();
        div().size_full().child(
            div()
                .id("clipboard-pinned-note")
                .size_full()
                .flex()
                .flex_col()
                .rounded(radius.lg)
                .border_1()
                .border_color(colors.accent.opacity(0.14))
                .font_family(typography.sans.clone())
                .text_color(colors.foreground)
                .bg(note_background)
                .child(title_bar)
                .child(
                    div()
                        .id("clipboard-pinned-content")
                        .flex_1()
                        .min_w(px(0.))
                        .min_h(px(0.))
                        .when(is_image_preview, |this| this.overflow_hidden())
                        .when(self.text_editor.is_some(), |this| {
                            this.overflow_hidden().p(spacing.lg)
                        })
                        .when(!is_image_preview && self.text_editor.is_none(), |this| {
                            this.overflow_y_scroll()
                                .px(spacing.xl)
                                .pt(spacing.xs)
                                .pb(spacing.xl)
                        })
                        .child(preview),
                ),
        )
    }
}

fn clipboard_text_editor(editor: &Entity<EditorState>, theme: &AppTheme) -> AnyElement {
    let typography = &theme.semantic.typography;
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            Editor::new(editor)
                .readonly(true)
                .appearance(false)
                .bordered(false)
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .font_family(typography.mono.clone())
                .text_size(typography.sm.size)
                .line_height(typography.sm.line_height),
        )
        .into_any_element()
}

fn note_background(theme: &AppTheme) -> Hsla {
    let colors = theme.semantic.colors;
    let is_light = colors.foreground.l < 0.5;
    let (saturation, lightness) = if is_light {
        ((colors.accent.s * 0.42).clamp(0.12, 0.36), 0.94)
    } else {
        ((colors.accent.s * 0.26).clamp(0.08, 0.24), 0.20)
    };
    Hsla {
        h: colors.accent.h,
        s: saturation,
        l: lightness,
        a: 1.0,
    }
}

fn pinned_image_preview(image: Arc<RenderImage>) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(img(image).size_full().object_fit(ObjectFit::Contain))
        .into_any_element()
}

pub type BackHandler = Rc<dyn for<'a, 'b> Fn(&'a mut Window, &'b mut App)>;
pub type ActivateHandler = Rc<dyn for<'a, 'b> Fn(usize, &'a mut Window, &'b mut App)>;
pub type SortHandler = Rc<dyn for<'a, 'b> Fn(ClipboardSortMode, &'a mut Window, &'b mut App)>;
pub type FilterHandler = Rc<dyn for<'a, 'b> Fn(ClipboardFilterMode, &'a mut Window, &'b mut App)>;
pub type FavoriteHandler = Rc<dyn for<'a, 'b> Fn(usize, &'a mut Window, &'b mut App)>;
pub type PreviewToggleHandler = Rc<dyn for<'a, 'b> Fn(&'a mut Window, &'b mut App)>;
pub type ClearHandler = Rc<dyn for<'a, 'b> Fn(&'a mut Window, &'b mut App)>;
pub type OpenUrlHandler = Rc<dyn for<'a, 'b> Fn(String, &'a mut Window, &'b mut App)>;
pub type RevealPathHandler =
    Rc<dyn for<'a, 'b> Fn(std::path::PathBuf, &'a mut Window, &'b mut App)>;
pub type OpenInPluginHandler =
    Rc<dyn for<'a, 'b> Fn(crate::plugin::PluginId, String, &'a mut Window, &'b mut App)>;

thread_local! {
    static CLIPBOARD_HIGHLIGHTERS: RefCell<HashMap<String, SyntaxHighlighter>> = RefCell::new(HashMap::new());
}

const ENTRY_TITLE_PREVIEW_CHARACTERS: usize = 96;

#[allow(clippy::too_many_arguments)]
pub fn render(
    window: &mut Window,
    cx: &mut App,
    input: &Entity<InputState>,
    scroll: &UniformListScrollHandle,
    entries: Vec<&ClipboardEntry>,
    total_entries: usize,
    sort_mode: ClipboardSortMode,
    filter_mode: ClipboardFilterMode,
    preview_open: bool,
    preview_image: Option<Arc<RenderImage>>,
    selected: usize,
    status: Option<String>,
    i18n: &I18n,
    theme: &AppTheme,
    on_back: BackHandler,
    on_activate: ActivateHandler,
    on_sort: SortHandler,
    on_filter: FilterHandler,
    on_toggle_favorite: FavoriteHandler,
    on_toggle_preview: PreviewToggleHandler,
    on_clear: ClearHandler,
    on_open_url: OpenUrlHandler,
    on_reveal_path: RevealPathHandler,
    on_open_in_plugin: OpenInPluginHandler,
) -> AnyElement {
    let spacing = theme.semantic.spacing;
    let entries: Vec<_> = entries.into_iter().cloned().collect();
    let visible_entries = entries.len();
    let empty_message = if filter_mode == ClipboardFilterMode::Favorites {
        Message::ClipboardFavoritesEmpty
    } else {
        Message::ClipboardEmpty
    };
    let preview_entry = preview_open
        .then(|| entries.get(selected).cloned())
        .flatten();
    let preview_is_open = preview_entry.is_some();
    let preview_editor = if let Some((entry, config)) = preview_entry
        .as_ref()
        .and_then(|entry| clipboard_text_editor_config(entry).map(|config| (entry, config)))
    {
        let editor = window.use_keyed_state(
            format!(
                "clipboard-preview-editor-{}-{}",
                selected, entry.captured_at
            ),
            cx,
            move |window, cx| {
                create_clipboard_editor_state(window, cx, config.text, config.language)
            },
        );
        Some(editor)
    } else {
        None
    };
    let row_entries = Rc::new(entries);
    let rows = if visible_entries == 0 {
        div()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .px(spacing.md)
            .py(spacing.sm)
            .child(empty_state(
                Glyph::Clipboard,
                i18n.text(empty_message),
                theme,
            ))
            .into_any_element()
    } else {
        let row_i18n = i18n.clone();
        let row_activate = on_activate.clone();
        let row_toggle_favorite = on_toggle_favorite.clone();
        let item_height = theme.metrics.result_row_height + px(2.);
        uniform_list("clipboard-results", visible_entries, move |range, _, cx| {
            let row_theme = AppTheme::resolve(cx);
            let rows: Vec<_> = range
                .map(|index| {
                    div().w_full().h(item_height).child(clipboard_row(
                        index,
                        index == selected,
                        &row_entries[index],
                        &row_i18n,
                        &row_theme,
                        row_activate.clone(),
                        row_toggle_favorite.clone(),
                    ))
                })
                .collect();
            rows
        })
        .track_scroll(scroll)
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .px(spacing.md)
        .py(spacing.sm)
        .into_any_element()
    };

    let filter_all = on_filter.clone();
    let filter_favorites = on_filter;
    let sort_label = i18n.text(match sort_mode {
        ClipboardSortMode::Recent => Message::ClipboardSortRecent,
        ClipboardSortMode::Frequent => Message::ClipboardSortFrequent,
    });
    let next_sort = match sort_mode {
        ClipboardSortMode::Recent => ClipboardSortMode::Frequent,
        ClipboardSortMode::Frequent => ClipboardSortMode::Recent,
    };

    let header = header_bar(theme)
        .child(back_button("clipboard-back", theme, move |window, cx| {
            on_back(window, cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .h(theme.metrics.control_height)
                .px(spacing.xs)
                .flex()
                .items_center()
                .gap(spacing.sm)
                .child(glyph(
                    Glyph::Search,
                    theme.metrics.icon_md,
                    theme.semantic.colors.muted_foreground.opacity(0.85),
                ))
                .child(
                    div().flex_1().min_w(px(0.)).child(
                        Input::new(input)
                            .id("clipboard-search-input")
                            .appearance(false)
                            .w_full()
                            .bordered(false),
                    ),
                ),
        )
        .child(toolbar_separator(theme))
        .child(
            segmented_group(theme)
                .child(segmented_item(
                    "clipboard-filter-All",
                    i18n.text(Message::ClipboardFilterAll),
                    filter_mode == ClipboardFilterMode::All,
                    theme,
                    move |window, cx| filter_all(ClipboardFilterMode::All, window, cx),
                ))
                .child(segmented_item(
                    "clipboard-filter-Favorites",
                    i18n.text(Message::ClipboardFilterFavorites),
                    filter_mode == ClipboardFilterMode::Favorites,
                    theme,
                    move |window, cx| filter_favorites(ClipboardFilterMode::Favorites, window, cx),
                )),
        )
        .child(button(
            "clipboard-sort-toggle",
            sort_label,
            Some(Glyph::Sort),
            ButtonVariant::Ghost,
            false,
            theme,
            move |window, cx| on_sort(next_sort, window, cx),
        ))
        .child(icon_button(
            "clipboard-preview-toggle",
            Glyph::Compare,
            Some(i18n.text(Message::MarkdownPreview)),
            if preview_is_open {
                ButtonVariant::Active
            } else {
                ButtonVariant::Ghost
            },
            visible_entries == 0,
            theme,
            move |window, cx| on_toggle_preview(window, cx),
        ))
        .child(icon_button(
            "clipboard-clear",
            Glyph::Trash,
            Some(i18n.text(Message::ClipboardClear)),
            ButtonVariant::DangerGhost,
            false,
            theme,
            move |window, cx| on_clear(window, cx),
        ));

    let status_left =
        status.unwrap_or_else(|| i18n.clipboard_summary(visible_entries, total_entries));

    page_root(theme)
        .child(header)
        .child(divider(theme))
        .child(div().flex_1().min_h(px(0.)).flex().child(rows).when_some(
            preview_entry,
            |this, entry| {
                this.child(vertical_divider(theme)).child(preview_panel(
                    selected,
                    &entry,
                    preview_image,
                    preview_editor.as_ref(),
                    i18n,
                    theme,
                    on_open_url,
                    on_reveal_path,
                    on_open_in_plugin,
                ))
            },
        ))
        .child(status_bar(
            status_left,
            kbd_hint(
                i18n.text(if preview_is_open {
                    Message::ClipboardPreviewKeyboardHint
                } else {
                    Message::ClipboardKeyboardHint
                }),
                theme,
            ),
            theme,
        ))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn preview_panel(
    selected: usize,
    entry: &ClipboardEntry,
    image: Option<Arc<RenderImage>>,
    text_editor: Option<&Entity<EditorState>>,
    i18n: &I18n,
    theme: &AppTheme,
    on_open_url: OpenUrlHandler,
    on_reveal_path: RevealPathHandler,
    on_open_in_plugin: OpenInPluginHandler,
) -> impl IntoElement {
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let text_content = match &entry.content {
        ClipboardContent::Text(text) => Some(text.clone()),
        ClipboardContent::Image { .. } | ClipboardContent::Files(_) => None,
    };
    let local_path = match &entry.content {
        ClipboardContent::Text(text) => crate::plugin::launcher::resolve_local_path(text),
        ClipboardContent::Files(files) => files.iter().find(|path| path.exists()).cloned(),
        ClipboardContent::Image { .. } => None,
    };
    let url = text_content.as_deref().and_then(browser_url);
    let editor_plugin = match entry.format {
        ClipboardFormat::Json => Some((
            crate::plugin::PluginId::Json,
            Glyph::Json,
            Message::JsonName,
        )),
        ClipboardFormat::Yaml => Some((
            crate::plugin::PluginId::Yaml,
            Glyph::Yaml,
            Message::YamlName,
        )),
        ClipboardFormat::Markdown => Some((
            crate::plugin::PluginId::Markdown,
            Glyph::Markdown,
            Message::MarkdownName,
        )),
        _ => None,
    };
    let format_label = i18n.clipboard_format_label(entry.format);
    let detail =
        i18n.clipboard_entry_detail(entry.content.size(), entry.captured_at, entry.use_count);

    div()
        .id("clipboard-preview")
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .px(spacing.md)
                .h(px(36.))
                .flex()
                .items_center()
                .gap(spacing.xs)
                .border_b_1()
                .border_color(theme.materials.divider)
                .child(badge(format_label, false, theme))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(typography.xs.size)
                        .line_height(typography.xs.line_height)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.semantic.colors.foreground)
                        .child(ellipsis_text(entry_title(entry, i18n))),
                )
                .when_some(
                    text_content.clone().zip(editor_plugin),
                    |this, (text, (plugin, icon, label))| {
                        let open_in = on_open_in_plugin.clone();
                        this.child(icon_button(
                            "clipboard-open-editor",
                            icon,
                            Some(i18n.text(label)),
                            ButtonVariant::Ghost,
                            false,
                            theme,
                            move |window, cx| open_in(plugin, text.to_string(), window, cx),
                        ))
                    },
                )
                .when_some(text_content, |this, text| {
                    let open_in_codec = on_open_in_plugin.clone();
                    let open_in_translate = on_open_in_plugin.clone();
                    let text_for_codec = text.clone();
                    this.child(icon_button(
                        "clipboard-send-codec",
                        Glyph::Codec,
                        Some(i18n.text(Message::CodecName)),
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        move |window, cx| {
                            open_in_codec(
                                crate::plugin::PluginId::Codec,
                                text_for_codec.to_string(),
                                window,
                                cx,
                            )
                        },
                    ))
                    .child(icon_button(
                        "clipboard-send-translate",
                        Glyph::Translate,
                        Some(i18n.text(Message::TranslateName)),
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        move |window, cx| {
                            open_in_translate(
                                crate::plugin::PluginId::Translate,
                                text.to_string(),
                                window,
                                cx,
                            )
                        },
                    ))
                })
                .when_some(local_path, |this, path| {
                    let reveal_path = on_reveal_path.clone();
                    this.child(icon_button(
                        "clipboard-reveal-path",
                        Glyph::Folder,
                        Some(i18n.text(Message::RevealInFinder)),
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        move |window, cx| reveal_path(path.clone(), window, cx),
                    ))
                })
                .when_some(url, |this, url| {
                    let open_url = on_open_url.clone();
                    this.child(icon_button(
                        "clipboard-open-url",
                        Glyph::Web,
                        None,
                        ButtonVariant::Ghost,
                        false,
                        theme,
                        move |window, cx| open_url(url.clone(), window, cx),
                    ))
                }),
        )
        .child(
            div()
                .id(format!(
                    "clipboard-preview-content-{selected}-{}",
                    entry.captured_at
                ))
                .flex_1()
                .min_h(px(0.))
                .when(text_editor.is_some(), |this| this.overflow_hidden())
                .when(text_editor.is_none(), |this| this.overflow_y_scroll())
                .p(spacing.md)
                .child(if let Some(editor) = text_editor {
                    clipboard_text_editor(editor, theme)
                } else {
                    preview_content(entry, image, i18n, theme, false)
                }),
        )
        .child(
            div()
                .h(px(28.))
                .px(spacing.md)
                .flex()
                .items_center()
                .border_t_1()
                .border_color(theme.materials.divider)
                .text_size(px(11.))
                .line_height(typography.xs.line_height)
                .text_color(theme.semantic.colors.muted_foreground)
                .child(ellipsis_text(detail)),
        )
}

fn preview_content(
    entry: &ClipboardEntry,
    image: Option<Arc<RenderImage>>,
    i18n: &I18n,
    theme: &AppTheme,
    selectable: bool,
) -> AnyElement {
    let colors = theme.semantic.colors;
    let spacing = theme.semantic.spacing;
    let typography = &theme.semantic.typography;
    let selection_color = theme.materials.selection.opacity(0.38);
    match &entry.content {
        ClipboardContent::Text(text) => {
            let highlights = syntax_highlights(text, entry.format, theme);
            let rendered_text = if selectable {
                ClipboardSelectableText::new(
                    "clipboard-pinned-text",
                    text.clone(),
                    highlights,
                    selection_color,
                )
                .into_any_element()
            } else {
                StyledText::new(text.clone())
                    .with_highlights(highlights)
                    .into_any_element()
            };
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(spacing.md)
                .child(
                    div()
                        .font_family(typography.mono.clone())
                        .text_size(typography.sm.size)
                        .line_height(typography.sm.line_height)
                        .child(rendered_text),
                )
                .into_any_element()
        }
        ClipboardContent::Image { .. } => image
            .map(|image| preview_image(image, theme))
            .unwrap_or_else(|| empty_image_slot(theme)),
        ClipboardContent::Files(paths) => {
            let has_image_preview = paths.len() == 1 && entry.format == ClipboardFormat::Image;
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(spacing.md)
                .when(has_image_preview, |this| {
                    this.child(
                        image
                            .map(|image| preview_image(image, theme))
                            .unwrap_or_else(|| empty_image_slot(theme)),
                    )
                })
                .when(!has_image_preview, |this| {
                    this.children(paths.iter().take(100).enumerate().map(|(index, path)| {
                        div()
                            .flex()
                            .items_start()
                            .gap(spacing.sm)
                            .child(glyph(
                                Glyph::File,
                                theme.metrics.result_icon,
                                colors.primary,
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .text_size(typography.xs.size)
                                    .child(if selectable {
                                        ClipboardSelectableText::new(
                                            format!("clipboard-pinned-file-path-{index}"),
                                            path.to_string_lossy().to_string(),
                                            Vec::new(),
                                            selection_color,
                                        )
                                        .into_any_element()
                                    } else {
                                        path.to_string_lossy().to_string().into_any_element()
                                    }),
                            )
                    }))
                })
                .when(paths.len() > 100, |this| {
                    this.child(
                        div()
                            .text_size(typography.xs.size)
                            .text_color(colors.muted_foreground)
                            .child(i18n.text(Message::ClipboardPreviewMoreFiles)),
                    )
                })
                .into_any_element()
        }
    }
}

fn syntax_highlights(
    text: &str,
    format: ClipboardFormat,
    theme: &AppTheme,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let Some(language) = preview_language(text, format) else {
        return Vec::new();
    };
    if LanguageRegistry::singleton().language(language).is_none() {
        if language == "sql" {
            return sql_highlights(text, theme);
        }
        return Vec::new();
    }

    CLIPBOARD_HIGHLIGHTERS.with(|highlighters| {
        let mut highlighters = highlighters.borrow_mut();
        let highlighter = highlighters
            .entry(language.to_owned())
            .or_insert_with(|| SyntaxHighlighter::new(language));
        let rope = Rope::from_str(text);
        highlighter.update(None, &rope, None);
        highlighter.styles(&(0..text.len()), theme.highlight_theme.as_ref())
    })
}

fn sql_highlights(text: &str, theme: &AppTheme) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let syntax = &theme.highlight_theme.style.syntax;
    let keyword_style = syntax.style("keyword").unwrap_or_default();
    let string_style = syntax.style("string").unwrap_or_default();
    let number_style = syntax.style("number").unwrap_or_default();
    let comment_style = syntax.style("comment").unwrap_or_default();
    let function_style = syntax.style("function").unwrap_or_default();
    let boolean_style = syntax.style("boolean").unwrap_or(keyword_style);
    let bytes = text.as_bytes();
    let mut highlights = Vec::new();
    let mut index = 0;

    while index < bytes.len() {
        let start = index;
        let style = if bytes[index] == b'-' && bytes.get(index + 1) == Some(&b'-') {
            index += 2;
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
            Some(comment_style)
        } else if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            index = (index + 2).min(bytes.len());
            Some(comment_style)
        } else if bytes[index] == b'\'' {
            index += 1;
            while index < bytes.len() {
                if bytes[index] == b'\'' {
                    index += 1;
                    if bytes.get(index) == Some(&b'\'') {
                        index += 1;
                        continue;
                    }
                    break;
                }
                index += 1;
            }
            Some(string_style)
        } else if bytes[index].is_ascii_digit() {
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_digit() || matches!(bytes[index], b'.' | b'_'))
            {
                index += 1;
            }
            Some(number_style)
        } else if bytes[index].is_ascii_alphabetic() || bytes[index] == b'_' {
            index += 1;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            let token = text[start..index].to_ascii_lowercase();
            if matches!(token.as_str(), "true" | "false") {
                Some(boolean_style)
            } else if matches!(
                token.as_str(),
                "all"
                    | "alter"
                    | "and"
                    | "as"
                    | "asc"
                    | "between"
                    | "by"
                    | "case"
                    | "create"
                    | "cross"
                    | "delete"
                    | "desc"
                    | "distinct"
                    | "drop"
                    | "else"
                    | "end"
                    | "except"
                    | "exists"
                    | "foreign"
                    | "from"
                    | "full"
                    | "group"
                    | "having"
                    | "in"
                    | "index"
                    | "inner"
                    | "insert"
                    | "intersect"
                    | "into"
                    | "is"
                    | "join"
                    | "key"
                    | "left"
                    | "like"
                    | "limit"
                    | "not"
                    | "null"
                    | "offset"
                    | "on"
                    | "or"
                    | "order"
                    | "outer"
                    | "primary"
                    | "references"
                    | "right"
                    | "select"
                    | "set"
                    | "table"
                    | "then"
                    | "union"
                    | "unique"
                    | "update"
                    | "values"
                    | "when"
                    | "where"
            ) {
                Some(keyword_style)
            } else if bytes.get(index) == Some(&b'(') {
                Some(function_style)
            } else {
                None
            }
        } else {
            index += 1;
            None
        };

        if let Some(style) = style {
            highlights.push((start..index, style));
        }
    }

    highlights
}

fn preview_language(text: &str, format: ClipboardFormat) -> Option<&'static str> {
    let known_language = match format {
        ClipboardFormat::Json => Some("json"),
        ClipboardFormat::Yaml => Some("yaml"),
        ClipboardFormat::Bash => Some("bash"),
        ClipboardFormat::Sql => Some("sql"),
        ClipboardFormat::Html | ClipboardFormat::Xml => Some("html"),
        ClipboardFormat::Markdown => Some("markdown"),
        ClipboardFormat::Code | ClipboardFormat::PlainText => None,
        ClipboardFormat::Http
        | ClipboardFormat::Email
        | ClipboardFormat::Jwt
        | ClipboardFormat::Pdf
        | ClipboardFormat::Word
        | ClipboardFormat::Spreadsheet
        | ClipboardFormat::Presentation
        | ClipboardFormat::Image
        | ClipboardFormat::Audio
        | ClipboardFormat::Video
        | ClipboardFormat::Archive
        | ClipboardFormat::Folder
        | ClipboardFormat::File => return None,
    };
    known_language.or_else(|| infer_code_language(text))
}

fn infer_code_language(text: &str) -> Option<&'static str> {
    let trimmed = text.trim_start();
    let code = text
        .lines()
        .map(str::trim_start)
        .find(|line| !line.is_empty() && !line.starts_with("//"))
        .unwrap_or(trimmed);
    if trimmed.starts_with("#!") || code.starts_with("set -") || code.starts_with("export ") {
        Some("bash")
    } else if trimmed.starts_with("//!")
        || trimmed.starts_with("///")
        || code.starts_with("fn ")
        || code.starts_with("pub fn ")
        || code.starts_with("use ")
        || code.starts_with("struct ")
        || code.starts_with("impl ")
    {
        Some("rust")
    } else if code.starts_with("def ")
        || code.starts_with("class ")
        || code.starts_with("from ")
        || code.starts_with("import ") && !code.starts_with("import {") && !code.contains(" from ")
        || code.starts_with("print(")
    {
        Some("python")
    } else if code.starts_with("package ") || code.starts_with("func ") {
        Some("go")
    } else if code.starts_with("#include ") {
        Some("c")
    } else if code.starts_with("interface ") || code.starts_with("type ") && code.contains(" = ") {
        Some("typescript")
    } else if code.starts_with("const ")
        || code.starts_with("let ")
        || code.starts_with("function ")
        || code.starts_with("import {")
        || code.contains(" from ") && code.starts_with("import ")
        || code.starts_with("console.")
        || code.contains(" => ")
    {
        Some("javascript")
    } else if code.starts_with("[package]") || code.starts_with("[dependencies]") {
        Some("toml")
    } else if code.starts_with("@media ")
        || code.starts_with("@import ")
        || code.starts_with(":root")
        || code.starts_with(".") && code.contains('{')
        || code.starts_with('#') && code.contains('{')
    {
        Some("css")
    } else if code.starts_with('<') && code.contains('>') {
        Some("html")
    } else {
        None
    }
}

fn browser_url(text: &str) -> Option<String> {
    let value = text.trim();
    let normalized = if value.starts_with("www.") {
        format!("https://{value}")
    } else {
        value.to_owned()
    };
    let url = reqwest::Url::parse(&normalized).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(normalized)
}

fn preview_image(image: Arc<RenderImage>, theme: &AppTheme) -> AnyElement {
    img(image)
        .w_full()
        .h(theme.metrics.clipboard_preview_image_height)
        .into_any_element()
}

fn empty_image_slot(theme: &AppTheme) -> AnyElement {
    div()
        .w_full()
        .h(theme.metrics.clipboard_preview_image_height)
        .into_any_element()
}

fn clipboard_row(
    index: usize,
    selected: bool,
    entry: &ClipboardEntry,
    i18n: &I18n,
    theme: &AppTheme,
    on_activate: ActivateHandler,
    on_toggle_favorite: FavoriteHandler,
) -> impl IntoElement {
    let colors = theme.semantic.colors;
    let radius = theme.semantic.radius;
    let typography = &theme.semantic.typography;
    let hover_bg = theme.materials.hover;
    let title = entry_title(entry, i18n);
    let detail =
        i18n.clipboard_entry_detail(entry.content.size(), entry.captured_at, entry.use_count);
    let icon = entry_icon(entry);
    let format_label = i18n.clipboard_format_label(entry.format);
    let favorite_icon = if entry.is_favorite {
        Glyph::StarFilled
    } else {
        Glyph::Star
    };
    let favorite_color = if selected {
        theme.materials.selection_foreground
    } else if entry.is_favorite {
        Glyph::StarFilled.tint()
    } else {
        colors.muted_foreground.opacity(0.55)
    };
    let favorite_hover = if selected {
        theme.materials.selection_foreground.opacity(0.18)
    } else {
        hover_bg
    };
    let favorite_handler = on_toggle_favorite.clone();

    list_row(format!("clipboard-{index}"), selected, theme)
        .on_click(move |_, window, cx| on_activate(index, window, cx))
        .child(tinted_badge(
            icon,
            theme.metrics.result_icon_box,
            px(14.),
            selected,
            theme,
        ))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .text_size(px(13.))
                        .line_height(typography.sm.line_height)
                        .font_weight(if selected {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .child(ellipsis_text(title)),
                )
                .child(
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
                ),
        )
        .child(badge(format_label, selected, theme))
        .child(
            div()
                .id(format!("clipboard-favorite-{index}"))
                .test_support()
                .size(theme.metrics.toolbar_button_height)
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius.sm)
                .cursor_pointer()
                .hover(move |this| this.bg(favorite_hover))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    favorite_handler(index, window, cx);
                })
                .child(glyph(favorite_icon, theme.metrics.icon_sm, favorite_color)),
        )
}

fn entry_icon(entry: &ClipboardEntry) -> Glyph {
    match entry.format {
        ClipboardFormat::Image => Glyph::Image,
        ClipboardFormat::Audio => Glyph::Audio,
        ClipboardFormat::Folder => Glyph::Folder,
        ClipboardFormat::Json => Glyph::Json,
        ClipboardFormat::Yaml => Glyph::Yaml,
        ClipboardFormat::Markdown => Glyph::Markdown,
        ClipboardFormat::Http => Glyph::Web,
        ClipboardFormat::PlainText
        | ClipboardFormat::Bash
        | ClipboardFormat::Sql
        | ClipboardFormat::Html
        | ClipboardFormat::Xml
        | ClipboardFormat::Email
        | ClipboardFormat::Jwt => Glyph::Clipboard,
        _ => Glyph::File,
    }
}

fn entry_title(entry: &ClipboardEntry, i18n: &I18n) -> String {
    match &entry.content {
        ClipboardContent::Text(text) => preview(text),
        ClipboardContent::Image { format, .. } => {
            format!(
                "{} {}",
                format.extension().to_uppercase(),
                i18n.clipboard_image_suffix()
            )
        }
        ClipboardContent::Files(paths) => {
            let names = paths
                .iter()
                .take(3)
                .map(|path| {
                    path.file_name()
                        .unwrap_or(path.as_os_str())
                        .to_string_lossy()
                })
                .collect::<Vec<_>>()
                .join(", ");
            if paths.len() > 3 {
                format!("{names} +{}", paths.len() - 3)
            } else {
                names
            }
        }
    }
}

fn preview(text: &str) -> String {
    let mut preview = String::with_capacity(ENTRY_TITLE_PREVIEW_CHARACTERS * 4 + 3);
    let mut character_count = 0;
    let mut has_previous_word = false;

    for word in text.split_whitespace() {
        if has_previous_word {
            if character_count == ENTRY_TITLE_PREVIEW_CHARACTERS {
                preview.push('…');
                return preview;
            }
            preview.push(' ');
            character_count += 1;
        }

        let mut characters = word.chars();
        for character in characters
            .by_ref()
            .take(ENTRY_TITLE_PREVIEW_CHARACTERS - character_count)
        {
            preview.push(character);
            character_count += 1;
        }
        if characters.next().is_some() {
            preview.push('…');
            return preview;
        }
        has_previous_word = true;
    }

    preview
}
