//! The images a message takes, in Desktop and in the browser: the limits, the size they are sent at, and why one is left
//! out. The rules and the words are the Nexus app's (`chat/images.tsx`), so every app takes and refuses the same images.

use std::io::Cursor;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat};

const MB: usize = 1024 * 1024;

/// What Gateway takes in one question (`CHAT_IMAGE_LIMITS`): images, bytes each, bytes in all.
pub const IMAGE_COUNT: usize = 8;
pub const IMAGE_BYTES: usize = 5 * MB;
pub const IMAGE_TOTAL_BYTES: usize = 20 * MB;
/// Longer than this on a side, an image is drawn smaller before it is sent (`SEND_SIDE` in `images.tsx`).
pub const SEND_SIDE: u32 = 2048;
/// The image types a message takes (`IMAGE_TYPES` in `images.tsx`).
pub const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
/// The side of a chip's thumbnail, drawn at up to 4x for sharp displays.
const THUMBNAIL_SIDE: u32 = 64;

pub fn is_image_type(media_type: Option<&str>) -> bool {
    media_type.is_some_and(|media_type| IMAGE_TYPES.contains(&media_type))
}

/// The name and the type of an image from the clipboard, which has no name there.
pub fn pasted(image: &Image) -> (String, &'static str) {
    let media_type = image.format.mime_type();
    let extension = media_type
        .trim_start_matches("image/")
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("png");
    (format!("Pasted image.{extension}"), media_type)
}

/// Why a message with `count` images takes no more, or not `total` bytes of them.
pub fn no_room(count: usize, total: usize) -> Option<String> {
    if count >= IMAGE_COUNT {
        return Some(format!("A message takes at most {IMAGE_COUNT} images."));
    }
    (total > IMAGE_TOTAL_BYTES).then(|| format!("A message's images may total at most {} MB.", IMAGE_TOTAL_BYTES / MB))
}

/// An image as it is sent.
#[derive(Clone)]
pub struct Prepared {
    pub name: String,
    pub media_type: &'static str,
    pub bytes: Vec<u8>,
    /// What its chip shows.
    pub thumbnail: Option<Arc<Image>>,
}

/// One image to send, or why not (`prepareImage` in `images.tsx`). Slow: run it off the UI thread. A GIF goes as it is (it may move); any other image
/// larger than [`SEND_SIDE`] on a side, or than Gateway takes, is drawn smaller in its own type, and as a JPEG when
/// that is still too large.
pub fn prepare(name: &str, media_type: Option<&str>, bytes: &[u8]) -> Result<Prepared, String> {
    let name = if name.is_empty() { "image" } else { name };
    let Some(media_type) = media_type.and_then(|media_type| IMAGE_TYPES.iter().find(|known| **known == media_type))
    else {
        return Err(format!("{name} is not a PNG, JPEG, GIF or WebP image."));
    };
    let mut media_type: &'static str = media_type;
    let decoded = ::image::load_from_memory_with_format(bytes, format_of(media_type))
        .or_else(|_| ::image::load_from_memory(bytes))
        .map_err(|_| format!("{name} is not an image Nexus can read."))?;
    let (width, height) = (decoded.width(), decoded.height());
    let mut sent = bytes.to_vec();
    let too_large = bytes.len() > IMAGE_BYTES || width.max(height) > SEND_SIDE;
    if too_large && media_type != "image/gif" {
        let (w, h) = fitted(width, height, SEND_SIDE);
        let smaller = decoded.resize_exact(w, h, ::image::imageops::FilterType::Lanczos3);
        if let Some(own) = encode(&smaller, media_type, 92) {
            sent = own;
        }
        if sent.len() > IMAGE_BYTES
            && let Some(jpeg) = encode(&smaller, "image/jpeg", 85)
        {
            sent = jpeg;
            media_type = "image/jpeg";
        }
    }
    if sent.len() > IMAGE_BYTES {
        return Err(format!(
            "{name} is too large: an image may be at most {} MB.",
            IMAGE_BYTES / MB
        ));
    }
    Ok(Prepared {
        name: name.to_string(),
        media_type,
        bytes: sent,
        thumbnail: small(&decoded),
    })
}

/// A still preview of a remote attachment. Reject unsupported formats and oversized
/// dimensions before decoding. The original always remains available to download.
pub fn attachment_preview(media_type: &str, bytes: &[u8]) -> Option<(Arc<Image>, u32, u32)> {
    attachment_still(media_type, bytes, 768)
}

