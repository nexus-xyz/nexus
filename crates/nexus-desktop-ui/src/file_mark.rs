//! The mark of a file or a folder by its name, as the Files tab has it. The browser app has one plain icon for every
//! file and one for every folder: the drawings of `file_icons` would be a sixth of its download.

#[cfg(target_family = "wasm")]
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::*;

#[cfg(not(target_family = "wasm"))]
use crate::file_icons::FileIcon;
use crate::palette::Palette;

#[cfg(not(target_family = "wasm"))]
type Icon = FileIcon;
#[cfg(target_family = "wasm")]
type Icon = Lucide;

/// Read once from the name, drawn for the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMark(Icon);

#[cfg(not(target_family = "wasm"))]
impl FileMark {
    /// The file at `path`: a name, or a path.
    pub fn file(path: &str) -> Self {
        Self(FileIcon::file(path))
    }

    /// The folder at `path`, closed.
    pub fn folder(path: &str) -> Self {
        Self(FileIcon::folder(path, false))
    }

    pub fn render(self, size: Pixels, palette: Palette) -> AnyElement {
        img(self.0.asset(palette.dark))
            .flex_none()
            .size(size)
            .into_any_element()
    }
}

#[cfg(target_family = "wasm")]
impl FileMark {
    pub fn file(_: &str) -> Self {
        Self(Lucide::File)
    }

    pub fn folder(_: &str) -> Self {
        Self(Lucide::Folder)
    }

    pub fn render(self, size: Pixels, palette: Palette) -> AnyElement {
        crate::buttons::glyph(self.0, palette.icon)
            .size(size)
            .into_any_element()
    }
}
