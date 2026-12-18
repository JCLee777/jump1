//! Application design tokens built on GPUI Kit's semantic theme.

use gpui_kit::component::highlighter::HighlightTheme;
use gpui_kit::component::theme::{ActiveTheme, SemanticThemeTokens, Theme};
use gpui_kit::{App, Hsla, Pixels, Size, px, rgb, size};
#[cfg(target_os = "macos")]
use gpui_kit::{Context, Div, IntoElement, Render, Stateful, Window, div};
use std::sync::Arc;

pub const MIN_PANEL_WIDTH: u32 = 700;
pub const MIN_PANEL_HEIGHT: u32 = 440;
pub const MAX_PANEL_WIDTH: u32 = 2400;
pub const MAX_PANEL_HEIGHT: u32 = 1600;

#[cfg(target_os = "macos")]
struct TransparentRootSurface;

#[cfg(target_os = "macos")]
impl Render for TransparentRootSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[cfg(target_os = "macos")]
impl gpui_kit::base::RootPlugin for TransparentRootSurface {
    fn style(&self, surface: &mut Stateful<Div>, _: &mut Window, _: &mut App) {
        use gpui_kit::{Refineable as _, Styled as _};

        // GPUI Component's root plugin paints the theme background here. Keep
        // the root clear so each window's own translucent surface can reveal
        // its native macOS material.
        surface
            .style()
            .refine(&gpui_kit::StyleRefinement::default().bg(gpui_kit::transparent_black()));
    }
}

