//! Images made small enough for Gateway's per-event cap, so a session's screenshots reach the apps.
//!
//! A tool's screenshot is a base64 image inside its result event, and a full-size PNG is often larger than the cap.
//! Before such an event goes without its body, its images are drawn smaller and sent as JPEG, at each size of
//! [`STEPS`] in turn. When even the smallest is too large, images leave the event from the last until it fits, and
//! [`IMAGES_OMITTED`] counts them, so the phone's Summary says how many it could not show
//! (`apps/mobile/src/session-output.ts`). The event keeps the shape of the workbench's `WbEvent`: only `images`
//! changes, and the count is one more field.
//!
//! The same event always gives the same text, so a batch sent again stores nothing twice.

use std::borrow::Cow;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::DynamicImage;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use serde_json::{Map, Value};

/// The longest side and the JPEG quality of each try, largest first.
const STEPS: [(u32, u8); 3] = [(1600, 80), (1024, 70), (640, 60)];
/// How many images left the event. The phone reads it by this name (`apps/mobile/src/session-output.ts`).
pub const IMAGES_OMITTED: &str = "imagesOmitted";

/// `body` with its images smaller, at most `cap` bytes. None: it is not an event with images, or it is too large
/// without them.
pub fn fit(body: &str, cap: usize) -> Option<String> {
    let Ok(Value::Object(event)) = serde_json::from_str(body) else {
        return None;
    };
    let images = match event.get("images") {
        Some(Value::Array(images)) if !images.is_empty() => images,
        _ => return None,
    };
    let fits = |kept: &[Value], omitted: usize| text_of(&event, kept, omitted).filter(|text| text.len() <= cap);
    // Without any image it does not fit either: the text is too large, and no image is worth the work.
    fits(&[], images.len())?;
    // Each image once, already at the first step's size: a 4K screenshot is not held at full size.
    let decoded: Vec<Option<DynamicImage>> = images.iter().map(|image| decode(image, STEPS[0].0)).collect();
    let mut smallest = Vec::new();
    for (side, quality) in STEPS {
        smallest = images
            .iter()
            .zip(&decoded)
            .map(|(original, pixels)| smaller(original, pixels.as_ref(), side, quality))
            .collect();
        if let Some(text) = fits(&smallest, 0) {
            return Some(text);
        }
    }
    while smallest.pop().is_some() {
        if let Some(text) = fits(&smallest, images.len() - smallest.len()) {
            return Some(text);
        }
    }
    None
}

/// The event's text with these images in place of its own, and the count of those left out when there are any.
fn text_of(event: &Map<String, Value>, images: &[Value], omitted: usize) -> Option<String> {
    let mut out = Map::new();
    for (key, value) in event {
        match key.as_str() {
            // As `WbEvent` writes it: no `images` field when there are none.
            "images" if images.is_empty() => {}
            "images" => {
                out.insert(key.clone(), Value::Array(images.to_vec()));
            }
            IMAGES_OMITTED => {}
            _ => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    if omitted > 0 {
        out.insert(IMAGES_OMITTED.into(), omitted.into());
    }
    serde_json::to_string(&out).ok()
}

/// An image's pixels, without transparency, no larger than `side` on its longer side. None: not an image this host
/// reads.
fn decode(image: &Value, side: u32) -> Option<DynamicImage> {
    if !image["mediaType"].as_str()?.starts_with("image/") {
        return None;
    }
    let bytes = STANDARD.decode(image["data"].as_str()?).ok()?;
    let pixels = image::load_from_memory(&bytes).ok()?;
    Some(DynamicImage::ImageRgb8(within(&pixels, side).to_rgb8()))
}

fn within(pixels: &DynamicImage, side: u32) -> Cow<'_, DynamicImage> {
    if pixels.width().max(pixels.height()) <= side {
        Cow::Borrowed(pixels)
    } else {
        Cow::Owned(pixels.resize(side, side, FilterType::CatmullRom))
    }
}

/// The image as a JPEG at this step, or as it was when that is not smaller or it did not decode.
fn smaller(original: &Value, pixels: Option<&DynamicImage>, side: u32, quality: u8) -> Value {
    let Some(pixels) = pixels else {
        return original.clone();
    };
    let mut jpeg = Vec::new();
    if within(pixels, side)
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, quality))
        .is_err()
    {
        return original.clone();
    }
    let data = STANDARD.encode(&jpeg);
    if data.len() >= original["data"].as_str().map_or(0, str::len) {
        return original.clone();
    }
    let mut image = original.clone();
    image["mediaType"] = "image/jpeg".into();
    image["data"] = data.into();
    image
}

#[cfg(test)]
#[path = "shrink_tests.rs"]
mod tests;