/// Use the original pixel dimensions in the viewer. Keep the same validation as the smaller card.
pub fn attachment_full(media_type: &str, bytes: &[u8]) -> Option<(Arc<Image>, u32, u32)> {
    attachment_still(media_type, bytes, 8192)
}

fn attachment_still(media_type: &str, bytes: &[u8], side: u32) -> Option<(Arc<Image>, u32, u32)> {
    if !is_image_type(Some(media_type)) || bytes.len() > IMAGE_BYTES {
        return None;
    }
    let format = format_of(media_type);
    if ::image::guess_format(bytes).ok()? != format {
        return None;
    }
    let reader = ::image::ImageReader::with_format(Cursor::new(bytes), format);
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || u64::from(w) * u64::from(h) > 12_000_000 {
        return None;
    }
    let mut reader = ::image::ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = ::image::Limits::default();
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let frame = reader.decode().ok()?;
    let (width, height) = fitted(w, h, side);
    let still = if (width, height) == (w, h) {
        frame
    } else {
        frame.resize_exact(width, height, ::image::imageops::FilterType::Triangle)
    };
    let png = encode(&still, "image/png", 0)?;
    Some((Arc::new(Image::from_bytes(ImageFormat::Png, png)), width, height))
}

/// The thumbnail of a kept image. `None`: its bytes do not read as `media_type`.
pub fn thumbnail(media_type: &str, bytes: &[u8]) -> Option<Arc<Image>> {
    let decoded = ::image::load_from_memory_with_format(bytes, format_of(media_type)).ok()?;
    small(&decoded)
}

fn small(decoded: &::image::DynamicImage) -> Option<Arc<Image>> {
    let (w, h) = fitted(decoded.width(), decoded.height(), THUMBNAIL_SIDE);
    encode(
        &decoded.resize_exact(w, h, ::image::imageops::FilterType::Triangle),
        "image/png",
        0,
    )
    .map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png)))
}

/// Fitted to `side` on its longer side, keeping its shape, never larger (`fitted` in `images.tsx`).
pub fn fitted(width: u32, height: u32, side: u32) -> (u32, u32) {
    let scale = (side as f64 / width.max(height).max(1) as f64).min(1.);
    (
        ((width as f64 * scale).round() as u32).max(1),
        ((height as f64 * scale).round() as u32).max(1),
    )
}

fn format_of(media_type: &str) -> ::image::ImageFormat {
    match media_type {
        "image/jpeg" => ::image::ImageFormat::Jpeg,
        "image/gif" => ::image::ImageFormat::Gif,
        "image/webp" => ::image::ImageFormat::WebP,
        _ => ::image::ImageFormat::Png,
    }
}

fn encode(image: &::image::DynamicImage, media_type: &str, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    match media_type {
        "image/jpeg" => {
            let encoder = ::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
            image.to_rgb8().write_with_encoder(encoder).ok()?;
        }
        "image/webp" => {
            let encoder = ::image::codecs::webp::WebPEncoder::new_lossless(&mut out);
            image.to_rgba8().write_with_encoder(encoder).ok()?;
        }
        _ => image
            .write_to(&mut Cursor::new(&mut out), ::image::ImageFormat::Png)
            .ok()?,
    }
    Some(out)
}

#[cfg(test)]
mod attachment_tests {
    use super::*;

    #[test]
    fn previews_validate_the_declared_format_and_limit_dimensions() {
        let png = |width, height| encode(&::image::DynamicImage::new_rgba8(width, height), "image/png", 0).unwrap();
        let original = png(1280, 640);
        let (_, w, h) = attachment_preview("image/png", &original).expect("thumbnail");
        assert_eq!((w, h), (768, 384));
        let (_, w, h) = attachment_full("image/png", &original).expect("full resolution");
        assert_eq!((w, h), (1280, 640));
        assert!(attachment_full("image/png", &png(8193, 1)).is_none());
        assert!(attachment_full("image/jpeg", &original).is_none());
        assert!(attachment_preview("image/jpeg", &original).is_none());
        assert!(attachment_preview("image/svg+xml", &original).is_none());
        assert!(attachment_preview("image/png", &original[..12]).is_none());
        assert!(attachment_preview("image/png", &png(8193, 1)).is_none());
    }
}