#[cfg(target_os = "macos")]
pub fn install_transparent_root_surface(cx: &mut App) {
    gpui_kit::base::Root::register_plugin::<TransparentRootSurface>(cx, |_, _| {
        TransparentRootSurface
    });
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PanelSizePreset {
    Small,
    #[default]
    Medium,
    Large,
    Custom,
}

impl PanelSizePreset {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::Custom => "custom",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PanelSize {
    pub preset: PanelSizePreset,
    pub custom_width: u32,
    pub custom_height: u32,
}

impl Default for PanelSize {
    fn default() -> Self {
        Self {
            preset: PanelSizePreset::Medium,
            custom_width: 760,
            custom_height: 560,
        }
    }
}

impl PanelSize {
    pub fn dimensions(self) -> (u32, u32) {
        match self.preset {
            PanelSizePreset::Small => (MIN_PANEL_WIDTH, MIN_PANEL_HEIGHT),
            PanelSizePreset::Medium => (760, 560),
            PanelSizePreset::Large => (1000, 760),
            PanelSizePreset::Custom => (self.custom_width, self.custom_height),
        }
    }

    pub fn normalized(self) -> Self {
        Self {
            custom_width: self.custom_width.clamp(MIN_PANEL_WIDTH, MAX_PANEL_WIDTH),
            custom_height: self.custom_height.clamp(MIN_PANEL_HEIGHT, MAX_PANEL_HEIGHT),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AccentColor {
    #[default]
    Blue,
    Purple,
    Pink,
    Orange,
    Green,
    Teal,
}

impl AccentColor {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Orange => "orange",
            Self::Green => "green",
            Self::Teal => "teal",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "default" | "blue" => Some(Self::Blue),
            "purple" => Some(Self::Purple),
            "pink" => Some(Self::Pink),
            "orange" => Some(Self::Orange),
            "green" => Some(Self::Green),
            "teal" => Some(Self::Teal),
            _ => None,
        }
    }

    pub fn color(self) -> Hsla {
        // Apple HIG macOS System Colors
        let color = match self {
            Self::Blue => 0x007aff,
            Self::Purple => 0xaf52de,
            Self::Pink => 0xff2d55,
            Self::Orange => 0xff9500,
            Self::Green => 0x34c759,
            Self::Teal => 0x30b0c7,
        };
        rgb(color).into()
    }
}

pub fn apply_accent_color(accent: AccentColor, cx: &mut App) {
    let color = accent.color();
    let foreground = contrast_foreground(color);
    Theme::update(cx, |theme| {
        theme.accent = color;
        theme.accent_foreground = foreground;
        theme.primary = color;
        theme.primary_active = color;
        theme.primary_foreground = foreground;
        theme.primary_hover = color;
        theme.sidebar_accent = color;
        theme.sidebar_accent_foreground = foreground;
        theme.list_active = color;
        theme.list_active_border = color;
        theme.list_hover = color.opacity(0.14);
        theme.tab_active = color;
        theme.tab_active_foreground = foreground;
        theme.button_primary = color;
        theme.button_primary_active = color;
        theme.button_primary_foreground = foreground;
        theme.button_primary_hover = color;
        theme.slider_bar = color;
        theme.slider_thumb = color;
        theme.ring = color;
    });
}

pub fn apply_scrollbar_colors(cx: &mut App) {
    Theme::update(cx, |theme| {
        let thumb = Hsla {
            a: 1.0,
            ..theme.muted_foreground
        };
        theme.scrollbar_thumb = thumb;
        theme.scrollbar_thumb_hover = thumb;
    });
}

pub(crate) fn contrast_foreground(background: Hsla) -> Hsla {
    let channels = background.to_rgb();
    let linear = |channel: f32| {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance =
        0.2126 * linear(channels.r) + 0.7152 * linear(channels.g) + 0.0722 * linear(channels.b);
    if luminance > 0.58 {
        rgb(0x000000).into()
    } else {
        rgb(0xffffff).into()
    }
}

pub fn window_size(panel_size: PanelSize) -> Size<Pixels> {
    let (width, height) = panel_size.dimensions();
    size(px(width as f32), px(height as f32))
}

pub fn window_min_size() -> Size<Pixels> {
    size(px(MIN_PANEL_WIDTH as f32), px(MIN_PANEL_HEIGHT as f32))
}

pub fn git_window_size(available: Size<Pixels>) -> Size<Pixels> {
    let min = window_min_size();
    size(
        (available.width * 0.85).clamp(min.width, px(1280.)),
        (available.height * 0.85).clamp(min.height, px(880.)),
    )
}

pub(crate) fn fit_window_size_to_aspect_ratio(
    max_size: Size<Pixels>,
    aspect_ratio: f32,
) -> Size<Pixels> {
    if !aspect_ratio.is_finite() || aspect_ratio <= 0. {
        return max_size;
    }

    let max_width = f32::from(max_size.width);
    let max_height = f32::from(max_size.height);
    if max_width <= 0. || max_height <= 0. {
        return max_size;
    }

    if max_width / max_height > aspect_ratio {
        size(px(max_height * aspect_ratio), px(max_height))
    } else {
        size(px(max_width), px(max_width / aspect_ratio))
    }
}

#[derive(Clone)]
pub struct AppTheme {
    pub semantic: SemanticThemeTokens,
    pub materials: Materials,
    pub metrics: Metrics,
    pub highlight_theme: Arc<HighlightTheme>,
}

impl AppTheme {
    pub fn resolve(cx: &App) -> Self {
        let current_theme = cx.theme();
        let semantic = current_theme.semantic_tokens();
        Self {
            materials: Materials::resolve(&semantic),
            semantic,
            metrics: Metrics::default(),
            highlight_theme: current_theme.highlight_theme.clone(),
        }
    }
}

#[derive(Clone)]
pub struct Materials {
    pub window: Hsla,
    pub surface: Hsla,
    pub input_bg: Hsla,
    pub elevated: Hsla,
    pub sidebar: Hsla,
    pub hover: Hsla,
    pub selection: Hsla,
    pub selection_foreground: Hsla,
    pub selection_accent: Hsla,
    pub control: Hsla,
    pub button_secondary_bg: Hsla,
    pub button_secondary_border: Hsla,
    pub divider: Hsla,
    pub border_subtle: Hsla,
    pub border_highlight: Hsla,
    pub overlay_backdrop: Hsla,
    pub kbd_bg: Hsla,
    pub kbd_border: Hsla,
    pub toggle_track_off: Hsla,
    pub toggle_thumb: Hsla,
    pub danger_soft: Hsla,
    pub status_ok: Hsla,
}

impl Materials {
    fn resolve(semantic: &SemanticThemeTokens) -> Self {
        let colors = semantic.colors;
        let is_light = colors.foreground.l < 0.5;
        let black: Hsla = rgb(0x000000).into();
        let white: Hsla = rgb(0xffffff).into();
        let apple_blue: Hsla = if is_light {
            rgb(0x007aff).into()
        } else {
            rgb(0x0a84ff).into()
        };
        // Use Apple System Blue when default monochrome accent is active.
        let system_accent = if colors.accent.s < 0.08 {
            apple_blue
        } else {
            colors.accent
        };
        let selection_fg = contrast_foreground(system_accent);
        let status_ok: Hsla = if is_light {
            rgb(0x28cd41).into()
        } else {
            rgb(0x32d74b).into()
        };

        if is_light {
            Self {
                window: rgb(0xf6f6f8).opacity(0.86).into(),
                surface: white.opacity(0.92),
                input_bg: white.opacity(0.96),
                elevated: white.opacity(0.98),
                sidebar: rgb(0xededf0).opacity(0.68).into(),
                hover: black.opacity(0.04),
                selection: system_accent,
                selection_foreground: selection_fg,
                selection_accent: system_accent,
                control: black.opacity(0.055),
                button_secondary_bg: white.opacity(0.96),
                button_secondary_border: black.opacity(0.12),
                divider: black.opacity(0.075),
                border_subtle: black.opacity(0.07),
                border_highlight: white.opacity(0.85),
                overlay_backdrop: black.opacity(0.20),
                kbd_bg: white.opacity(0.82),
                kbd_border: black.opacity(0.12),
                toggle_track_off: black.opacity(0.16),
                toggle_thumb: white,
                danger_soft: rgb(0xff3b30).opacity(0.12).into(),
                status_ok,
            }
        } else {
            Self {
                window: rgb(0x1e1e20).opacity(0.92).into(),
                surface: rgb(0x28282b).opacity(0.90).into(),
                input_bg: rgb(0x19191c).opacity(0.88).into(),
                elevated: rgb(0x2f2f33).opacity(0.96).into(),
                sidebar: rgb(0x232326).opacity(0.60).into(),
                hover: white.opacity(0.06),
                selection: system_accent,
                selection_foreground: selection_fg,
                selection_accent: system_accent,
                control: white.opacity(0.075),
                button_secondary_bg: rgb(0x323236).opacity(0.95).into(),
                button_secondary_border: white.opacity(0.12),
                divider: white.opacity(0.085),
                border_subtle: white.opacity(0.095),
                border_highlight: white.opacity(0.15),
                overlay_backdrop: black.opacity(0.54),
                kbd_bg: white.opacity(0.08),
                kbd_border: white.opacity(0.14),
                toggle_track_off: white.opacity(0.22),
                toggle_thumb: white,
                danger_soft: rgb(0xff453a).opacity(0.18).into(),
                status_ok,
            }
        }
    }
}

#[derive(Clone)]
pub struct Metrics {
    pub divider: Pixels,
    pub header_top: Pixels,
    pub header_height: Pixels,
    pub header_bottom: Pixels,
    pub search_height: Pixels,
    pub search_icon: Pixels,
    pub toolbar_button_height: Pixels,
    pub control_height: Pixels,
    pub icon_sm: Pixels,
    pub icon_md: Pixels,
    pub recent_application_tile_width: Pixels,
    pub recent_application_tile_height: Pixels,
    pub result_row_height: Pixels,
    pub result_icon_box: Pixels,
    pub result_icon: Pixels,
    pub application_icon: Pixels,
    pub status_bar_height: Pixels,
    pub clipboard_preview_image_height: Pixels,
    pub settings_sidebar_width: Pixels,
    pub settings_sidebar_item_height: Pixels,
    pub settings_sidebar_icon_box: Pixels,
    pub settings_sidebar_icon: Pixels,
    pub setting_row_height: Pixels,
    pub accent_swatch_size: Pixels,
    pub accent_swatch_hit_size: Pixels,
    pub shortcut_key_width: Pixels,
    pub shortcut_copy_width: Pixels,
    pub modal_width: Pixels,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            divider: px(1.),
            header_top: px(12.),
            header_height: px(46.),
            header_bottom: px(10.),
            search_height: px(54.),
            search_icon: px(20.),
            toolbar_button_height: px(26.),
            control_height: px(30.),
            icon_sm: px(14.),
            icon_md: px(16.),
            recent_application_tile_width: px(76.),
            recent_application_tile_height: px(66.),
            result_row_height: px(50.),
            result_icon_box: px(30.),
            result_icon: px(16.),
            application_icon: px(28.),
            status_bar_height: px(30.),
            clipboard_preview_image_height: px(260.),
            settings_sidebar_width: px(204.),
            settings_sidebar_item_height: px(32.),
            settings_sidebar_icon_box: px(22.),
            settings_sidebar_icon: px(13.),
            setting_row_height: px(48.),
            accent_swatch_size: px(16.),
            accent_swatch_hit_size: px(26.),
            shortcut_key_width: px(176.),
            shortcut_copy_width: px(72.),
            modal_width: px(448.),
        }
    }
}
