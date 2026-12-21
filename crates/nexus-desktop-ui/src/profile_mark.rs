//! A custom ACP agent's approved artwork, or its initial.

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::*;
use image::{Frame, RgbaImage};
use smallvec::smallvec;
use unicode_segmentation::UnicodeSegmentation;

use crate::{palette::Palette, tokens::radius};

pub fn image(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(smallvec![Frame::new(pixels)]))
}

pub fn mark(name: &str, icon: Option<&Arc<RenderImage>>, size: f32, palette: Palette) -> AnyElement {
    if let Some(icon) = icon {
        return img(icon.clone())
            .size(px(size))
            .flex_none()
            .object_fit(ObjectFit::Contain)
            .into_any_element();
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
    use super::initial;

    #[test]
    fn initial_uppercases_one_grapheme_after_whitespace() {
        assert_eq!(initial("  e\u{301}clair"), "E\u{301}");
        assert_eq!(initial("👩‍💻 agent"), "👩‍💻");
    }
}
