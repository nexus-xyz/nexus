//! The mark of a file or a folder by its name, as the Files tab has it. The browser app has one plain icon for every
//! file and one for every folder: [`crate::platform`] says which icon a place has.

use gpui_kit::*;

use crate::palette::Palette;
use crate::platform::file_glyph::{self, Glyph};

/// Read once from the name, drawn for the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileMark(Glyph);

impl FileMark {
    /// The file at `path`: a name, or a path.
    pub fn file(path: &str) -> Self {
        Self(file_glyph::file(path))
    }

    /// The folder at `path`, closed.
    pub fn folder(path: &str) -> Self {
        Self(file_glyph::folder(path))
    }

    pub fn render(self, size: Pixels, palette: Palette) -> AnyElement {
        file_glyph::draw(self.0, size, palette)
    }
}
