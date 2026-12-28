//! Card words in any script, for the copy `pdf_export.rs` writes. A card's appearance stream shows its words in the
//! standard Helvetica, whose WinAnsi encoding stops at Latin-1: Greek, Cyrillic, CJK or Arabic would be drawn as "?" in
//! every other viewer, although the annotation's `/Contents` keeps them whole.
//!
//! Words Latin-1 can show stay real text (`Tj` in Helvetica), so they can be selected and searched in other viewers.
//! Every other character is drawn as the outline of its glyph, filled as a path, from the first font on this computer
//! that has it. No font program is put into the file, so there is nothing to subset and no font licence to carry along:
//! only the shapes of the letters are written, as a PDF writer does when it "creates outlines". A character that no font
//! here has is written as "?", as before.

use std::cell::OnceCell;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use skrifa::{DrawMemory, Font, GlyphId, PathSink, ScalerFont};

use crate::pdf_export::{ansi_literal, number};

/// Fonts to look in, in this order, by path. The first has the widest coverage of the common scripts, then come the
/// CJK and other fonts each system ships.
const CANDIDATES: &[&str] = &[
    // macOS
    "/Library/Fonts/Arial Unicode.ttf",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
    "/System/Library/Fonts/Supplemental/Songti.ttc",
    "/System/Library/Fonts/GeezaPro.ttc",
    "/System/Library/Fonts/Kohinoor.ttc",
    "/System/Library/Fonts/Apple Symbols.ttf",
    // Linux
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    // Windows
    "C:\\Windows\\Fonts\\arial.ttf",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\YuGothR.ttc",
    "C:\\Windows\\Fonts\\malgun.ttf",
    "C:\\Windows\\Fonts\\seguisym.ttf",
];

/// Fonts that are read the first time a character needs them.
pub(crate) struct Fonts(Vec<(PathBuf, OnceCell<Option<Font>>)>);

#[cfg(test)]
thread_local! {
    /// The fonts a test makes `Fonts::system` return, so that it does not depend on the machine.
    pub(crate) static TEST_FONTS: std::cell::RefCell<Option<Vec<PathBuf>>> = const { std::cell::RefCell::new(None) };
}

impl Fonts {
    pub(crate) fn from_paths(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Fonts(paths.into_iter().map(|path| (path, OnceCell::new())).collect())
    }

    /// The fonts of this computer. Nothing is read until a character needs one.
    pub(crate) fn system() -> Self {
        #[cfg(test)]
        if let Some(paths) = TEST_FONTS.with(|fonts| fonts.borrow().clone()) {
            return Self::from_paths(paths);
        }
        Self::from_paths(CANDIDATES.iter().map(PathBuf::from))
    }

    /// The first font that has a glyph for `c`, and the glyph.
    fn glyph(&self, c: char) -> Option<(&Font, GlyphId)> {
        self.0.iter().find_map(|(path, slot)| {
            let font = slot
                .get_or_init(|| {
                    let bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(std::fs::read(path).ok()?);
                    Font::new(bytes, 0)
                })
                .as_ref()?;
            let glyph = font.charmap().map_unicode(c)?;
            (glyph.to_u32() != 0).then_some((font, glyph))
        })
    }
}

/// What Helvetica shows as it is: printable ASCII and Latin-1's upper half.
fn is_latin1(c: char) -> bool {
    matches!(c, ' '..='~' | '\u{A0}'..='\u{FF}')
}

/// Whether any of `text` is beyond what the card's Helvetica shows.
pub(crate) fn needs_outlines(text: &str) -> bool {
    text.chars().any(|c| c != '\n' && !is_latin1(c))
}

/// Helvetica's advance of `c` in thousandths of an em: the standard metrics for ASCII; for Latin-1's upper half the
/// width of the plain letter it is built on, close enough to place the outlined words that follow.
fn helvetica(c: char) -> f64 {
    const ASCII: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556,
        556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667,
        556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556,
        556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722,
        500, 500, 500, 334, 260, 334, 584,
    ];
    f64::from(match c as u32 {
        code @ 0x20..=0x7E => ASCII[code as usize - 0x20],
        0xA0 => 278,
        0xC0..=0xC5 => 667,
        0xC7 | 0xD0 | 0xD1 => 722,
        0xC8..=0xCB => 667,
        0xCC..=0xCF => 278,
        0xD2..=0xD6 | 0xD8 => 778,
        0xD7 | 0xF7 => 584,
        0xD9..=0xDC => 722,
        0xDD | 0xDE => 667,
        0xDF => 611,
        0xE7 | 0xFD | 0xFF => 500,
        0xEC..=0xEF => 278,
        _ => 556,
    })
}

/// A path sink that writes the outline of one glyph as PDF path operators, scaled and moved to its place.
struct Pen<'a> {
    out: &'a mut String,
    x: f64,
    y: f64,
    scale: f64,
    at: (f32, f32),
}

impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> String {
        format!(
            "{} {}",
            number(self.x + f64::from(x) * self.scale),
            number(self.y + f64::from(y) * self.scale)
        )
    }
}

impl PathSink for Pen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = writeln!(self.out, "{} m", self.p(x, y));
        self.at = (x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let _ = writeln!(self.out, "{} l", self.p(x, y));
        self.at = (x, y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        // A quadratic curve as the cubic with the same shape.
        let (x0, y0) = self.at;
        let third = 2. / 3.;
        let _ = writeln!(
            self.out,
            "{} {} {} c",
            self.p(x0 + third * (cx - x0), y0 + third * (cy - y0)),
            self.p(x + third * (cx - x), y + third * (cy - y)),
            self.p(x, y)
        );
        self.at = (x, y);
    }

    fn curve_to(&mut self, c0x: f32, c0y: f32, c1x: f32, c1y: f32, x: f32, y: f32) {
        let _ = writeln!(self.out, "{} {} {} c", self.p(c0x, c0y), self.p(c1x, c1y), self.p(x, y));
        self.at = (x, y);
    }

    fn close(&mut self) {
        self.out.push_str("h\n");
    }
}

