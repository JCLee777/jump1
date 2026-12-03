//! Project-owned SVG icon catalog and unified macOS multicolor icon badge helpers.

use gpui_kit::{Div, Hsla, ParentElement, Pixels, Styled, component::Icon, div, px, rgb};

use crate::theme::AppTheme;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Glyph {
    Search,
    Star,
    StarFilled,
    Application,
    ArrowDown,
    ArrowLeft,
    ArrowUp,
    Appearance,
    Audio,
    Clipboard,
    Codec,
    Compare,
    Copy,
    Format,
    File,
    Folder,
    Json,
    Image,
    Minify,
    Markdown,
    Plugins,
    Sort,
    Trash,
    Translate,
    Web,
    Yaml,
}

impl Glyph {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Search => include_bytes!("../assets/icons/search.svg"),
            Self::Star => include_bytes!("../assets/icons/star.svg"),
            Self::StarFilled => include_bytes!("../assets/icons/star-filled.svg"),
            Self::Application => include_bytes!("../assets/icons/application.svg"),
            Self::ArrowDown => include_bytes!("../assets/icons/arrow-down.svg"),
            Self::ArrowLeft => include_bytes!("../assets/icons/arrow-left.svg"),
            Self::ArrowUp => include_bytes!("../assets/icons/arrow-up.svg"),
            Self::Appearance => include_bytes!("../assets/icons/appearance.svg"),
            Self::Audio => include_bytes!("../assets/icons/audio.svg"),
            Self::Clipboard => include_bytes!("../assets/icons/clipboard.svg"),
            Self::Codec => include_bytes!("../assets/icons/codec.svg"),
            Self::Compare => include_bytes!("../assets/icons/compare.svg"),
            Self::Copy => include_bytes!("../assets/icons/copy.svg"),
            Self::Format => include_bytes!("../assets/icons/format.svg"),
            Self::File => include_bytes!("../assets/icons/file.svg"),
            Self::Folder => include_bytes!("../assets/icons/folder.svg"),
            Self::Json => include_bytes!("../assets/icons/json.svg"),
            Self::Image => include_bytes!("../assets/icons/image.svg"),
            Self::Minify => include_bytes!("../assets/icons/minify.svg"),
            Self::Markdown => include_bytes!("../assets/icons/markdown.svg"),
            Self::Plugins => include_bytes!("../assets/icons/plugins.svg"),
            Self::Sort => include_bytes!("../assets/icons/sort.svg"),
            Self::Trash => include_bytes!("../assets/icons/trash.svg"),
            Self::Translate => include_bytes!("../assets/icons/translate.svg"),
            Self::Web => include_bytes!("../assets/icons/web.svg"),
            Self::Yaml => include_bytes!("../assets/icons/yaml.svg"),
        }
    }

    /// Semantic Apple System Color associated with this glyph.
    pub fn tint(self) -> Hsla {
        let hex = match self {
            Self::Appearance => 0x8e8e93,  // System Gray (Settings)
            Self::Application => 0x5856d6, // System Indigo (Apps / Shortcuts)
            Self::Search => 0x5856d6,      // System Indigo (Launcher)
            Self::Folder => 0x007aff,      // Finder Blue
            Self::Web => 0x32ade6,         // Safari Sky Blue
            Self::Clipboard => 0xff9500,   // System Orange
            Self::Codec => 0x5856d6,       // System Indigo
            Self::Json => 0x34c759,        // System Green
            Self::Yaml => 0x30b0c7,        // System Teal
            Self::Markdown => 0xaf52de,    // System Purple
            Self::Translate => 0xff2d55,   // System Pink
            Self::Image => 0xff375f,       // Coral Pink
            Self::Audio => 0xff3b30,       // Music Red
            Self::File => 0x64748b,        // Slate Blue-Gray
            Self::StarFilled => 0xffb300,  // Warm Amber Star
            Self::Copy => 0x007aff,        // System Blue (Instant copy)
            Self::Plugins => 0x007aff,
            Self::Trash => 0xff3b30,
            _ => 0x007aff,
        };
        rgb(hex).into()
    }
}

/// Monochrome SVG glyph for toolbar actions, arrows, and inline indicators.
pub fn glyph(glyph: Glyph, size: Pixels, color: Hsla) -> Icon {
    Icon::default()
        .data(glyph.bytes())
        .size(size)
        .text_color(color)
}

/// Unified macOS-style rounded multicolor icon badge (colored squircle + crisp white glyph).
/// Automatically inverts to a translucent white badge when rendered inside a solid selection row.
pub fn tinted_badge(
    icon: Glyph,
    box_size: Pixels,
    icon_size: Pixels,
    on_selection: bool,
    theme: &AppTheme,
) -> Div {
    let radius = px((f32::from(box_size) * 0.26).round());
    let bg = if on_selection {
        theme.materials.selection_foreground.opacity(0.22)
    } else {
        icon.tint()
    };
    let fg: Hsla = if on_selection {
        theme.materials.selection_foreground
    } else {
        rgb(0xffffff).into()
    };

    div()
        .size(box_size)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .bg(bg)
        .child(glyph(icon, icon_size, fg))
}
