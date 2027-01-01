//! Rich clipboard history with versioned persistence and content classification.

pub mod view;

use gpui_kit::{
    App, Asset, AssetLogger, ClipboardEntry as SystemEntry, ClipboardItem, ExternalPaths, Image,
    ImageCacheError, ImageFormat, RenderImage, Window,
};
use image::{AnimationDecoder as _, DynamicImage, Frame, ImageDecoder as _};
use std::{
    collections::HashSet,
    fs,
    hash::{Hash, Hasher},
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use crate::platform::{self, NativeClipboard, NativeClipboardItem, NativeClipboardRepresentation};

const HISTORY_MAGIC: &[u8; 5] = b"HDCB3";
const LEGACY_HISTORY_MAGIC: &[u8; 5] = b"HDCB2";
const MAX_ENTRY_BYTES: usize = 32 * 1024 * 1024;
const MAX_DECODE_ENTRY_BYTES: usize = 64 * 1024 * 1024;
const MAX_DECODED_ENTRIES: usize = 100_000;
const MAX_PREVIEW_IMAGE_EDGE: u32 = 1024;

#[derive(Clone)]
pub(crate) enum ClipboardPreviewImageSource {
    Clipboard {
        format: ImageFormat,
        bytes: Arc<[u8]>,
    },
    File(PathBuf),
}

impl PartialEq for ClipboardPreviewImageSource {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Clipboard {
                    format: left_format,
                    bytes: left_bytes,
                },
                Self::Clipboard {
                    format: right_format,
                    bytes: right_bytes,
                },
            ) => left_format == right_format && Arc::ptr_eq(left_bytes, right_bytes),
            (Self::File(left), Self::File(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for ClipboardPreviewImageSource {}

impl Hash for ClipboardPreviewImageSource {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Clipboard { format, bytes } => {
                0_u8.hash(state);
                format.hash(state);
                bytes.as_ptr().hash(state);
            }
            Self::File(path) => {
                1_u8.hash(state);
                path.hash(state);
            }
        }
    }
}

pub(crate) struct ClipboardPreviewImageAsset;

impl Asset for ClipboardPreviewImageAsset {
    type Source = ClipboardPreviewImageSource;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(
        source: Self::Source,
        cx: &mut App,
    ) -> impl std::future::Future<Output = Self::Output> + Send + 'static {
        let svg_renderer = cx.svg_renderer();
        async move {
            match source {
                ClipboardPreviewImageSource::Clipboard { format, bytes } => {
                    if format == ImageFormat::Svg {
                        return svg_renderer
                            .render_single_frame(&bytes, 1.0)
                            .map_err(Into::into);
                    }
                    let Some(format) = raster_image_format(format) else {
                        return Err(ImageCacheError::Asset(
                            "Unsupported clipboard image format".into(),
                        ));
                    };
                    decode_preview_image(&bytes, format)
                }
                ClipboardPreviewImageSource::File(path) => {
                    #[cfg(target_os = "macos")]
                    if let Some((width, height, pixels)) =
                        platform::decode_image_file_thumbnail(&path, MAX_PREVIEW_IMAGE_EDGE)
                    {
                        return render_preview_pixels(width, height, pixels, true);
                    }

                    let bytes = std::fs::read(path)?;
                    match image::guess_format(&bytes) {
                        Ok(format) => decode_preview_image(&bytes, format),
                        Err(_) => svg_renderer
                            .render_single_frame(&bytes, 1.0)
                            .map_err(Into::into),
                    }
                }
            }
        }
    }
}

pub(crate) fn preview_image_source(entry: &ClipboardEntry) -> Option<ClipboardPreviewImageSource> {
    match &entry.content {
        ClipboardContent::Image {
            format, payload, ..
        } => match payload {
            ImagePayload::Disk(path) => Some(ClipboardPreviewImageSource::File(path.clone())),
            ImagePayload::Inline(bytes) => Some(ClipboardPreviewImageSource::Clipboard {
                format: *format,
                bytes: bytes.clone(),
            }),
        },
        ClipboardContent::Files(paths)
            if entry.format == ClipboardFormat::Image && paths.len() == 1 =>
        {
            Some(ClipboardPreviewImageSource::File(paths[0].clone()))
        }
        _ => None,
    }
}

pub(crate) fn image_aspect_ratio(entry: &ClipboardEntry) -> Option<f32> {
    let dimensions = match &entry.content {
        ClipboardContent::Image {
            format: ImageFormat::Svg,
            payload,
            ..
        } => {
            let bytes = payload.read_bytes()?;
            svg_dimensions(&bytes)?
        }
        ClipboardContent::Image {
            format, payload, ..
        } => match payload {
            ImagePayload::Disk(path) => {
                let decoder = image::ImageReader::open(path).ok()?.into_decoder().ok()?;
                return aspect_ratio_from_decoder(decoder);
            }
            ImagePayload::Inline(bytes) => {
                let format = raster_image_format(*format)?;
                let decoder = image::ImageReader::with_format(Cursor::new(bytes.as_ref()), format)
                    .into_decoder()
                    .ok()?;
                return aspect_ratio_from_decoder(decoder);
            }
        },
        ClipboardContent::Files(paths)
            if entry.format == ClipboardFormat::Image && paths.len() == 1 =>
        {
            let path = &paths[0];
            if path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
            {
                svg_dimensions(&fs::read(path).ok()?)?
            } else {
                let reader = image::ImageReader::open(path)
                    .ok()?
                    .with_guessed_format()
                    .ok()?;
                let decoder = reader.into_decoder().ok()?;
                return aspect_ratio_from_decoder(decoder);
            }
        }
        _ => return None,
    };
    aspect_ratio_from_dimensions(dimensions.0, dimensions.1)
}