/// A piece of a line, with its width in points.
enum Piece<'a> {
    /// Words Helvetica shows (and "?" for what no font here has).
    Text(String, f64),
    /// One character drawn as its outline.
    Outline(&'a Font, GlyphId, f64),
}

impl Piece<'_> {
    fn width(&self) -> f64 {
        match self {
            Piece::Text(_, width) | Piece::Outline(_, _, width) => *width,
        }
    }
}

/// A unit of wrapping: a word, a space, or one CJK character (a line may break after it).
struct Unit<'a> {
    pieces: Vec<Piece<'a>>,
    space: bool,
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// One character as a piece.
fn piece<'a>(c: char, size: f64, fonts: &'a Fonts) -> Piece<'a> {
    if is_latin1(c) {
        return Piece::Text(c.to_string(), helvetica(c) * size / 1000.);
    }
    match fonts.glyph(c) {
        Some((font, glyph)) => {
            let advance = f64::from(font.glyph_metrics().h_advance(glyph)) / f64::from(font.units_per_em().max(1));
            Piece::Outline(font, glyph, advance * size)
        }
        None => Piece::Text("?".into(), helvetica('?') * size / 1000.),
    }
}

fn units<'a>(paragraph: &str, size: f64, fonts: &'a Fonts) -> Vec<Unit<'a>> {
    let mut units: Vec<Unit<'a>> = Vec::new();
    let mut in_word = false;
    for c in paragraph.chars().filter(|c| *c != '\r') {
        let piece = piece(c, size, fonts);
        if c == ' ' || is_cjk(c) {
            units.push(Unit {
                pieces: vec![piece],
                space: c == ' ',
            });
            in_word = false;
        } else if in_word {
            units.last_mut().expect("a word").pieces.push(piece);
        } else {
            units.push(Unit {
                pieces: vec![piece],
                space: false,
            });
            in_word = true;
        }
    }
    units
}

/// The paragraph's words wrapped to `room` points: lines of pieces.
fn wrap<'a>(paragraph: &str, size: f64, room: f64, fonts: &'a Fonts) -> Vec<Vec<Piece<'a>>> {
    let mut lines: Vec<Vec<Piece<'a>>> = Vec::new();
    let mut line: Vec<Piece<'a>> = Vec::new();
    let mut width = 0.;
    for unit in units(paragraph, size, fonts) {
        let unit_width: f64 = unit.pieces.iter().map(Piece::width).sum();
        if !line.is_empty() && width + unit_width > room {
            lines.push(std::mem::take(&mut line));
            width = 0.;
        }
        if line.is_empty() && unit.space && !lines.is_empty() {
            continue;
        }
        for piece in unit.pieces {
            // A word longer than the card breaks where it must.
            if !line.is_empty() && width + piece.width() > room {
                lines.push(std::mem::take(&mut line));
                width = 0.;
            }
            width += piece.width();
            line.push(piece);
        }
    }
    lines.push(line);
    lines
}

/// The content of a card's words, from the box's left edge `x0` and the first baseline `y`, over `room` points wide and
/// `lines_fit` lines tall, wrapped by measure, in near-black. Its text runs use the font resource `/Helv`; the second
/// value is whether any does.
pub(crate) fn card_text(
    words: &str,
    (x0, y): (f64, f64),
    room: f64,
    lines_fit: usize,
    size: f64,
    fonts: &Fonts,
) -> (String, bool) {
    let mut content = String::from("0.067 0.067 0.075 rg\n");
    let mut uses_text = false;
    let lines: Vec<Vec<Piece>> = words.split('\n').flat_map(|p| wrap(p, size, room, fonts)).collect();
    for (n, line) in lines.iter().take(lines_fit).enumerate() {
        let baseline = y - n as f64 * size * 1.25;
        let mut x = x0;
        let mut run = String::new();
        let mut run_x = x;
        for piece in line {
            match piece {
                Piece::Text(text, width) => {
                    if run.is_empty() {
                        run_x = x;
                    }
                    run.push_str(text);
                    x += width;
                }
                Piece::Outline(font, glyph, width) => {
                    flush(&mut content, &mut run, run_x, baseline, size, &mut uses_text);
                    let scale = size / f64::from(font.units_per_em().max(1));
                    let mut path = String::new();
                    let mut pen = Pen {
                        out: &mut path,
                        x,
                        y: baseline,
                        scale,
                        at: (0., 0.),
                    };
                    let drawn = ScalerFont::unhinted(Font::clone(font), None)
                        .outline(*glyph)
                        .is_some_and(|outline| outline.draw(DrawMemory::Scratch, &mut pen).is_ok());
                    if drawn && !path.is_empty() {
                        content.push_str(&path);
                        content.push_str("f\n");
                    }
                    x += width;
                }
            }
        }
        flush(&mut content, &mut run, run_x, baseline, size, &mut uses_text);
    }
    (content, uses_text)
}

#[cfg(test)]
#[path = "pdf_export_fonts_tests.rs"]
mod tests;

/// Writes the pending Helvetica run as text at `x`.
fn flush(content: &mut String, run: &mut String, x: f64, baseline: f64, size: f64, uses_text: &mut bool) {
    if run.trim().is_empty() {
        run.clear();
        return;
    }
    let _ = writeln!(
        content,
        "BT /Helv {size} Tf {} {} Td {} Tj ET",
        number(x),
        number(baseline),
        ansi_literal(run)
    );
    run.clear();
    *uses_text = true;
}
