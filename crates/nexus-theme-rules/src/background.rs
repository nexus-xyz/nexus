//! A theme's background: a pixel scene the app draws itself from two images (the scene and its mask) and a few bounded
//! numbers. A theme still holds no code and no address: the images are named by content hash (`sha256:` and 64
//! lower-case hex digits), and the rules check only that syntax. The server validates the assets.
//!
//! `{ kind: "pixel-scene", scene, mask, size: [w, h], horizon, sky: [colour, ...], clouds, wind }`, every field
//! required, nothing else allowed.

use serde_json::{Map, Value};

use crate::refusal::Refusal;

/// The one kind of background so far.
pub const KIND: &str = "pixel-scene";
/// The keys a background holds, all of them required.
pub const KEYS: &[&str] = &["kind", "scene", "mask", "size", "horizon", "sky", "clouds", "wind"];
/// The art's width in pixels, before any scaling.
pub const WIDTH_MIN: u64 = 64;
pub const WIDTH_MAX: u64 = 512;
/// The art's height in pixels, before any scaling.
pub const HEIGHT_MIN: u64 = 64;
pub const HEIGHT_MAX: u64 = 288;
/// The share of the height where the sky meets the land.
pub const HORIZON_MIN: f64 = 0.2;
pub const HORIZON_MAX: f64 = 0.8;
/// How many sky colours, from the top of the sky to the horizon.
pub const SKY_MIN: usize = 2;
pub const SKY_MAX: usize = 6;
/// Art pixels per second the cloud layer slides.
pub const CLOUDS_MAX: f64 = 4.0;
/// How strongly the grass sways.
pub const WIND_MAX: f64 = 1.0;

/// A pixel scene, as checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Background {
    /// The scene image: `sha256:` and 64 lower-case hex digits.
    pub scene: String,
    /// The mask image, the same form.
    pub mask: String,
    /// `[width, height]` in art pixels.
    pub size: [u64; 2],
    pub horizon: f64,
    /// `#rrggbb`, lower case, top of the sky first.
    pub sky: Vec<String>,
    pub clouds: f64,
    pub wind: f64,
}

/// An asset reference: `sha256:` and 64 lower-case hex digits.
pub fn asset_ok(text: &str) -> bool {
    text.strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// A sky colour: `#rrggbb` (either case), no alpha, no other syntax.
fn sky_colour_ok(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn asset(object: &Map<String, Value>, key: &str) -> Result<String, Refusal> {
    object
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| asset_ok(text))
        .map(str::to_string)
        .ok_or_else(|| Refusal::new("bad_asset", key))
}

fn number(object: &Map<String, Value>, key: &str, min: f64, max: f64, code: &'static str) -> Result<f64, Refusal> {
    object
        .get(key)
        .and_then(Value::as_f64)
        .filter(|n| (min..=max).contains(n))
        .ok_or_else(|| Refusal::new(code, key))
}

fn size(value: Option<&Value>) -> Result<[u64; 2], Refusal> {
    let refused = || Refusal::new("bad_size", "size");
    let list = value
        .and_then(Value::as_array)
        .filter(|list| list.len() == 2)
        .ok_or_else(refused)?;
    let width = list[0].as_u64().filter(|w| (WIDTH_MIN..=WIDTH_MAX).contains(w));
    let height = list[1].as_u64().filter(|h| (HEIGHT_MIN..=HEIGHT_MAX).contains(h));
    match (width, height) {
        (Some(width), Some(height)) => Ok([width, height]),
        _ => Err(refused()),
    }
}

fn sky(value: Option<&Value>) -> Result<Vec<String>, Refusal> {
    let list = value
        .and_then(Value::as_array)
        .filter(|list| (SKY_MIN..=SKY_MAX).contains(&list.len()))
        .ok_or_else(|| Refusal::new("bad_sky", "sky"))?;
    list.iter()
        .enumerate()
        .map(|(at, colour)| {
            colour
                .as_str()
                .filter(|text| sky_colour_ok(text))
                .map(str::to_ascii_lowercase)
                .ok_or_else(|| Refusal::new("bad_sky", format!("sky.{at}")))
        })
        .collect()
}

/// A background from untrusted JSON, or the first reason it is not one: `bad_background` (not an object, an unknown
/// field, a kind other than [`KIND`]), then each field in [`KEYS`] order: `bad_asset`, `bad_size`, `bad_horizon`,
/// `bad_sky`, `bad_motion`. A missing field is refused as a wrong one.
pub fn parse(value: &Value) -> Result<Background, Refusal> {
    let object = value.as_object().ok_or_else(|| Refusal::new("bad_background", ""))?;
    if let Some(extra) = object.keys().find(|key| !KEYS.contains(&key.as_str())) {
        return Err(Refusal::new("bad_background", extra.clone()));
    }
    if object.get("kind").and_then(Value::as_str) != Some(KIND) {
        return Err(Refusal::new("bad_background", "kind"));
    }
    Ok(Background {
        scene: asset(object, "scene")?,
        mask: asset(object, "mask")?,
        size: size(object.get("size"))?,
        horizon: number(object, "horizon", HORIZON_MIN, HORIZON_MAX, "bad_horizon")?,
        sky: sky(object.get("sky"))?,
        clouds: number(object, "clouds", 0.0, CLOUDS_MAX, "bad_motion")?,
        wind: number(object, "wind", 0.0, WIND_MAX, "bad_motion")?,
    })
}

/// A number as stored: a whole one as an integer (`1.0` and `-0.0` become `1` and `0`), so every reader of the JSON,
/// JavaScript included, writes it the same way.
fn number_json(n: f64) -> Value {
    if n.fract() == 0.0 {
        // In range, 0 to 4 at most: the cast is exact.
        Value::from(n as u64)
    } else {
        Value::from(n)
    }
}

/// The background as the server stores it, rebuilt from the parsed values in [`KEYS`] order, sky colours lower-cased.
pub fn to_json(background: &Background) -> Value {
    let mut out = Map::new();
    out.insert("kind".into(), Value::from(KIND));
    out.insert("scene".into(), Value::from(background.scene.clone()));
    out.insert("mask".into(), Value::from(background.mask.clone()));
    out.insert("size".into(), Value::from(background.size.to_vec()));
    out.insert("horizon".into(), number_json(background.horizon));
    out.insert("sky".into(), Value::from(background.sky.clone()));
    out.insert("clouds".into(), number_json(background.clouds));
    out.insert("wind".into(), number_json(background.wind));
    Value::Object(out)
}
