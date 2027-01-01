//! Local QR code decoding built on `image` and `rqrr`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use image::{DynamicImage, GenericImageView, GrayImage, Luma, imageops::FilterType};

#[derive(Clone, Debug)]
pub enum QrScanSource {
    Bytes(Vec<u8>),
    Path(PathBuf),
}

pub fn decode_source(source: QrScanSource) -> Vec<String> {
    match source {
        QrScanSource::Bytes(bytes) => decode_from_bytes(&bytes),
        QrScanSource::Path(path) => decode_from_path(&path),
    }
}

/// Skip automatic QR scanning on very large images to keep background work light.
pub const MAX_AUTO_DECODE_BYTES: usize = 16 * 1024 * 1024;
const MAX_DECODE_EDGE: u32 = 1600;
const QUIET_ZONE_PX: u32 = 24;

pub fn is_supported_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|ext| ext.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff" | "ico" | "pnm"
    )
}

pub fn is_safe_http_url(text: &str) -> bool {
    let text = text.trim();
    !text.contains(char::is_whitespace)
        && reqwest::Url::parse(text).is_ok_and(|url| {
            matches!(url.scheme(), "https" | "http")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
}

pub fn decode_from_path(path: &Path) -> Vec<String> {
    let Ok(meta) = fs::metadata(path) else {
        return vec![];
    };
    if !meta.is_file() || meta.len() as usize > MAX_AUTO_DECODE_BYTES {
        return vec![];
    }
    let Ok(bytes) = fs::read(path) else {
        return vec![];
    };
    decode_from_bytes(&bytes)
}

pub fn decode_from_bytes(bytes: &[u8]) -> Vec<String> {
    if bytes.is_empty() || bytes.len() > MAX_AUTO_DECODE_BYTES {
        return vec![];
    }
    let Ok(image) = image::load_from_memory(bytes) else {
        return vec![];
    };
    decode_dynamic_image(&image)
}

fn decode_dynamic_image(image: &DynamicImage) -> Vec<String> {
    let resized = downscale_if_needed(image);
    let gray = to_luma_on_white(&resized);

    let results = decode_luma(&gray);
    if !results.is_empty() {
        return results;
    }

    let padded = add_white_border(&gray, QUIET_ZONE_PX);
    let results = decode_luma(&padded);
    if !results.is_empty() {
        return results;
    }

    let inverted = invert_luma(&gray);
    let results = decode_luma(&inverted);
    if !results.is_empty() {
        return results;
    }

    let inverted_padded = add_white_border(&inverted, QUIET_ZONE_PX);
    decode_luma(&inverted_padded)
}

fn downscale_if_needed(image: &DynamicImage) -> DynamicImage {
    let (width, height) = image.dimensions();
    if width.max(height) <= MAX_DECODE_EDGE {
        return image.clone();
    }
    image.resize(MAX_DECODE_EDGE, MAX_DECODE_EDGE, FilterType::Triangle)
}

/// Composite RGBA onto a white background before converting to grayscale so
/// transparent QR PNGs do not turn into black-on-black blocks.
fn to_luma_on_white(image: &DynamicImage) -> GrayImage {
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut gray = GrayImage::new(width, height);
    for (x, y, pixel) in rgba.enumerate_pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = u32::from(a);
        let inv = 255 - alpha;
        let cr = (u32::from(r) * alpha + 255 * inv) / 255;
        let cg = (u32::from(g) * alpha + 255 * inv) / 255;
        let cb = (u32::from(b) * alpha + 255 * inv) / 255;
        let luma = ((cr * 299 + cg * 587 + cb * 114) / 1000) as u8;
        gray.put_pixel(x, y, Luma([luma]));
    }
    gray
}

fn add_white_border(image: &GrayImage, border: u32) -> GrayImage {
    let (width, height) = image.dimensions();
    let mut padded = GrayImage::from_pixel(width + border * 2, height + border * 2, Luma([255]));
    for (x, y, pixel) in image.enumerate_pixels() {
        padded.put_pixel(x + border, y + border, *pixel);
    }
    padded
}

fn invert_luma(image: &GrayImage) -> GrayImage {
    let (width, height) = image.dimensions();
    let mut inverted = GrayImage::new(width, height);
    for (x, y, pixel) in image.enumerate_pixels() {
        inverted.put_pixel(x, y, Luma([255 - pixel.0[0]]));
    }
    inverted
}

fn decode_luma(gray: &GrayImage) -> Vec<String> {
    let mut prepared = rqrr::PreparedImage::prepare(gray.clone());
    let mut decoded = Vec::new();
    for grid in prepared.detect_grids() {
        if let Ok((_, content)) = grid.decode() {
            let trimmed = content.trim();
            if !trimmed.is_empty() && !decoded.iter().any(|existing| existing == trimmed) {
                decoded.push(trimmed.to_owned());
            }
        }
    }
    decoded
}

#[cfg(test)]
pub(crate) fn render_test_qr_png(
    payload: &str,
    quiet_zone: u32,
    invert: bool,
    transparent_bg: bool,
) -> Vec<u8> {
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;

    let code = qrcode::QrCode::new(payload.as_bytes()).expect("encode test qr");
    let modules = code.width() as u32;
    let scale = 6_u32;
    let size = (modules + quiet_zone * 2) * scale;
    let fg = if invert {
        Rgba([255, 255, 255, 255])
    } else {
        Rgba([0, 0, 0, 255])
    };
    let bg = if transparent_bg {
        Rgba([0, 0, 0, 0])
    } else if invert {
        Rgba([0, 0, 0, 255])
    } else {
        Rgba([255, 255, 255, 255])
    };

    let mut img = RgbaImage::from_pixel(size, size, bg);
    for y in 0..modules {
        for x in 0..modules {
            if code[(x as usize, y as usize)] == qrcode::Color::Dark {
                let ox = (x + quiet_zone) * scale;
                let oy = (y + quiet_zone) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        img.put_pixel(ox + dx, oy + dy, fg);
                    }
                }
            }
        }
    }
    let mut bytes = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .expect("encode test qr png");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_standard_qr_png() {
        let png = render_test_qr_png("https://jump1.dev/docs?q=1", 4, false, false);
        assert_eq!(decode_from_bytes(&png), vec!["https://jump1.dev/docs?q=1"]);
    }

    #[test]
    fn decodes_qr_without_quiet_zone() {
        let png = render_test_qr_png("hello jump1", 0, false, false);
        assert_eq!(decode_from_bytes(&png), vec!["hello jump1"]);
    }

    #[test]
    fn decodes_inverted_dark_mode_qr() {
        let png = render_test_qr_png("dark-mode-secret", 2, true, false);
        assert_eq!(decode_from_bytes(&png), vec!["dark-mode-secret"]);
    }

    #[test]
    fn decodes_transparent_background_qr() {
        let png = render_test_qr_png("transparent-bg", 4, false, true);
        assert_eq!(decode_from_bytes(&png), vec!["transparent-bg"]);
    }

    #[test]
    fn returns_empty_for_plain_image_and_invalid_bytes() {
        assert!(decode_from_bytes(b"not an image").is_empty());
        let plain = image::RgbImage::from_pixel(64, 64, image::Rgb([240, 240, 240]));
        let mut bytes = Vec::new();
        DynamicImage::ImageRgb8(plain)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        assert!(decode_from_bytes(&bytes).is_empty());
    }
}
