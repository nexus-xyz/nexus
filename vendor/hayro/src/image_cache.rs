// Nexus: cache pixels after decoding and resampling, before placement and blending.
use hayro_interpret::LumaData;
use kurbo::Affine;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::Arc;
use vello_cpu::{Pixmap, peniko::ImageQuality};

const IMAGE_CACHE_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub(super) struct Key {
    pub stream: u128,
    pub target: (u32, u32),
    // Rounded targets can straddle a resampling boundary. Translation never affects it.
    pub linear: [u64; 4],
    pub glyph: bool,
    pub interpolate: bool,
}

#[derive(Clone)]
pub(super) struct Layer {
    pub pixels: Arc<Pixmap>,
    pub capacity: usize,
    pub quality: ImageQuality,
    pub adjustment: Affine,
}

#[derive(Clone)]
pub(super) enum Decoded {
    Raster {
        scale: Affine,
        color: Layer,
        mask: Option<(Affine, Layer)>,
    },
    Stencil(Arc<LumaData>),
}

impl Decoded {
    fn charge(&self) -> usize {
        // Include both index records to bound the number of tiny images.
        let overhead = size_of::<(Key, u64, Decoded)>() + size_of::<(u64, Key)>();
        overhead
            + match self {
                Self::Raster { color, mask, .. } => color.capacity + mask.as_ref().map_or(0, |(_, m)| m.capacity),
                Self::Stencil(s) => s.data.capacity(),
            }
    }
}

#[derive(Default)]
pub(super) struct ImageCache {
    entries: FxHashMap<Key, (u64, Decoded)>,
    ages: BTreeMap<u64, Key>,
    clock: u64,
    bytes: usize,
    #[cfg(test)]
    pub decodes: usize,
    #[cfg(test)]
    disabled: bool,
}

impl ImageCache {
    pub(super) fn get(&mut self, key: Key) -> Option<Decoded> {
        let (age, value) = self.entries.get_mut(&key)?;
        self.ages.remove(age);
        self.clock += 1;
        *age = self.clock;
        self.ages.insert(*age, key);
        Some(value.clone())
    }

    pub(super) fn insert(&mut self, key: Key, value: Decoded) {
        #[cfg(test)]
        if self.disabled {
            return;
        }
        self.insert_under(key, value, IMAGE_CACHE_BYTES);
    }

    fn insert_under(&mut self, key: Key, value: Decoded, limit: usize) {
        let bytes = value.charge();
        if bytes > limit || self.entries.contains_key(&key) {
            return;
        }
        while self.bytes + bytes > limit {
            let (_, oldest) = self.ages.pop_first().unwrap();
            let (_, removed) = self.entries.remove(&oldest).unwrap();
            self.bytes -= removed.charge();
        }
        self.clock += 1;
        self.bytes += bytes;
        self.ages.insert(self.clock, key);
        self.entries.insert(key, (self.clock, value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PixmapSettings, RenderCache, hayro_syntax::Pdf, render};

    fn fixture(image: &str, content: &str) -> Pdf {
        let mut pdf = String::from("%PDF-1.4\n");
        let mut xref = String::from("xref\n0 6\n0000000000 65535 f \n");
        for (i, object) in [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 16 8] /Resources << /XObject << /Im 5 0 R >> >> /Contents 4 0 R >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            format!("<< /Type /XObject /Subtype /Image /Width 1 /Height 1 {image}"),
        ].into_iter().enumerate() {
            xref.push_str(&format!("{:010} 00000 n \n",pdf.len()));
            pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n",i+1));
        }
        let offset = pdf.len();
        pdf.push_str(&format!(
            "{xref}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF"
        ));
        Pdf::new(pdf.into_bytes()).unwrap()
    }

    fn pixels<'a>(pdf: &'a Pdf, cache: &RenderCache<'a>, scale: f32) -> Vec<u8> {
        render(
            &pdf.pages()[0],
            cache,
            &Default::default(),
            &Default::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                ..Default::default()
            },
        )
        .data_as_u8_slice()
        .to_vec()
    }

    #[test]
    fn redraw_reuses_pixels_only_at_the_same_size() {
        let pdf = fixture(
            "/ColorSpace /DeviceRGB /BitsPerComponent 8 /Length 3 >>\nstream\nABC\nendstream",
            "8 0 0 8 0 0 cm /Im Do",
        );
        let cache = RenderCache::new();
        let uncached = RenderCache::new();
        uncached.images.borrow_mut().disabled = true;
        let first = pixels(&pdf, &cache, 1.);
        assert_eq!(&first[..4], &[65, 66, 67, 255]);
        assert_eq!(pixels(&pdf, &cache, 1.), first);
        assert_eq!(cache.images.borrow().decodes, 1);
        let larger = pixels(&pdf, &cache, 2.);
        assert_eq!(cache.images.borrow().decodes, 2);
        assert_eq!(larger, pixels(&pdf, &uncached, 2.));
        assert_eq!(pixels(&pdf, &cache, 1.), pixels(&pdf, &uncached, 1.));
        assert_eq!(cache.images.borrow().decodes, 2);
    }

    #[test]
    fn translated_stencil_uses_current_paint() {
        let pdf = fixture(
            "/ImageMask true /BitsPerComponent 1 /Length 1 >>\nstream\nA\nendstream",
            "8 0 0 8 0 0 cm 1 0 0 rg /Im Do 1 0 0 1 1 0 cm 0 0 1 rg /Im Do",
        );
        let cache = RenderCache::new();
        let row = pixels(&pdf, &cache, 1.);
        assert_eq!(&row[..4], &[255, 0, 0, 255]);
        assert_eq!(&row[32..36], &[0, 0, 255, 255]);
        assert_eq!(cache.images.borrow().decodes, 1);
    }

    #[test]
    fn eviction_preserves_hot_entries_and_skips_oversized_images() {
        let mut cache = ImageCache::default();
        let key = |stream| Key {
            stream,
            target: (1, 1),
            linear: [0; 4],
            glyph: false,
            interpolate: false,
        };
        let value = |n| {
            Decoded::Stencil(Arc::new(LumaData {
                data: vec![0; n],
                width: n as u32,
                height: 1,
                interpolate: false,
                scale_factors: (1., 1.),
            }))
        };
        cache.insert(key(1), value(10));
        let limit = 2 * cache.bytes;
        cache.insert_under(key(2), value(10), limit);
        assert!(cache.get(key(1)).is_some());
        cache.insert_under(key(3), value(10), limit);
        cache.insert_under(key(4), value(limit), limit);
        assert!(cache.get(key(2)).is_none());
        assert!(cache.get(key(4)).is_none());
        assert!(cache.get(key(1)).is_some());
        assert!(cache.get(key(3)).is_some());
        assert_eq!(cache.bytes, limit);
    }
}