fn aspect_ratio_from_decoder(mut decoder: impl image::ImageDecoder) -> Option<f32> {
    let (mut width, mut height) = decoder.dimensions();
    if matches!(
        decoder.orientation().ok()?,
        image::metadata::Orientation::Rotate90
            | image::metadata::Orientation::Rotate270
            | image::metadata::Orientation::Rotate90FlipH
            | image::metadata::Orientation::Rotate270FlipH
    ) {
        std::mem::swap(&mut width, &mut height);
    }
    aspect_ratio_from_dimensions(width, height)
}

fn aspect_ratio_from_dimensions(width: u32, height: u32) -> Option<f32> {
    if width == 0 || height == 0 {
        return None;
    }
    let ratio = width as f32 / height as f32;
    (ratio.is_finite() && ratio > 0.).then_some(ratio)
}

fn svg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let svg = std::str::from_utf8(bytes).ok()?;
    let document = roxmltree::Document::parse(svg).ok()?;
    let root = document.root_element();
    if let (Some(width), Some(height)) = (
        root.attribute("width").and_then(parse_svg_length),
        root.attribute("height").and_then(parse_svg_length),
    ) {
        return Some((width, height));
    }
    let mut view_box = root
        .attribute("viewBox")?
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|part| !part.is_empty())
        .map(str::parse::<f32>);
    let _min_x = view_box.next()?.ok()?;
    let _min_y = view_box.next()?.ok()?;
    let width = view_box.next()?.ok()?;
    let height = view_box.next()?.ok()?;
    (width > 0. && height > 0.).then_some((width.ceil() as u32, height.ceil() as u32))
}

fn parse_svg_length(value: &str) -> Option<u32> {
    let numeric = value
        .trim()
        .trim_end_matches(|character: char| character.is_ascii_alphabetic() || character == '%');
    let value = numeric.parse::<f32>().ok()?;
    (value.is_finite() && value > 0.).then_some(value.ceil() as u32)
}

fn raster_image_format(format: ImageFormat) -> Option<image::ImageFormat> {
    match format {
        ImageFormat::Png => Some(image::ImageFormat::Png),
        ImageFormat::Jpeg => Some(image::ImageFormat::Jpeg),
        ImageFormat::Webp => Some(image::ImageFormat::WebP),
        ImageFormat::Gif => Some(image::ImageFormat::Gif),
        ImageFormat::Bmp => Some(image::ImageFormat::Bmp),
        ImageFormat::Tiff => Some(image::ImageFormat::Tiff),
        ImageFormat::Ico => Some(image::ImageFormat::Ico),
        ImageFormat::Pnm => Some(image::ImageFormat::Pnm),
        ImageFormat::Svg => None,
    }
}

fn decode_preview_image(
    bytes: &[u8],
    format: image::ImageFormat,
) -> Result<Arc<RenderImage>, ImageCacheError> {
    #[cfg(target_os = "macos")]
    if let Some((width, height, pixels)) =
        platform::decode_image_data_thumbnail(bytes, MAX_PREVIEW_IMAGE_EDGE)
    {
        return render_preview_pixels(width, height, pixels, true);
    }

    let image = if format == image::ImageFormat::Gif {
        let decoder = image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;
        let frame = decoder
            .into_frames()
            .next()
            .transpose()?
            .ok_or_else(|| ImageCacheError::Asset("GIF has no decodable frames".into()))?;
        DynamicImage::ImageRgba8(frame.into_buffer())
    } else {
        let mut decoder =
            image::ImageReader::with_format(Cursor::new(bytes), format).into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        image
    };

    let image = if image.width() > MAX_PREVIEW_IMAGE_EDGE || image.height() > MAX_PREVIEW_IMAGE_EDGE
    {
        image.thumbnail(MAX_PREVIEW_IMAGE_EDGE, MAX_PREVIEW_IMAGE_EDGE)
    } else {
        image
    };
    let width = image.width();
    let height = image.height();
    let pixels = image.into_rgba8().into_raw();
    render_preview_pixels(width, height, pixels, false)
}

