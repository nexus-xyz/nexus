//! A custom ACP agent's approved artwork, or its initial.

use std::{collections::VecDeque, sync::Arc};

use gpui_kit::prelude::*;
use gpui_kit::*;
use image::{Frame, RgbaImage};
use sha2::{Digest, Sha256};
use smallvec::smallvec;
use unicode_segmentation::UnicodeSegmentation;

use crate::{palette::Palette, tokens::radius};

const IMAGE_CACHE_CAPACITY: usize = 128;

#[derive(Clone, Debug)]
pub struct ProfileImage {
    key: [u8; 32],
    pixels: Arc<RgbaImage>,
}

impl PartialEq for ProfileImage {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

pub fn image(pixels: RgbaImage) -> ProfileImage {
    let mut hash = Sha256::new();
    hash.update(pixels.width().to_le_bytes());
    hash.update(pixels.height().to_le_bytes());
    hash.update(pixels.as_raw());
    ProfileImage {
        key: hash.finalize().into(),
        pixels: Arc::new(pixels),
    }
}

#[derive(Default)]
struct Images(VecDeque<([u8; 32], Arc<RenderImage>)>);

impl Global for Images {}

impl Images {
    fn get(&mut self, icon: &ProfileImage) -> (Arc<RenderImage>, Option<Arc<RenderImage>>) {
        if let Some(index) = self.0.iter().position(|(key, _)| *key == icon.key) {
            let entry = self.0.remove(index).expect("the cached image exists");
            let image = entry.1.clone();
            self.0.push_back(entry);
            return (image, None);
        }

        let mut pixels = icon.pixels.as_ref().clone();
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(RenderImage::new(smallvec![Frame::new(pixels)]));
        self.0.push_back((icon.key, image.clone()));
        let evicted = (self.0.len() > IMAGE_CACHE_CAPACITY).then(|| self.0.pop_front().expect("the cache is full").1);
        (image, evicted)
    }
}

pub fn artwork(icon: &ProfileImage, size: f32) -> Img {
    let icon = icon.clone();
    img(ImageSource::Custom(Arc::new(move |window, cx| {
        let (image, evicted) = cx.default_global::<Images>().get(&icon);
        if let Some(evicted) = evicted {
            // The image may already be in the current frame.
            window.defer(cx, |window, cx| cx.drop_image(evicted, Some(window)));
        }
        Some(Ok(image))
    })))
    .size(px(size))
    .flex_none()
    .object_fit(ObjectFit::Contain)
}

pub fn mark(name: &str, icon: Option<&ProfileImage>, size: f32, palette: Palette) -> AnyElement {
    if let Some(icon) = icon {
        return artwork(icon, size).into_any_element();
    }
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(px(radius::INLINE))
        .bg(palette.selected)
        .text_size(px((size * 0.64).round()))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette.muted)
        .child(initial(name))
        .into_any_element()
}

fn initial(name: &str) -> String {
    name.trim_start()
        .graphemes(true)
        .next()
        .unwrap_or_default()
        .to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::{IMAGE_CACHE_CAPACITY, Images, image, initial};
    use image::{Rgba, RgbaImage};

    #[test]
    fn refreshed_profile_images_reuse_the_texture_until_evicted() {
        let pixel = |red| image(RgbaImage::from_pixel(1, 1, Rgba([red, 0, 0, 255])));
        let mut cache = Images::default();
        let (first, _) = cache.get(&pixel(0));
        let (refreshed, _) = cache.get(&pixel(0));
        assert_eq!(first.id, refreshed.id);
        for red in 1..=IMAGE_CACHE_CAPACITY {
            let (_, evicted) = cache.get(&pixel(red as u8));
            if red == IMAGE_CACHE_CAPACITY {
                assert_eq!(evicted.expect("the oldest texture is evicted").id, first.id);
            } else {
                assert!(evicted.is_none());
            }
        }
    }

    #[test]
    fn initial_uppercases_one_grapheme_after_whitespace() {
        assert_eq!(initial("  e\u{301}clair"), "E\u{301}");
        assert_eq!(initial("👩‍💻 agent"), "👩‍💻");
    }
}
