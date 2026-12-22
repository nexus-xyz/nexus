use std::{
    fs::OpenOptions,
    io::{self, Cursor, Read},
    path::Path,
    sync::{Arc, OnceLock},
};

use image::{ImageFormat, ImageReader, Limits, RgbaImage};
use resvg::{tiny_skia, usvg};

pub(super) const MAX_BYTES: usize = 256 * 1024;
const RASTER_SIDE: u32 = 96;

#[derive(Clone, Default)]
pub enum IconPreview {
    #[default]
    Absent,
    Ready(ProfileIcon),
    Unavailable(&'static str),
}

#[derive(Clone)]
pub struct ProfileIcon {
    pub(super) bytes: Arc<[u8]>,
    pub(super) pixels: Arc<RgbaImage>,
}

impl IconPreview {
    pub(super) fn load(path: Option<&Path>) -> Self {
        let Some(path) = path else {
            return Self::Absent;
        };
        match read(path).and_then(|bytes| {
            let pixels = decode(path, &bytes).ok_or("The icon could not be decoded.")?;
            Ok(ProfileIcon {
                bytes: bytes.into(),
                pixels: Arc::new(pixels),
            })
        }) {
            Ok(icon) => Self::Ready(icon),
            Err(error) => Self::Unavailable(error),
        }
    }

    pub fn notice(&self) -> Option<&'static str> {
        match self {
            Self::Unavailable(message) => Some(message),
            _ => None,
        }
    }

    pub fn pixels(&self) -> Option<&RgbaImage> {
        match self {
            Self::Ready(icon) => Some(&icon.pixels),
            _ => None,
        }
    }

    /// Only persist bytes the person saw. A changed source needs a new preview.
    pub(super) fn freeze(&self, path: Option<&Path>) -> Result<Option<Arc<[u8]>>, ()> {
        let Self::Ready(icon) = self else {
            return Ok(None);
        };
        let path = path.ok_or(())?;
        let bytes = read(path).map_err(|_| ())?;
        if bytes.as_slice() != icon.bytes.as_ref() || decode(path, &bytes).is_none() {
            return Err(());
        }
        Ok(Some(bytes.into()))
    }
}

fn read(path: &Path) -> Result<Vec<u8>, &'static str> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(nix::libc::O_NONBLOCK | nix::libc::O_NOCTTY);
    }
    let unreadable = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => "The icon file is missing.",
        _ => "The icon file could not be read.",
    };
    let file = options.open(path).map_err(unreadable)?;
    if !file.metadata().map_err(unreadable)?.is_file() {
        return Err("The icon path must point to a regular file.");
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() > MAX_BYTES {
        return Err("The icon exceeds 256 KiB.");
    }
    Ok(bytes)
}

#[derive(Clone, Copy)]
pub(super) enum Format {
    Svg,
    Png,
}

pub(super) fn format(path: &Path) -> Option<Format> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("svg") {
        Some(Format::Svg)
    } else if ext.eq_ignore_ascii_case("png") {
        Some(Format::Png)
    } else {
        None
    }
}

pub(super) fn decode(path: &Path, bytes: &[u8]) -> Option<RgbaImage> {
    match format(path)? {
        Format::Svg => svg(bytes),
        Format::Png => {
            let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
            let mut limits = Limits::default();
            limits.max_image_width = Some(4096);
            limits.max_image_height = Some(4096);
            limits.max_alloc = Some(64 * 1024 * 1024);
            reader.limits(limits);
            let image = reader.decode().ok()?;
            Some(image.thumbnail(RASTER_SIDE, RASTER_SIDE).into_rgba8())
        }
    }
}

fn svg(bytes: &[u8]) -> Option<RgbaImage> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    let options = usvg::Options {
        // Do not load external files or decode nested images.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        fontdb: FONTS
            .get_or_init(|| {
                let mut fonts = usvg::fontdb::Database::new();
                fonts.load_system_fonts();
                Arc::new(fonts)
            })
            .clone(),
        ..Default::default()
    };
    // Parse plain SVG only. Compressed SVG could expand beyond the source byte cap.
    let tree = usvg::Tree::from_str(std::str::from_utf8(bytes).ok()?, &options).ok()?;
    let size = tree.size();
    let longer_side = size.width().max(size.height());
    let scale = RASTER_SIDE as f32 / longer_side;
    if !scale.is_finite() || tree.root().children().is_empty() {
        return None;
    }
    let side = |length: f32| ((length / longer_side) * RASTER_SIDE as f32).ceil().max(1.) as u32;
    let (width, height) = (side(size.width()), side(size.height()));
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let pixels = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    RgbaImage::from_raw(width, height, pixels)
}