fn render_preview_pixels(
    width: u32,
    height: u32,
    bytes: Vec<u8>,
    premultiplied: bool,
) -> Result<Arc<RenderImage>, ImageCacheError> {
    let Some(mut pixels) = image::RgbaImage::from_raw(width, height, bytes) else {
        return Err(ImageCacheError::Asset(
            "Invalid decoded clipboard image dimensions".into(),
        ));
    };
    for pixel in pixels.chunks_exact_mut(4) {
        if premultiplied && pixel[3] > 0 {
            let alpha = pixel[3] as f32 / 255.0;
            for channel in &mut pixel[..3] {
                *channel = (*channel as f32 / alpha).min(255.0) as u8;
            }
        }
        pixel.swap(0, 2);
    }

    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipboardSortMode {
    Recent,
    Frequent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipboardFilterMode {
    All,
    Favorites,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HistoryLimit {
    Limited(usize),
    Unlimited,
}
impl HistoryLimit {
    fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "50" => Some(Self::Limited(50)),
            "100" => Some(Self::Limited(100)),
            "200" => Some(Self::Limited(200)),
            "unlimited" => Some(Self::Unlimited),
            _ => None,
        }
    }
    fn value(self) -> String {
        match self {
            Self::Limited(value) => value.to_string(),
            Self::Unlimited => "unlimited".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ImagePayload {
    Disk(PathBuf),
    Inline(Arc<[u8]>),
}

impl ImagePayload {
    fn read_bytes(&self) -> Option<Vec<u8>> {
        match self {
            Self::Disk(path) => fs::read(path).ok(),
            Self::Inline(bytes) => Some(bytes.to_vec()),
        }
    }
}

#[derive(Clone, Debug)]
pub enum ClipboardContent {
    Text(Arc<str>),
    Image {
        format: ImageFormat,
        payload: ImagePayload,
        size: usize,
        hash: u64,
        id: u64,
    },
    Files(Arc<[PathBuf]>),
}
impl ClipboardContent {
    pub fn size(&self) -> usize {
        match self {
            Self::Text(value) => value.len(),
            Self::Image { size, .. } => *size,
            Self::Files(paths) => paths.iter().map(|path| path.as_os_str().len()).sum(),
        }
    }
    pub fn searchable_text(&self) -> String {
        match self {
            Self::Text(value) => value.to_string(),
            Self::Image { format, .. } => format!("image {}", format.extension()),
            Self::Files(paths) => paths
                .iter()
                .map(|path| path.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text(a), Self::Text(b)) => a == b,
            (
                Self::Image {
                    id: a,
                    size: sa,
                    hash: ha,
                    ..
                },
                Self::Image {
                    id: b,
                    size: sb,
                    hash: hb,
                    ..
                },
            ) => a == b || (sa == sb && ha == hb),
            (Self::Files(a), Self::Files(b)) => a == b,
            _ => false,
        }
    }
    pub fn to_clipboard_item(&self) -> ClipboardItem {
        match self {
            Self::Text(value) => ClipboardItem::new_string(value.to_string()),
            Self::Image {
                format, payload, ..
            } => {
                let bytes = payload.read_bytes().unwrap_or_default();
                ClipboardItem::new_image(&Image::from_bytes(*format, bytes))
            }
            Self::Files(paths) => ClipboardItem {
                entries: vec![SystemEntry::ExternalPaths(ExternalPaths(
                    paths.iter().cloned().collect(),
                ))],
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipboardFormat {
    PlainText,
    Json,
    Yaml,
    Http,
    Bash,
    Sql,
    Html,
    Xml,
    Markdown,
    Email,
    Jwt,
    Pdf,
    Word,
    Spreadsheet,
    Presentation,
    Image,
    Audio,
    Video,
    Archive,
    Code,
    Folder,
    File,
}
impl ClipboardFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlainText => "TEXT",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Http => "HTTP",
            Self::Bash => "BASH",
            Self::Sql => "SQL",
            Self::Html => "HTML",
            Self::Xml => "XML",
            Self::Markdown => "MARKDOWN",
            Self::Email => "EMAIL",
            Self::Jwt => "JWT",
            Self::Pdf => "PDF",
            Self::Word => "WORD",
            Self::Spreadsheet => "SHEET",
            Self::Presentation => "SLIDES",
            Self::Image => "IMAGE",
            Self::Audio => "AUDIO",
            Self::Video => "VIDEO",
            Self::Archive => "ARCHIVE",
            Self::Code => "CODE",
            Self::Folder => "FOLDER",
            Self::File => "FILE",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ClipboardEntry {
    pub content: ClipboardContent,
    pub native: Option<Arc<NativeClipboard>>,
    pub captured_at: u64,
    pub use_count: u64,
    pub format: ClipboardFormat,
    pub is_favorite: bool,
}

pub struct ClipboardSelection {
    pub item: ClipboardItem,
    pub native: Option<Arc<NativeClipboard>>,
}

pub struct ClipboardPlugin {
    entries: Vec<ClipboardEntry>,
    storage: Option<crate::plugin::storage::PluginStorage>,
    query: String,
    history_limit: HistoryLimit,
    sort_mode: ClipboardSortMode,
    filter_mode: ClipboardFilterMode,
    preview_open: bool,
    preview_source: Option<ClipboardPreviewImageSource>,
    preview_assets: HashSet<ClipboardPreviewImageSource>,
    dirty: bool,
    ignored_clipboard: Option<ClipboardContent>,
    last_native_change_count: Option<isize>,
}

impl crate::plugin::api::Plugin for ClipboardPlugin {
    fn manifest(&self) -> crate::plugin::api::PluginManifest {
        crate::plugin::api::PluginManifest {
            id: crate::plugin::PluginId::Clipboard,
            name: "Clipboard",
            version: "0.2.0",
            kind: crate::plugin::api::PluginKind::Hybrid,
            permissions: &[
                crate::plugin::api::PluginPermission::ClipboardRead,
                crate::plugin::api::PluginPermission::ClipboardWrite,
            ],
        }
    }

    fn on_shutdown(&mut self) -> crate::plugin::api::PluginResult {
        self.persist_if_dirty();
        Ok(())
    }
}

impl ClipboardPlugin {
    pub fn qr_scan_source(&self, index: usize) -> Option<crate::qrcode::QrScanSource> {
        use crate::qrcode::QrScanSource;
        let entries = self.current_entries();
        let entry = entries.get(index)?;
        match &entry.content {
            ClipboardContent::Image { payload, .. } => match payload {
                ImagePayload::Disk(path) => Some(QrScanSource::Path(path.clone())),
                ImagePayload::Inline(bytes) => Some(QrScanSource::Bytes(bytes.to_vec())),
            },
            ClipboardContent::Files(paths)
                if paths.len() == 1 && crate::qrcode::is_supported_image_path(&paths[0]) =>
            {
                Some(QrScanSource::Path(paths[0].clone()))
            }
            _ => None,
        }
    }

    pub fn menu_actions(
        &self,
        index: usize,
        i18n: &crate::i18n::I18n,
    ) -> Vec<super::protocol::SearchResult> {
        use super::{
            PluginId,
            protocol::{
                ClipboardAction::*, CommandAction, ResultDetail, ResultKind, ResultTitle,
                SearchResult,
            },
        };
        use crate::i18n::Message;
        let entries = self.current_entries();
        let Some(entry) = entries.get(index) else {
            return vec![];
        };
        let mut actions = vec![
            (Message::PasteEntry, Paste),
            (Message::FavoriteEntry, Favorite),
            (Message::PreviewEntry, Preview),
        ];
        if self.qr_scan_source(index).is_some() {
            actions.push((Message::ScanQrEntry, ScanQr));
        }
        if matches!(entry.content, ClipboardContent::Text(_)) {
            actions.insert(1, (Message::PlainEntry, Plain));
            actions.extend([
                (Message::JsonName, Import(PluginId::Json)),
                (Message::YamlName, Import(PluginId::Yaml)),
                (Message::MarkdownName, Import(PluginId::Markdown)),
                (Message::TranslateName, Import(PluginId::Translate)),
                (Message::CodecName, Import(PluginId::Codec)),
            ]);
        }
        actions
            .into_iter()
            .map(|(label, action)| SearchResult {
                title: ResultTitle::Menu(i18n.text(label).into()),
                detail: ResultDetail::Literal(i18n.clipboard_format_label(entry.format).into()),
                kind: ResultKind::QuickAction,
                icon_path: None,
                action: CommandAction::ClipboardAction(action),
            })
            .collect()
    }

    pub fn picker_items(
        &self,
        filter: &str,
        i18n: &crate::i18n::I18n,
    ) -> Vec<super::protocol::SearchResult> {
        use super::protocol::{CommandAction, ResultDetail, ResultKind, ResultTitle, SearchResult};

        let query = filter.trim().to_lowercase();
        let mut entries: Vec<&ClipboardEntry> = self.entries.iter().collect();
        entries.sort_by(|left, right| right.captured_at.cmp(&left.captured_at));
        entries
            .into_iter()
            .filter_map(|entry| {
                let text = match &entry.content {
                    ClipboardContent::Text(value) => value.to_string(),
                    ClipboardContent::Files(paths) if !paths.is_empty() => paths
                        .iter()
                        .map(|path| path.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("\n"),
                    _ => return None,
                };
                if !query.is_empty() && !text.to_lowercase().contains(&query) {
                    return None;
                }
                let preview = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if preview.is_empty() {
                    return None;
                }
                Some(SearchResult {
                    title: ResultTitle::Menu(preview),
                    detail: ResultDetail::Literal(i18n.clipboard_format_label(entry.format).into()),
                    kind: ResultKind::QuickAction,
                    icon_path: None,
                    action: CommandAction::PasteIntoInput(text),
                })
            })
            .take(50)
            .collect()
    }

    pub fn matches_launcher_query(query: &str) -> bool {
        let query = query.trim().to_lowercase();
        query.is_empty()
            || ["剪切板", "剪贴板", "clipboard"]
                .iter()
                .any(|keyword| keyword.contains(&query) || query.contains(keyword))
    }
    pub fn load(storage: Option<crate::plugin::storage::PluginStorage>) -> Self {
        let history_limit = storage
            .as_ref()
            .and_then(|s| s.read_text("settings.conf"))
            .as_deref()
            .and_then(HistoryLimit::parse)
            .unwrap_or(HistoryLimit::Limited(100));
        let blobs_dir = storage.as_ref().map(|s| s.root().join("blobs"));
        let mut entries = storage
            .as_ref()
            .and_then(|s| s.read("data.bin"))
            .map(|bytes| decode(&bytes, blobs_dir.as_deref()))
            .unwrap_or_default();
        let mut migrated = false;
        entries.retain_mut(|entry| {
            if let Some(native) = entry.native.as_deref() {
                if !should_keep_native(&entry.content, native) {
                    entry.native = None;
                    migrated = true;
                }
            }
            if let ClipboardContent::Image {
                format,
                payload,
                size,
                hash,
                ..
            } = &mut entry.content
            {
                match payload {
                    ImagePayload::Disk(path) => {
                        if !path.is_file() {
                            migrated = true;
                            return false;
                        }
                    }
                    ImagePayload::Inline(inline_bytes) => {
                        let (new_format, new_bytes) =
                            compress_tiff_if_needed(*format, inline_bytes);
                        *format = new_format;
                        *size = new_bytes.len();
                        *hash = hash_bytes(&new_bytes);
                        if let Some(dir) = blobs_dir.as_deref() {
                            if let Some(path) = write_image_blob(dir, *format, *hash, &new_bytes) {
                                *payload = ImagePayload::Disk(path);
                                migrated = true;
                            }
                        } else if new_format != *format {
                            *payload = ImagePayload::Inline(new_bytes);
                            migrated = true;
                        }
                    }
                }
            }
            true
        });
        let mut plugin = Self {
            entries,
            storage,
            query: String::new(),
            history_limit,
            sort_mode: ClipboardSortMode::Recent,
            filter_mode: ClipboardFilterMode::All,
            preview_open: false,
            preview_source: None,
            preview_assets: HashSet::new(),
            dirty: migrated,
            ignored_clipboard: None,
            last_native_change_count: None,
        };
        plugin.apply_limit();
        plugin.gc_unused_blobs();
        plugin
    }
    pub fn setting_definitions(
        &self,
        i18n: &crate::i18n::I18n,
    ) -> Vec<crate::plugin::settings::SettingDefinition> {
        vec![crate::plugin::settings::SettingDefinition {
            plugin: crate::plugin::PluginId::Clipboard,
            key: "history_limit",
            title: i18n
                .text(crate::i18n::Message::ClipboardHistoryLimit)
                .into(),
            description: i18n
                .text(crate::i18n::Message::ClipboardHistoryLimitDescription)
                .into(),
            options: vec![
                ("50".into(), "50".into()),
                ("100".into(), "100".into()),
                ("200".into(), "200".into()),
                (
                    "unlimited".into(),
                    i18n.text(crate::i18n::Message::ClipboardHistoryUnlimited)
                        .into(),
                ),
            ],
            selected: self.history_limit.value(),
        }]
    }
    pub fn apply_setting(&mut self, key: &str, value: &str) -> bool {
        if key != "history_limit" {
            return false;
        }
        let Some(limit) = HistoryLimit::parse(value) else {
            return false;
        };
        self.history_limit = limit;
        self.close_preview();
        self.apply_limit();
        self.persist();
        self.dirty = false;
        self.persist_settings();
        true
    }
    pub fn set_query(&mut self, query: String) {
        self.query = query;
    }
    #[cfg(test)]
    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    pub fn clear_query(&mut self) {
        self.query.clear();
        self.close_preview();
    }
    pub fn preview_open(&self) -> bool {
        self.preview_open
    }
    pub(crate) fn preview_source(&self) -> Option<ClipboardPreviewImageSource> {
        self.preview_source.clone()
    }
    pub fn open_preview(&mut self, index: usize) {
        self.preview_open = index < self.current_entries().len();
        if !self.preview_open {
            self.preview_source = None;
            return;
        }
        self.update_preview_image(index);
    }
    pub fn close_preview(&mut self) {
        self.preview_open = false;
        self.preview_source = None;
    }
    pub fn update_preview_image(&mut self, index: usize) {
        if !self.preview_open {
            return;
        }
        let source = self
            .current_entries()
            .get(index)
            .and_then(|entry| preview_image_source(entry));

        if source.as_ref() == self.preview_source.as_ref() {
            return;
        }
        self.preview_source = source;
    }
    pub(crate) fn sync_preview_assets(
        &mut self,
        active: Option<&ClipboardPreviewImageSource>,
        mut current_window: Option<&mut Window>,
        cx: &mut App,
    ) {
        let stale: Vec<_> = self
            .preview_assets
            .iter()
            .filter(|source| active != Some(*source))
            .cloned()
            .collect();
        for source in stale {
            self.preview_assets.remove(&source);
            if let Some(Ok(image)) =
                cx.fetch_asset::<AssetLogger<ClipboardPreviewImageAsset>>(&source)
            {
                cx.drop_image(image, current_window.as_deref_mut());
            }
            cx.remove_asset::<AssetLogger<ClipboardPreviewImageAsset>>(&source);
        }
        if let Some(source) = active {
            self.preview_assets.insert(source.clone());
        }
    }
    pub fn leave_page(&mut self, current_window: Option<&mut Window>, cx: &mut App) {
        self.close_preview();
        self.sync_preview_assets(None, current_window, cx);
    }
    pub fn sort_mode(&self) -> ClipboardSortMode {
        self.sort_mode
    }

    pub fn filter_mode(&self) -> ClipboardFilterMode {
        self.filter_mode
    }

    pub fn set_filter_mode(&mut self, mode: ClipboardFilterMode) {
        self.filter_mode = mode;
    }

    pub fn set_sort_mode(&mut self, mode: ClipboardSortMode) {
        self.sort_mode = mode;
    }
    pub fn current_entries(&self) -> Vec<&ClipboardEntry> {
        let query = self.query.trim().to_lowercase();
        let mut entries: Vec<_> = self
            .entries
            .iter()
            .filter(|entry| {
                (self.filter_mode == ClipboardFilterMode::All || entry.is_favorite)
                    && (query.is_empty()
                        || entry
                            .content
                            .searchable_text()
                            .to_lowercase()
                            .contains(&query)
                        || entry.format.label().to_lowercase().contains(&query))
            })
            .collect();
        match self.sort_mode {
            ClipboardSortMode::Recent => entries.sort_by_key(|e| std::cmp::Reverse(e.captured_at)),
            ClipboardSortMode::Frequent => {
                entries.sort_by_key(|e| std::cmp::Reverse((e.use_count, e.captured_at)))
            }
        }
        entries
    }

    pub fn filtered_len(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| self.filter_mode == ClipboardFilterMode::All || entry.is_favorite)
            .count()
    }

    pub fn toggle_favorite(&mut self, index: usize) -> bool {
        let entry_index = {
            let Some(selected) = self.current_entries().get(index).copied() else {
                return false;
            };
            let Some(entry_index) = self
                .entries
                .iter()
                .position(|entry| std::ptr::eq(entry, selected))
            else {
                return false;
            };
            entry_index
        };
        self.entries[entry_index].is_favorite = !self.entries[entry_index].is_favorite;
        self.persist();
        true
    }

    pub fn activate_entry(&mut self, index: usize) -> Option<ClipboardSelection> {
        let entry_index = {
            let selected = *self.current_entries().get(index)?;
            self.entries
                .iter()
                .position(|entry| std::ptr::eq(entry, selected))?
        };
        let entry = &mut self.entries[entry_index];
        entry.use_count = entry.use_count.saturating_add(1);
        let selection = ClipboardSelection {
            item: entry.content.to_clipboard_item(),
            native: entry.native.clone(),
        };
        // Persist on the next clipboard polling pass. Encoding an unlimited
        // history, especially one containing images, must not block paste.
        self.dirty = true;
        Some(selection)
    }
    /// Returns `true` if the OS clipboard may have changed since the last capture
    /// and should be read; flushes any deferred persistence when unchanged.
    pub fn should_read_clipboard(&mut self) -> bool {
        let change_count = platform::native_clipboard_change_count();
        if change_count.is_some() && change_count == self.last_native_change_count {
            self.persist_if_dirty();
            return false;
        }
        true
    }

    #[cfg(test)]
    pub fn capture_for_test(&mut self, item: ClipboardItem) -> bool {
        self.capture_with_native(item, None, None)
    }

    pub fn capture(&mut self, item: ClipboardItem) -> bool {
        let change_count = platform::native_clipboard_change_count();
        if change_count.is_some() && change_count == self.last_native_change_count {
            self.persist_if_dirty();
            return false;
        }
        if platform::native_clipboard_is_concealed() {
            self.last_native_change_count = change_count;
            self.persist_if_dirty();
            return false;
        }
        let native = platform::read_native_clipboard();
        self.last_native_change_count = change_count;
        self.capture_with_native(item, change_count, native)
    }

    fn capture_with_native(
        &mut self,
        item: ClipboardItem,
        change_count: Option<isize>,
        native: Option<NativeClipboard>,
    ) -> bool {
        let blobs_dir = self.storage.as_ref().map(|s| s.root().join("blobs"));
        let Some(content) = content_from_item(item, blobs_dir.as_deref()) else {
            self.persist_if_dirty();
            return false;
        };
        let native = native.filter(|native| should_keep_native(&content, native));
        if change_count.is_none()
            && self
                .ignored_clipboard
                .as_ref()
                .is_some_and(|ignored| ignored.same_as(&content))
        {
            self.persist_if_dirty();
            return false;
        }
        self.ignored_clipboard = None;
        if content.size() == 0 || content.size() > MAX_ENTRY_BYTES {
            self.persist_if_dirty();
            return false;
        }
        if self
            .entries
            .first()
            .is_some_and(|entry| entry.content.same_as(&content))
        {
            if let Some(native) = native {
                self.entries[0].native = Some(Arc::new(native));
                self.dirty = true;
            }
            self.persist_if_dirty();
            return false;
        }
        let (use_count, is_favorite) = self
            .entries
            .iter()
            .find(|entry| entry.content.same_as(&content))
            .map_or((1, false), |entry| {
                (entry.use_count.saturating_add(1), entry.is_favorite)
            });
        self.entries
            .retain(|entry| !entry.content.same_as(&content));
        self.entries.insert(
            0,
            ClipboardEntry {
                format: detect_format(&content),
                content,
                native: native.map(Arc::new),
                captured_at: now_seconds(),
                use_count,
                is_favorite,
            },
        );
        self.apply_limit();
        self.gc_unused_blobs();
        self.persist();
        self.dirty = false;
        true
    }
    pub fn clear(&mut self, current_clipboard: Option<ClipboardItem>) {
        self.close_preview();
        self.ignore_item(current_clipboard);
        self.entries.retain(|entry| entry.is_favorite);
        self.gc_unused_blobs();
        self.persist();
        self.dirty = false;
    }
    pub fn ignore_item(&mut self, item: Option<ClipboardItem>) {
        self.last_native_change_count = platform::native_clipboard_change_count();
        self.ignored_clipboard = if self.last_native_change_count.is_some() {
            None
        } else {
            item.and_then(|item| content_from_item(item, None))
        };
    }
    fn gc_unused_blobs(&self) {
        let Some(blobs_dir) = self.storage.as_ref().map(|s| s.root().join("blobs")) else {
            return;
        };
        let Ok(read_dir) = fs::read_dir(&blobs_dir) else {
            return;
        };
        let live: HashSet<&Path> = self
            .entries
            .iter()
            .filter_map(|entry| match &entry.content {
                ClipboardContent::Image {
                    payload: ImagePayload::Disk(path),
                    ..
                } => Some(path.as_path()),
                _ => None,
            })
            .collect();
        for dir_entry in read_dir.flatten() {
            let path = dir_entry.path();
            if path.is_file() && !live.contains(path.as_path()) {
                let _ = fs::remove_file(path);
            }
        }
    }
    fn apply_limit(&mut self) {
        if let HistoryLimit::Limited(limit) = self.history_limit {
            let mut history_entries = 0;
            self.entries.retain(|entry| {
                if entry.is_favorite {
                    true
                } else {
                    history_entries += 1;
                    history_entries <= limit
                }
            });
        }
    }
    fn persist(&self) {
        if let Some(storage) = &self.storage {
            let _ = storage.write_atomic("data.bin", &encode(&self.entries));
        }
    }
    fn persist_if_dirty(&mut self) {
        if self.dirty {
            self.persist();
            self.dirty = false;
        }
    }
    fn persist_settings(&self) {
        if let Some(storage) = &self.storage {
            let _ = storage.write_text_atomic("settings.conf", &self.history_limit.value());
        }
    }
}

fn content_from_item(item: ClipboardItem, blobs_dir: Option<&Path>) -> Option<ClipboardContent> {
    let entries: Vec<_> = item.into_entries().collect();
    for entry in &entries {
        if let SystemEntry::ExternalPaths(paths) = entry {
            if !paths.paths().is_empty() {
                return Some(ClipboardContent::Files(
                    paths.paths().iter().cloned().collect(),
                ));
            }
        }
    }
    for entry in &entries {
        if let SystemEntry::Image(image) = entry {
            let (format, bytes) = compress_tiff_if_needed(image.format(), image.bytes());
            let size = bytes.len();
            let hash = hash_bytes(&bytes);
            let payload = blobs_dir
                .and_then(|dir| write_image_blob(dir, format, hash, &bytes))
                .map_or(ImagePayload::Inline(bytes), ImagePayload::Disk);
            return Some(ClipboardContent::Image {
                format,
                payload,
                size,
                hash,
                id: image.id,
            });
        }
    }
    entries.into_iter().find_map(|entry| match entry {
        SystemEntry::String(value) if !value.text.trim().is_empty() => {
            Some(ClipboardContent::Text(value.text.into()))
        }
        _ => None,
    })
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn write_image_blob(dir: &Path, format: ImageFormat, hash: u64, bytes: &[u8]) -> Option<PathBuf> {
    fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("{hash:016x}.{}", format.extension()));
    if !path.is_file() {
        let tmp = dir.join(format!("{hash:016x}.tmp"));
        if fs::write(&tmp, bytes).is_err() || fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(tmp);
            return None;
        }
    }
    Some(path)
}

fn should_keep_native(content: &ClipboardContent, native: &NativeClipboard) -> bool {
    match content {
        ClipboardContent::Image { .. } => false,
        ClipboardContent::Files(_) => true,
        ClipboardContent::Text(_) => native.items.iter().any(|item| {
            item.representations.iter().any(|rep| {
                matches!(
                    rep.type_name.as_str(),
                    "public.html"
                        | "public.rtf"
                        | "com.apple.flat-rtfd"
                        | "Apple Web Archive pasteboard type"
                )
            })
        }),
    }
}

fn compress_tiff_if_needed(format: ImageFormat, bytes: &[u8]) -> (ImageFormat, Arc<[u8]>) {
    if format == ImageFormat::Tiff {
        if let Ok(decoded) = image::load_from_memory_with_format(bytes, image::ImageFormat::Tiff) {
            let mut png_bytes = Vec::new();
            if decoded
                .write_to(&mut Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                .is_ok()
                && png_bytes.len() < bytes.len()
            {
                return (ImageFormat::Png, png_bytes.into());
            }
        }
    }
    (format, bytes.to_vec().into())
}

fn detect_format(content: &ClipboardContent) -> ClipboardFormat {
    match content {
        ClipboardContent::Image { .. } => ClipboardFormat::Image,
        ClipboardContent::Files(paths) => paths
            .first()
            .map_or(ClipboardFormat::File, |path| detect_path_format(path)),
        ClipboardContent::Text(text) => detect_text_format(text),
    }
}
fn detect_text_format(text: &str) -> ClipboardFormat {
    let value = text.trim();
    let lower = value.to_ascii_lowercase();
    if serde_json::from_str::<serde_json::Value>(value).is_ok() {
        ClipboardFormat::Json
    } else if matches!(
        serde_yaml_ng::from_str::<serde_yaml_ng::Value>(value),
        Ok(serde_yaml_ng::Value::Mapping(_)) | Ok(serde_yaml_ng::Value::Sequence(_))
    ) {
        ClipboardFormat::Yaml
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        ClipboardFormat::Http
    } else if value.starts_with("#!")
        || [
            "sudo ", "cd ", "npm ", "cargo ", "curl ", "brew ", "docker ",
        ]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        ClipboardFormat::Bash
    } else if [
        "select ",
        "insert ",
        "update ",
        "delete ",
        "create table",
        "alter table",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
    {
        ClipboardFormat::Sql
    } else if lower.starts_with("<!doctype html") || lower.starts_with("<html") {
        ClipboardFormat::Html
    } else if lower.starts_with("<?xml") {
        ClipboardFormat::Xml
    } else if value
        .lines()
        .any(|line| line.starts_with("# ") || line.starts_with("```"))
    {
        ClipboardFormat::Markdown
    } else if value.matches('.').count() == 2
        && value.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
    {
        ClipboardFormat::Jwt
    } else if value.contains('@') && !value.contains(char::is_whitespace) {
        ClipboardFormat::Email
    } else {
        ClipboardFormat::PlainText
    }
}
fn detect_path_format(path: &Path) -> ClipboardFormat {
    if path.is_dir() {
        return ClipboardFormat::Folder;
    }
    match path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => ClipboardFormat::Pdf,
        "doc" | "docx" | "rtf" | "pages" => ClipboardFormat::Word,
        "xls" | "xlsx" | "csv" | "numbers" => ClipboardFormat::Spreadsheet,
        "ppt" | "pptx" | "key" => ClipboardFormat::Presentation,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tiff" | "heic" => {
            ClipboardFormat::Image
        }
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" => ClipboardFormat::Audio,
        "mp4" | "mov" | "mkv" | "avi" | "webm" => ClipboardFormat::Video,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" => ClipboardFormat::Archive,
        "yaml" | "yml" => ClipboardFormat::Yaml,
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "go" | "java" | "kt" | "swift" | "c"
        | "cpp" | "h" | "css" | "scss" | "toml" => ClipboardFormat::Code,
        _ => ClipboardFormat::File,
    }
}
fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn encode(entries: &[ClipboardEntry]) -> Vec<u8> {
    let mut output = HISTORY_MAGIC.to_vec();
    for entry in entries {
        let (kind, payload) = match &entry.content {
            ClipboardContent::Text(value) => (0, value.as_bytes().to_vec()),
            ClipboardContent::Image {
                format,
                payload: ImagePayload::Inline(bytes),
                ..
            } => {
                let mut value = vec![image_code(*format)];
                value.extend_from_slice(bytes);
                (1, value)
            }
            ClipboardContent::Image {
                format,
                payload: ImagePayload::Disk(path),
                size,
                hash,
                ..
            } => {
                let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let mut value = Vec::with_capacity(1 + 8 + 8 + file_name.len());
                value.push(image_code(*format));
                value.extend_from_slice(&(*size as u64).to_le_bytes());
                value.extend_from_slice(&hash.to_le_bytes());
                value.extend_from_slice(file_name.as_bytes());
                (3, value)
            }
            ClipboardContent::Files(paths) => (
                2,
                paths
                    .iter()
                    .map(|p| p.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("\0")
                    .into_bytes(),
            ),
        };
        let Ok(length) = u32::try_from(payload.len()) else {
            continue;
        };
        let native = entry.native.as_ref().and_then(|value| encode_native(value));
        let native = native.as_deref().unwrap_or_default();
        let Ok(native_length) = u32::try_from(native.len()) else {
            continue;
        };
        output.extend_from_slice(&entry.captured_at.to_le_bytes());
        output.extend_from_slice(&entry.use_count.to_le_bytes());
        output.push(u8::from(entry.is_favorite));
        output.push(kind);
        output.extend_from_slice(&length.to_le_bytes());
        output.extend_from_slice(&payload);
        output.extend_from_slice(&native_length.to_le_bytes());
        output.extend_from_slice(native);
    }
    output
}
fn decode(bytes: &[u8], blobs_dir: Option<&Path>) -> Vec<ClipboardEntry> {
    if bytes.starts_with(HISTORY_MAGIC) {
        decode_entries(&bytes[HISTORY_MAGIC.len()..], true, blobs_dir)
    } else if bytes.starts_with(LEGACY_HISTORY_MAGIC) {
        decode_entries(&bytes[LEGACY_HISTORY_MAGIC.len()..], false, blobs_dir)
    } else {
        Vec::new()
    }
}
fn decode_entries(
    bytes: &[u8],
    includes_favorite: bool,
    blobs_dir: Option<&Path>,
) -> Vec<ClipboardEntry> {
    let mut cursor = Cursor::new(bytes);
    let mut entries = Vec::new();
    while entries.len() < MAX_DECODED_ENTRIES {
        let mut timestamp = [0; 8];
        let mut uses = [0; 8];
        let mut kind = [0; 1];
        let mut length = [0; 4];
        if cursor.read_exact(&mut timestamp).is_err() || cursor.read_exact(&mut uses).is_err() {
            break;
        }
        let is_favorite = if includes_favorite {
            let mut favorite = [0; 1];
            if cursor.read_exact(&mut favorite).is_err() || favorite[0] > 1 {
                break;
            }
            favorite[0] == 1
        } else {
            false
        };
        if cursor.read_exact(&mut kind).is_err() || cursor.read_exact(&mut length).is_err() {
            break;
        }
        let length = u32::from_le_bytes(length) as usize;
        if length > MAX_DECODE_ENTRY_BYTES {
            break;
        }
        let mut payload = vec![0; length];
        if cursor.read_exact(&mut payload).is_err() {
            break;
        }
        let Some(native_length) = read_u32(&mut cursor) else {
            break;
        };
        if native_length as usize > MAX_DECODE_ENTRY_BYTES {
            break;
        }
        let mut native_payload = vec![0; native_length as usize];
        if cursor.read_exact(&mut native_payload).is_err() {
            break;
        }
        let content = match kind[0] {
            0 => String::from_utf8(payload)
                .ok()
                .map(|v| ClipboardContent::Text(v.into())),
            1 if !payload.is_empty() => image_from_code(payload[0]).map(|format| {
                let bytes: Arc<[u8]> = payload[1..].to_vec().into();
                let size = bytes.len();
                let hash = hash_bytes(&bytes);
                ClipboardContent::Image {
                    format,
                    payload: ImagePayload::Inline(bytes),
                    size,
                    hash,
                    id: u64::from_le_bytes(timestamp),
                }
            }),
            3 if payload.len() > 17 => image_from_code(payload[0]).and_then(|format| {
                let dir = blobs_dir?;
                let size = u64::from_le_bytes(payload[1..9].try_into().ok()?) as usize;
                let hash = u64::from_le_bytes(payload[9..17].try_into().ok()?);
                let file_name = std::str::from_utf8(&payload[17..]).ok()?;
                if file_name.is_empty() || file_name.contains('/') || file_name.contains('\\') {
                    return None;
                }
                Some(ClipboardContent::Image {
                    format,
                    payload: ImagePayload::Disk(dir.join(file_name)),
                    size,
                    hash,
                    id: u64::from_le_bytes(timestamp),
                })
            }),
            2 => String::from_utf8(payload).ok().map(|v| {
                ClipboardContent::Files(
                    v.split('\0')
                        .filter(|p| !p.is_empty())
                        .map(PathBuf::from)
                        .collect::<Vec<_>>()
                        .into(),
                )
            }),
            _ => None,
        };
        if let Some(content) = content {
            entries.push(ClipboardEntry {
                format: detect_format(&content),
                content,
                native: decode_native(&native_payload).map(Arc::new),
                captured_at: u64::from_le_bytes(timestamp),
                use_count: u64::from_le_bytes(uses),
                is_favorite,
            });
        }
    }
    entries
}

fn encode_native(native: &NativeClipboard) -> Option<Vec<u8>> {
    let mut output = Vec::new();
    output.extend_from_slice(&u32::try_from(native.items.len()).ok()?.to_le_bytes());
    for item in &native.items {
        output.extend_from_slice(
            &u32::try_from(item.representations.len())
                .ok()?
                .to_le_bytes(),
        );
        for representation in &item.representations {
            let name = representation.type_name.as_bytes();
            output.extend_from_slice(&u32::try_from(name.len()).ok()?.to_le_bytes());
            output.extend_from_slice(name);
            output.extend_from_slice(&u32::try_from(representation.data.len()).ok()?.to_le_bytes());
            output.extend_from_slice(&representation.data);
            if output.len() > MAX_ENTRY_BYTES {
                return None;
            }
        }
    }
    Some(output)
}

fn decode_native(bytes: &[u8]) -> Option<NativeClipboard> {
    if bytes.is_empty() {
        return None;
    }
    let mut cursor = Cursor::new(bytes);
    let item_count = read_u32(&mut cursor)? as usize;
    if item_count > 1024 {
        return None;
    }
    let mut items = Vec::with_capacity(item_count);
    for _ in 0..item_count {
        let representation_count = read_u32(&mut cursor)? as usize;
        if representation_count > 256 {
            return None;
        }
        let mut representations = Vec::with_capacity(representation_count);
        for _ in 0..representation_count {
            let name_length = read_u32(&mut cursor)? as usize;
            if name_length > 1024 {
                return None;
            }
            let mut name = vec![0; name_length];
            cursor.read_exact(&mut name).ok()?;
            let data_length = read_u32(&mut cursor)? as usize;
            if data_length > MAX_DECODE_ENTRY_BYTES || data_length > bytes.len() {
                return None;
            }
            let mut data = vec![0; data_length];
            cursor.read_exact(&mut data).ok()?;
            representations.push(NativeClipboardRepresentation {
                type_name: String::from_utf8(name).ok()?,
                data,
            });
        }
        items.push(NativeClipboardItem { representations });
    }
    (cursor.position() as usize == bytes.len()).then_some(NativeClipboard { items })
}

fn read_u32(cursor: &mut Cursor<&[u8]>) -> Option<u32> {
    let mut bytes = [0; 4];
    cursor.read_exact(&mut bytes).ok()?;
    Some(u32::from_le_bytes(bytes))
}
fn image_code(format: ImageFormat) -> u8 {
    match format {
        ImageFormat::Png => 0,
        ImageFormat::Jpeg => 1,
        ImageFormat::Webp => 2,
        ImageFormat::Gif => 3,
        ImageFormat::Svg => 4,
        ImageFormat::Bmp => 5,
        ImageFormat::Tiff => 6,
        ImageFormat::Ico => 7,
        ImageFormat::Pnm => 8,
    }
}
fn image_from_code(code: u8) -> Option<ImageFormat> {
    Some(match code {
        0 => ImageFormat::Png,
        1 => ImageFormat::Jpeg,
        2 => ImageFormat::Webp,
        3 => ImageFormat::Gif,
        4 => ImageFormat::Svg,
        5 => ImageFormat::Bmp,
        6 => ImageFormat::Tiff,
        7 => ImageFormat::Ico,
        8 => ImageFormat::Pnm,
        _ => return None,
    })
}
