//! The Files tool's PDF preview, as the Nexus app's (`pdf-preview.tsx`): one page at a time,
//! fitted to the pane's width, with Previous, "Page N of M" and Next. The Nexus app draws with PDF.js; this build
//! draws with hayro, a PDF rasterizer in Rust on the CPU. Neither runs a PDF's scripts. A page draws off the UI
//! thread, at the scale `nexus_workbench::output_files::pdf_scale` gives. The page's text goes to screen readers, as
//! PDF.js's `getTextContent` does there: each text run, joined by spaces. Each glyph's box is kept too, in the drawn
//! page's logical pixels, so text can be selected (`reader.rs`), and so are the page's links.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::RenderImage;
use hayro::hayro_interpret::font::GlyphRun;
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::kurbo::Point;
use hayro::hayro_interpret::kurbo::{Affine, BezPath, Rect};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image as PdfImage, ImageDrawProps, InterpreterCache,
    InterpreterSettings, SoftMask, TransformExt, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::dict::keys::{A, ANNOTS, D, DEST, DESTS, KIDS, LIMITS, NAMES, RECT, S, SUBTYPE, URI};
use hayro::hayro_syntax::object::{
    Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, Rect as PdfRect, String as PdfString,
};
use hayro::hayro_syntax::page::{Page, Pages};
use hayro::hayro_syntax::xref::XRef;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use nexus_workbench::output_files::pdf_scale;

use super::pdf_theme::Theme;

#[path = "pdf_accents.rs"]
mod accents;

/// Pages drawn side by side (one, or a book's two-page spread): each page's image, their size together in logical
/// pixels, the document's page count, their text, each glyph with its box, and their links. Boxes are from the top
/// left of the pages together, so a selection can run from the left page onto the right one.
pub struct Drawn {
    pub sheets: Vec<Sheet>,
    pub size: (f32, f32),
    pub pages: usize,
    pub text: String,
    pub glyphs: Arc<Vec<PageGlyph>>,
    pub blocks: Arc<crate::pdf_blocks::Blocks>,
    pub links: Arc<Vec<PageLink>>,
}

/// One drawn page: its number (from 1), its image, its size in logical pixels, how far from the left it sits, and its
/// scale in logical pixels per point (to place what is in page points on it, as notes are). The image is GPUI's BGRA
/// pixels, as the canvas's drawings are: no PNG for GPUI to decode and cache, and the view lets it go from the GPU once
/// it no longer shows it (`FileView::release_pdf_images`).
#[derive(Clone)]
pub struct Sheet {
    pub page: usize,
    pub image: Arc<RenderImage>,
    pub size: (f32, f32),
    pub left: f32,
    pub scale: f32,
}

/// A glyph in drawing order, with its text, box and font size in logical pixels.
/// The box uses `[left, top, right, bottom]` from the page's top left.
/// It normally spans the advance from the glyph origin. Unusable advances and large overhangs keep the ink edge.
#[derive(Clone, Debug, PartialEq)]
pub struct PageGlyph {
    pub text: String,
    pub rect: [f32; 4],
    pub em: f32,
}

/// A link on a drawn page: its box, as `PageGlyph`'s, and where it goes. A link to a page also says how far down that
/// page it lands, in points from its top as drawn: the top its destination gives (`/XYZ`, `/FitH`, `/FitBH`,
/// `/FitR`), or None for the page's top (`/Fit`, or a destination with no top).
#[derive(Clone, Debug, PartialEq)]
pub struct PageLink {
    pub rect: [f32; 4],
    pub target: LinkTarget,
    pub lands: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    /// A page of the same document, from 1: a table of contents' entries, a reference to a figure or an equation.
    Page(usize),
    /// A web address.
    Web(String),
}

/// Draw page `page` (from 1) of the PDF in `bytes`, `width` logical pixels across on a screen of `ratio` (slow: run
/// it off the UI thread). The error is the reason, for "This PDF could not be displayed."
pub fn draw(bytes: Arc<Vec<u8>>, page: usize, width: f32, ratio: f32) -> Result<Drawn, String> {
    draw_pages(bytes, page, 1, width, ratio, Theme::Light)
}

/// Draw `count` pages from `first` side by side, each fitted to its share of `width`, as `draw` draws one, recoloured
/// for `theme`. Pages past the document's last are left out (a spread whose right page is missing).
pub fn draw_pages(
    bytes: Arc<Vec<u8>>,
    first: usize,
    count: usize,
    width: f32,
    ratio: f32,
    theme: Theme,
) -> Result<Drawn, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let pdf = parse(bytes)?;
        draw_with(&pdf, &RenderCache::new(), first, count, width, ratio, theme)
    }))
    .unwrap_or_else(|_| Err("It could not be read.".into()))
}

pub(crate) fn parse(bytes: Arc<Vec<u8>>) -> Result<Pdf, String> {
    Pdf::new(bytes).map_err(|error| match error {
        hayro::hayro_syntax::LoadPdfError::Decryption(_) => "It is encrypted.".to_string(),
        hayro::hayro_syntax::LoadPdfError::Invalid => "It is not a valid PDF.".to_string(),
    })
}

pub(crate) fn draw_with<'a>(
    pdf: &'a Pdf,
    cache: &RenderCache<'a>,
    first: usize,
    count: usize,
    width: f32,
    ratio: f32,
    theme: Theme,
) -> Result<Drawn, String> {
    let pages = pdf.pages();
    let total = pages.len();
    if first == 0 || first > total {
        return Err(format!("It has no page {first}."));
    }
    let ratio = ratio.clamp(1., 2.);
    let share = width / count.max(1) as f32;
    let (mut sheets, mut texts, mut glyphs, mut links) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let (mut left, mut tallest) = (0f32, 0f32);
    for page in first..(first + count.max(1)).min(total + 1) {
        let sheet = &pages[page - 1];
        let (base_width, base_height) = sheet.render_dimensions();
        let scale = pdf_scale(base_width, base_height, share, ratio);
        let pixels = scale * ratio;
        let pixmap = hayro::render(
            sheet,
            cache,
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: pixels,
                y_scale: pixels,
                bg_color: WHITE,
            },
        );
        let image = super::pdf_engine::bgra(pixmap, theme).ok_or("The page did not draw.")?;
        // From the page's points to the drawn pages' logical pixels, as hayro draws: a box lands on its glyph.
        let start = Affine::translate((f64::from(left), 0.))
            * Affine::scale(f64::from(scale))
            * sheet.initial_transform(true).to_kurbo();
        let (text, page_glyphs) = text_of(sheet, start);
        texts.push(text);
        glyphs.extend(page_glyphs);
        links.extend(links_of(pages, sheet, start));
        let size = (base_width * scale, base_height * scale);
        sheets.push(Sheet {
            page,
            image,
            size,
            left,
            scale,
        });
        left += size.0;
        tallest = tallest.max(size.1);
    }
    Ok(Drawn {
        sheets,
        size: (left, tallest),
        pages: total,
        text: texts
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        blocks: Arc::new(crate::pdf_blocks::Blocks::of(&glyphs)),
        glyphs: Arc::new(glyphs),
        links: Arc::new(links),
    })
}

/// The page's links that go somewhere this viewer can follow: to a page of the document (directly, or by a named
/// destination) or to a web address. `start` places their boxes as `text_of` places glyphs.
pub(super) fn links_of<'a>(pages: &'a Pages<'a>, sheet: &Page<'a>, start: Affine) -> Vec<PageLink> {
    let Some(annotations) = sheet.raw().get::<Array<'a>>(ANNOTS) else {
        return Vec::new();
    };
    let destinations = Destinations::of(pages);
    annotations
        .iter::<Dict<'a>>()
        .filter(|link| link.get::<Name<'_>>(SUBTYPE).as_deref() == Some(b"Link".as_slice()))
        .filter_map(|link| {
            let area = link.get::<PdfRect>(RECT)?;
            let action = link.get::<Dict<'a>>(A);
            let (target, lands) = match action.as_ref().and_then(|action| action.get::<Name<'_>>(S)).as_deref() {
                Some(b"URI") => {
                    let address = action?.get::<PdfString<'_>>(URI)?;
                    let address = std::string::String::from_utf8_lossy(address.as_bytes()).into_owned();
                    (LinkTarget::Web(address), None)
                }
                Some(b"GoTo") | None => {
                    let (page, lands) = destinations.go_to(&link)?;
                    (LinkTarget::Page(page), lands)
                }
                Some(_) => return None,
            };
            let placed = start.transform_rect_bbox(Rect::new(area.x0, area.y0, area.x1, area.y1));
            Some(PageLink {
                rect: [placed.x0 as f32, placed.y0 as f32, placed.x1 as f32, placed.y1 as f32],
                target,
                lands,
            })
        })
        .collect()
}

/// Where the destinations of one document lead: its catalog, for named destinations, and each page's object number.
/// Links and the outline (`pdf_outline.rs`) both go through it.
pub(crate) struct Destinations<'a> {
    pages: &'a Pages<'a>,
    xref: &'a XRef,
    catalog: Dict<'a>,
    numbers: HashMap<ObjectIdentifier, usize>,
}

impl<'a> Destinations<'a> {
    pub(crate) fn of(pages: &'a Pages<'a>) -> Self {
        let xref = pages.xref();
        Self {
            pages,
            xref,
            catalog: xref.get::<Dict<'a>>(xref.root_id()).unwrap_or_default(),
            numbers: pages
                .iter()
                .enumerate()
                .filter_map(|(n, page)| Some((page.raw().obj_id()?, n + 1)))
                .collect(),
        }
    }

    /// The page (from 1) `destination` goes to, and how far down it lands, in points from its top as drawn, when it
    /// gives a top. A destination's top is in its page's own space, y up.
    pub(crate) fn resolve(&self, destination: Object<'a>) -> Option<(usize, Option<f32>)> {
        let (page, top) = page_of(destination, self.xref, &self.catalog, &self.numbers, 0)?;
        let lands = top.and_then(|top| {
            let drawn = self.pages.get(page - 1)?.initial_transform(true).to_kurbo() * Point::new(0., f64::from(top));
            Some((drawn.y as f32).max(0.))
        });
        Some((page, lands))
    }

    /// Where a link annotation or an outline item goes: its `/A` GoTo action's `/D`, else its `/Dest`.
    pub(crate) fn go_to(&self, item: &Dict<'a>) -> Option<(usize, Option<f32>)> {
        let action = item
            .get::<Dict<'a>>(A)
            .filter(|action| action.get::<Name<'_>>(S).as_deref() == Some(b"GoTo".as_slice()));
        match action {
            Some(action) => self.resolve(action.get::<Object<'a>>(D)?),
            None => self.resolve(item.get::<Object<'a>>(DEST)?),
        }
    }
}

/// The page, from 1, a destination goes to, and the top it gives on that page (in the page's space, y up), if any:
/// an explicit one (`[page /XYZ …]`), one under `/D` in a dictionary, or a named one, looked up in the catalog's
/// `/Dests` (PDF 1.1) or its `/Names` tree (LaTeX's hyperref writes these).
fn page_of<'a>(
    destination: Object<'a>,
    xref: &'a XRef,
    catalog: &Dict<'a>,
    numbers: &HashMap<ObjectIdentifier, usize>,
    depth: u8,
) -> Option<(usize, Option<f32>)> {
    if depth > 4 {
        return None;
    }
    let again = |destination| page_of(destination, xref, catalog, numbers, depth + 1);
    match destination {
        Object::Array(explicit) => match explicit.raw_iter().next()? {
            MaybeRef::Ref(page) => Some((*numbers.get(&page.into())?, top_of(&explicit))),
            MaybeRef::NotRef(_) => None,
        },
        Object::Dict(holder) => again(holder.get::<Object<'a>>(D)?),
        Object::Name(name) => again(named(xref, catalog, &name)?),
        Object::String(name) => again(named(xref, catalog, name.as_bytes())?),
        _ => None,
    }
}

/// The top an explicit destination gives: `[page /XYZ left top zoom]`, `[page /FitH top]`, `[page /FitBH top]` or
/// `[page /FitR left bottom right top]`. None for the rest, and for a top left null ("keep the current one").
fn top_of(explicit: &Array<'_>) -> Option<f32> {
    let mut items = explicit.raw_iter().skip(1);
    let MaybeRef::NotRef(Object::Name(kind)) = items.next()? else {
        return None;
    };
    let at = match &*kind {
        b"XYZ" => 1,
        b"FitH" | b"FitBH" => 0,
        b"FitR" => 3,
        _ => return None,
    };
    match items.nth(at)? {
        MaybeRef::NotRef(Object::Number(top)) => Some(top.as_f32()),
        _ => None,
    }
}

/// The named destination `key`: in the catalog's `/Dests`, else in its `/Names` `/Dests` tree, whose kids give the
/// range of keys they hold in `/Limits`.
fn named<'a>(xref: &'a XRef, catalog: &Dict<'a>, key: &[u8]) -> Option<Object<'a>> {
    if let Some(found) = catalog
        .get::<Dict<'a>>(DESTS)
        .and_then(|dests| dests.get::<Object<'a>>(key))
    {
        return Some(found);
    }
    let mut node = catalog.get::<Dict<'a>>(NAMES)?.get::<Dict<'a>>(DESTS)?;
    for _ in 0..32 {
        if let Some(pairs) = node.get::<Array<'a>>(NAMES) {
            let mut items = pairs.raw_iter();
            while let (Some(name), Some(value)) = (items.next(), items.next()) {
                let found = matches!(name, MaybeRef::NotRef(Object::String(ref name)) if name.as_bytes() == key);
                if found {
                    return match value {
                        MaybeRef::Ref(at) => xref.get::<Object<'a>>(at.into()),
                        MaybeRef::NotRef(value) => Some(value),
                    };
                }
            }
            return None;
        }
        node = node.get::<Array<'a>>(KIDS)?.iter::<Dict<'a>>().find(|kid| {
            let Some(limits) = kid.get::<Array<'a>>(LIMITS) else {
                return true;
            };
            let mut ends = limits.iter::<PdfString<'a>>();
            match (ends.next(), ends.next()) {
                (Some(low), Some(high)) => low.as_bytes() <= key && key <= high.as_bytes(),
                _ => true,
            }
        })?;
    }
    None
}

/// The text of the page for a screen reader (its text runs, visible or not, joined by spaces), and each visible glyph
/// with its box, placed by `start`.
pub(super) fn text_of(sheet: &Page<'_>, start: Affine) -> (String, Vec<PageGlyph>) {
    let (text, glyphs, _) = content_of(sheet, start);
    (text, glyphs)
}

/// As `text_of`, and the boxes of what else the page draws (paths and images), `[left, top, right, bottom]` placed as
/// the glyphs are: where a figure's drawing lies, for a link preview to show all of it.
pub(super) fn content_of(sheet: &Page<'_>, start: Affine) -> (String, Vec<PageGlyph>, Vec<[f32; 4]>) {
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        start,
        Rect::new(f64::MIN, f64::MIN, f64::MAX, f64::MAX),
        &cache,
        sheet.xref(),
        InterpreterSettings::default(),
    );
    let mut text = TextRuns::default();
    interpret_page(sheet, &mut context, &mut text);
    accents::compose(&mut text.glyphs);
    let joined = text.runs.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    (joined, text.glyphs, text.ink)
}

/// A hayro device that keeps each glyph run's Unicode text, and each visible glyph's box.
#[derive(Default)]
struct TextRuns {
    runs: Vec<String>,
    glyphs: Vec<PageGlyph>,
    /// The box of each path and image drawn.
    ink: Vec<[f32; 4]>,
    /// The last run was a fill: text both filled and stroked comes as a fill, then the same run as a stroke.
    filled: bool,
}

impl TextRuns {
    fn keep_ink(&mut self, rect: Rect) {
        if rect.x0.is_finite() && rect.y0.is_finite() && rect.x1.is_finite() && rect.y1.is_finite() {
            self.ink
                .push([rect.x0 as f32, rect.y0 as f32, rect.x1 as f32, rect.y1 as f32]);
        }
    }
}

/// The text of a glyph, or none when the font gives no Unicode for it.
fn unicode(glyph: &hayro::hayro_interpret::font::Glyph<'_>) -> Option<String> {
    match glyph.as_unicode()? {
        BfString::Char(char) => Some(char.to_string()),
        BfString::String(string) => Some(string),
    }
}

/// How far above the baseline, in ems, a line's band reaches at most: past the tallest letters (0.72 em) and brackets
/// (0.75 em), short of an accent's own extent (a breve or acute reaches 0.75 to 0.95 em).
const BAND_ABOVE: f64 = 0.74;

/// How far below the baseline, in ems, a line's band reaches at most: a descender (0.2 em) and a bracket (0.25 em).
const BAND_BELOW: f64 = 0.22;

/// The band `(top, bottom)` of an upright glyph on `baseline`, from its run's ink band: the ink band cut to
/// `BAND_ABOVE` and `BAND_BELOW`, so an accent on one letter does not lift the tints of the whole line. Rotated or
/// mirrored text keeps its ink band.
fn line_band(place: Affine, baseline: f64, em: f64, top: f64, bottom: f64) -> (f64, f64) {
    let [a, b, c, d, _, _] = place.as_coeffs();
    let upright = b.abs() <= a.abs() * 1e-3 && c.abs() <= d.abs() * 1e-3 && a > 0. && d < 0.;
    if !upright {
        return (top, bottom);
    }
    let (cut_top, cut_bottom) = (
        top.max(baseline - BAND_ABOVE * em),
        bottom.min(baseline + BAND_BELOW * em),
    );
    // A run wholly outside the band (a raised mark) keeps its ink.
    if cut_top < cut_bottom {
        (cut_top, cut_bottom)
    } else {
        (top, bottom)
    }
}

/// The boxes of a run's glyphs, placed by `props.transform * glyph.transform()` as hayro draws them, and their font
/// size. Across, a glyph normally spans its advance (`pdf_words::box_right`). This preserves gaps where TeX moves
/// the next word without writing a space glyph. A glyph without ink (a space) runs to the next glyph's
/// origin. Up and down, every glyph of the run spans the run's ink, from its highest to its lowest point, cut to
/// `line_band`, so a line is one even band that an accent does not lift. A run with no outline ink (Type3 glyphs)
/// takes a band of the glyph's unit square.
fn boxes(run: &GlyphRun<'_, '_>, transform: Affine) -> Vec<([f32; 4], f32)> {
    use hayro::hayro_interpret::font::Glyph;
    use hayro::hayro_interpret::kurbo::Shape;
    let glyphs = run.glyphs();
    let placed: Vec<Affine> = glyphs.iter().map(|glyph| transform * glyph.transform()).collect();
    let inks: Vec<Option<Rect>> = glyphs
        .iter()
        .zip(&placed)
        .map(|(glyph, place)| match &**glyph {
            Glyph::Outline(outline) => {
                let path = outline.outline();
                (!path.elements().is_empty()).then(|| (*place * path).bounding_box())
            }
            Glyph::Type3(_) => None,
        })
        .collect();
    let (top, bottom) = inks
        .iter()
        .flatten()
        .fold(None, |band: Option<(f64, f64)>, ink| match band {
            Some((top, bottom)) => Some((top.min(ink.y0), bottom.max(ink.y1))),
            None => Some((ink.y0, ink.y1)),
        })
        .unwrap_or_else(|| {
            let unit = placed
                .first()
                .map(|place| place.transform_rect_bbox(Rect::new(0., 0., 1., 1.)))
                .unwrap_or_default();
            (unit.y0, unit.y1)
        });
    (0..glyphs.len())
        .map(|n| {
            let left = placed[n] * Point::ZERO;
            // Outlines are in units of 1/1000 em (`hayro_font::UNITS_PER_EM`).
            let em = placed[n].determinant().abs().sqrt() * 1000.;
            // The band is cut by the em upright: for upright text (the only text cut) the vertical scale alone, so
            // horizontally squeezed text (`Tz`, a condensed matrix) keeps its capitals.
            let em_up = placed[n].as_coeffs()[3].abs() * 1000.;
            let (top, bottom) = line_band(placed[n], left.y, em_up, top, bottom);
            let right = match (inks[n], placed.get(n + 1)) {
                (Some(ink), _) => {
                    let advance = match &*glyphs[n] {
                        Glyph::Outline(outline) => outline.advance_width(),
                        Glyph::Type3(_) => None,
                    };
                    crate::pdf_words::box_right(ink.x1, crate::pdf_words::advance_end(placed[n], advance), em)
                }
                (None, Some(next)) => (*next * Point::ZERO).x,
                (None, None) => left.x + em * 0.25,
            };
            (
                [
                    left.x.min(right) as f32,
                    top as f32,
                    left.x.max(right) as f32,
                    bottom as f32,
                ],
                em as f32,
            )
        })
        .collect()
}

impl<'a> Device<'a> for TextRuns {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, mode: &DrawMode) {
        let texts: Vec<Option<String>> = run.glyphs().iter().map(|glyph| unicode(glyph)).collect();
        let text: String = texts.iter().flatten().map(String::as_str).collect();
        let stroke = matches!(mode, DrawMode::Stroke(_));
        let again = stroke && self.filled && self.runs.last() == Some(&text);
        self.filled = matches!(mode, DrawMode::Fill(_));
        if again {
            return;
        }
        if !matches!(mode, DrawMode::Invisible) {
            for (text, (rect, em)) in texts.into_iter().zip(boxes(run, props.transform)) {
                let Some(text) = text else { continue };
                if text.trim().is_empty()
                    && self
                        .glyphs
                        .last()
                        .is_some_and(|last| crate::pdf_words::swallowed(last, rect))
                {
                    continue;
                }
                self.glyphs.push(PageGlyph { text, rect, em });
            }
        }
        self.runs.push(text);
    }
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        use hayro::hayro_interpret::kurbo::Shape;
        if !matches!(mode, DrawMode::Invisible) && !path.elements().is_empty() {
            self.keep_ink(props.transform.transform_rect_bbox(path.bounding_box()));
        }
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_image(&mut self, image: PdfImage<'a, '_>, props: ImageDrawProps<'a>) {
        let pixels = Rect::new(0., 0., f64::from(image.width()), f64::from(image.height()));
        self.keep_ink(props.transform.transform_rect_bbox(pixels));
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
pub(crate) mod tests {
    use core::prelude::v1::test;

    use super::*;

    /// A PDF of `pages` Letter pages, each a black square, with a correct cross-reference table.
    pub(crate) fn pdf(pages: usize) -> Vec<u8> {
        pdf_of(pages, "0 0 0 rg 100 100 200 200 re f")
    }

    /// A PDF of `pages` Letter pages, each drawn by `stream`, with Helvetica as `/F1`.
    fn pdf_of(pages: usize, stream: &str) -> Vec<u8> {
        pdf_built(pages, stream, "", "")
    }

    /// As `pdf_of`, with `catalog` added to the catalog and `first` to the first page's dictionary. Page `n` (from 1)
    /// is object `1 + 2n`.
    pub(crate) fn pdf_built(pages: usize, stream: &str, catalog: &str, first: &str) -> Vec<u8> {
        pdf_assembled(&vec![stream; pages], catalog, first, "", &[])
    }

    /// A PDF of Letter pages, page `n` (from 0) drawn by `streams[n]`, as `pdf_of`.
    pub(crate) fn pdf_pages(streams: &[&str]) -> Vec<u8> {
        pdf_assembled(streams, "", "", "", &[])
    }

    /// As `pdf_pages`, with `catalog` added to the catalog and `trailer` to the trailer (an `/Info` dictionary).
    pub(crate) fn pdf_described(streams: &[&str], catalog: &str, trailer: &str) -> Vec<u8> {
        pdf_assembled(streams, catalog, "", trailer, &[])
    }

    /// As `pdf_described`, with `objects` after the pages: the first is object `3 + 2 * pages` (an outline's items).
    pub(crate) fn pdf_with_objects(streams: &[&str], catalog: &str, objects: &[String]) -> Vec<u8> {
        pdf_assembled(streams, catalog, "", "", objects)
    }

    fn pdf_assembled(streams: &[&str], catalog: &str, first: &str, trailer: &str, extra: &[String]) -> Vec<u8> {
        let pages = streams.len();
        let mut objects = vec![
            format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {pages} >>",
                (0..pages)
                    .map(|n| format!("{} 0 R", 3 + 2 * n))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
        ];
        for (n, stream) in streams.iter().enumerate() {
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R \
                 /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> \
                 /F2 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> {} >>",
                4 + 2 * n,
                if n == 0 { first } else { "" }
            ));
            objects.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()));
        }
        objects.extend(extra.iter().cloned());
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (n, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", n + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R {trailer} >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    #[test]
    fn a_page_draws_fitted_to_the_width_and_counts_the_pages() {
        let drawn = draw(Arc::new(pdf(3)), 2, 306., 2.).expect("the page draws");
        assert_eq!(drawn.pages, 3);
        assert!((drawn.size.0 - 306.).abs() < 0.01 && (drawn.size.1 - 396.).abs() < 0.01);
        let image = &drawn.sheets[0].image;
        // Twice the logical size on a 2x screen.
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (612, 792));
        // The square is black and the rest white (PDF's origin is at the bottom).
        assert_eq!(rgba_at(image, 200, 792 - 200), [0, 0, 0, 255]);
        assert_eq!(rgba_at(image, 10, 10), [255, 255, 255, 255]);
    }

    /// The colour of pixel `(x, y)` of a drawn page, its BGRA read as RGBA.
    pub(crate) fn rgba_at(image: &RenderImage, x: usize, y: usize) -> [u8; 4] {
        let wide = image.size(0).width.0 as usize;
        let at = (y * wide + x) * 4;
        let bgra = &image.as_bytes(0).expect("one frame")[at..at + 4];
        [bgra[2], bgra[1], bgra[0], bgra[3]]
    }

    #[test]
    fn one_page_at_a_time_draws_in_the_page_theme_too() {
        let drawn = draw_pages(Arc::new(pdf(1)), 1, 1, 306., 2., Theme::Sepia).expect("the page draws");
        let image = &drawn.sheets[0].image;
        let close = |pixel: [u8; 4], hex: u32| {
            let rgb = [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8];
            pixel[..3].iter().zip(rgb).all(|(a, b)| a.abs_diff(b) <= 2) && pixel[3] == 255
        };
        assert!(
            close(rgba_at(image, 200, 792 - 200), Theme::Sepia.ink()),
            "the square in the ink"
        );
        assert!(
            close(rgba_at(image, 10, 10), Theme::Sepia.paper()),
            "the margin in the paper"
        );
    }

    #[test]
    fn a_page_gives_its_text_runs_joined_by_spaces_and_a_page_without_text_none() {
        let stream = "BT /F1 18 Tf 72 700 Td (Quarterly report) Tj 0 -24 Td [(Rev) 120 (enue grew)] TJ ET \
                      BT /F1 12 Tf 3 Tr 72 600 Td (Hidden note) Tj ET \
                      BT /F1 12 Tf 2 Tr 72 500 Td (Outlined) Tj ET";
        let drawn = draw(Arc::new(pdf_of(1, stream)), 1, 306., 1.).expect("the page draws");
        assert_eq!(drawn.text, "Quarterly report Revenue grew Hidden note Outlined");
        assert_eq!(draw(Arc::new(pdf(1)), 1, 306., 1.).expect("the page draws").text, "");
    }

    #[test]
    fn each_visible_glyph_gets_a_box_where_the_page_draws_it() {
        // Letter page (612 x 792 pt) drawn 306 px wide: half a pixel per point. "AB" at 18 pt from (72, 700), y up.
        let stream = "BT /F1 18 Tf 72 700 Td (AB) Tj ET BT /F1 12 Tf 3 Tr 72 600 Td (Hidden) Tj ET";
        let drawn = draw(Arc::new(pdf_of(1, stream)), 1, 306., 1.).expect("the page draws");
        let texts: Vec<&str> = drawn.glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
        assert_eq!(texts, ["A", "B"], "invisible text is not selectable");
        let [left, top, right, bottom] = drawn.glyphs[0].rect;
        // 18 pt at half a pixel per point: 9 px to the em. A and B sit on the baseline and reach cap height (~0.72 em).
        let baseline = (792. - 700.) * 0.5;
        assert!((left - 36.).abs() < 0.5, "starts at x 72 pt: {left}");
        assert!(
            (bottom - baseline).abs() < 0.5,
            "the ink ends on the baseline: {bottom}"
        );
        assert!(
            top < baseline - 5. && top > baseline - 9.,
            "the ink reaches cap height: {top}"
        );
        assert!(
            right > left + 5. && right <= drawn.glyphs[1].rect[0] + 0.01,
            "A ends where its ink ends, at or before B: {right}"
        );
        assert_eq!(drawn.glyphs[0].rect[1], drawn.glyphs[1].rect[1], "one band per run");
        assert!(
            (drawn.glyphs[0].em - 9.).abs() < 0.01,
            "9 px to the em: {}",
            drawn.glyphs[0].em
        );
    }

    #[test]
    fn the_tints_of_a_line_with_accented_capitals_share_the_band_of_a_plain_line() {
        use crate::reader;
        // Helvetica in WinAnsi (`/F2`), 20 pt at half a pixel per point (10 px to the em): a plain line, and a line
        // whose letters carry accents (É and Ã reach about 0.93 em, a plain capital 0.72).
        let stream = "BT /F2 20 Tf 72 700 Td (HelloDad) Tj ET BT /F2 20 Tf 72 600 Td (Hello\\311\\303d) Tj ET";
        let drawn = draw(Arc::new(pdf_of(1, stream)), 1, 306., 1.).expect("the page draws");
        let texts: String = drawn.glyphs.iter().map(|glyph| glyph.text.as_str()).collect();
        assert_eq!(texts, "HelloDadHello\u{c9}\u{c3}d", "the accents read as letters");
        let (plain, accented) = (&drawn.glyphs[..8], &drawn.glyphs[8..]);
        let em = accented[0].em;
        let baseline = (792. - 600.) * 0.5;
        for glyph in accented {
            assert_eq!(
                glyph.rect[1], accented[0].rect[1],
                "one top on the line: {}",
                glyph.text
            );
            assert_eq!(
                glyph.rect[3], accented[0].rect[3],
                "one bottom on the line: {}",
                glyph.text
            );
        }
        assert!(
            accented[0].rect[1] >= baseline - 0.75 * em,
            "the accents' extent is left out of the band: {:?}",
            accented[0].rect
        );
        // The tints of the plain line and of the accented one are the same height, and the accented glyphs still
        // count as hits where their letter is.
        let height = |boxes: &[[f32; 4]]| boxes[0][3] - boxes[0][1];
        let tint = reader::line_boxes(accented, 0, accented.len() - 1);
        let plain_tint = reader::line_boxes(plain, 0, plain.len() - 1);
        assert_eq!(tint.len(), 1);
        assert!(
            (height(&tint) - height(&plain_tint)).abs() < 0.5,
            "{tint:?} vs {plain_tint:?}"
        );
        let hit = reader::glyph_at(accented, accented[6].rect[0] + 1., baseline - 0.3 * em);
        assert_eq!(hit, Some(6), "the Ã still hits on its letter");
    }

    /// A page of four stacked rows of plots, from 92 to 522 points down, and a caption under them.
    const TALL_FIGURE: &str = "0.8 g 100 600 400 100 re f 100 490 400 100 re f 100 380 400 100 re f \
                               100 270 400 100 re f \
                               0 g BT /F1 10 Tf 72 740 Td (Body text above.) Tj ET \
                               BT /F1 10 Tf 72 100 Td (Body text below.) Tj ET \
                               BT /F1 10 Tf 72 250 Td (Figure 1.1 A tall figure.) Tj ET";

    #[test]
    fn the_drawn_paths_of_a_page_give_their_boxes_where_the_page_draws_them() {
        let bytes = Arc::new(pdf_of(1, TALL_FIGURE));
        let pdf = Pdf::new(bytes).expect("the PDF reads");
        let sheet = &pdf.pages()[0];
        let (_, _, ink) = content_of(sheet, sheet.initial_transform(true).to_kurbo());
        // PDF y 600..700 is 92..192 down a 792 point page.
        assert_eq!(ink.len(), 4);
        assert!(
            ink.iter()
                .any(|mark| (mark[1] - 92.).abs() < 0.01 && (mark[3] - 192.).abs() < 0.01),
            "{ink:?}"
        );
    }

    #[test]
    fn a_link_preview_of_a_tall_figures_caption_starts_at_the_top_row_where_a_fixed_share_cut_it() {
        use crate::pdf_preview::band;
        let bytes = Arc::new(pdf_of(1, TALL_FIGURE));
        let pdf = Pdf::new(bytes).expect("the PDF reads");
        let sheet = &pdf.pages()[0];
        let (_, glyphs, ink) = content_of(sheet, sheet.initial_transform(true).to_kurbo());
        let caption = glyphs.iter().find(|glyph| glyph.text == "F").expect("the caption").rect[1];
        let lands = Some(caption - 2.);
        let fixed = band((612., 792.), lands, &glyphs, &[]);
        assert!(fixed[1] > 92., "the fixed share starts below the top row: {fixed:?}");
        let [_, top, _, bottom] = band((612., 792.), lands, &glyphs, &ink);
        assert!((80. ..=92.).contains(&top), "the top row is shown: {top}");
        assert!(
            bottom > caption + 8. && bottom < caption + 40.,
            "and the caption: {bottom}"
        );
    }

    /// Link previews of figure captions in a real book, on every page whose first caption is "Figure 5.1":
    /// `PDF_BENCH=book.pdf cargo test -p nexus-desktop-side -- pdf::tests::real_book_figure_band --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_book_figure_band() {
        use crate::pdf_preview::band;
        let Ok(path) = std::env::var("PDF_BENCH") else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let pdf = Pdf::new(Arc::new(bytes)).expect("the PDF reads");
        for (n, sheet) in pdf.pages().iter().enumerate() {
            let (width, height) = sheet.render_dimensions();
            let (_, glyphs, ink) = content_of(sheet, sheet.initial_transform(true).to_kurbo());
            let opens = |at: usize| {
                let word: String = glyphs[at..]
                    .iter()
                    .flat_map(|glyph| glyph.text.chars())
                    .filter(|char| !char.is_whitespace())
                    .take(9)
                    .collect();
                word == "Figure5.1"
            };
            let Some(first) = (0..glyphs.len()).find(|at| glyphs[*at].text == "F" && opens(*at)) else {
                continue;
            };
            if n < 20 {
                continue;
            }
            let lands = Some(glyphs[first].rect[1] - 2.);
            println!("page {} ({width}x{height}): {} marks", n + 1, ink.len());
            println!("  fixed {:?}", band((width, height), lands, &glyphs, &[]));
            println!("  whole {:?}", band((width, height), lands, &glyphs, &ink));
        }
    }

    /// Each page of `bytes`: its glyphs, the boxes it draws besides text, and its height.
    pub(crate) fn read_pages(bytes: Vec<u8>) -> Vec<(Vec<PageGlyph>, Vec<[f32; 4]>, f32)> {
        let pdf = Pdf::new(Arc::new(bytes)).expect("the PDF reads");
        pdf.pages()
            .iter()
            .map(|sheet| {
                let (_, glyphs, ink) = content_of(sheet, sheet.initial_transform(true).to_kurbo());
                (glyphs, ink, sheet.render_dimensions().1)
            })
            .collect()
    }

    /// The text of a selection from the first glyph of page 1 to the last of page `pages`, as copying gives it.
    fn copied(read: &[(Vec<PageGlyph>, Vec<[f32; 4]>, f32)]) -> String {
        use crate::reader::{Mark, Page, text_across};
        let first = Mark { page: 0, glyph: 0 };
        let last = Mark {
            page: read.len() - 1,
            glyph: read[read.len() - 1].0.len() - 1,
        };
        text_across(first, last, |n| {
            read.get(n).map_or(Page::default(), |(glyphs, ink, height)| Page {
                blocks: None,
                glyphs,
                height: *height,
                ink,
            })
        })
    }

    /// The whole text of `read` as passages anchor to it (`DocText`).
    fn anchored(read: &[(Vec<PageGlyph>, Vec<[f32; 4]>, f32)]) -> crate::pdf_anchor::DocText {
        use crate::pdf_anchor::{DocText, Leaf};
        let indexes: Vec<crate::pdf_find::PageIndex> = read
            .iter()
            .map(|(glyphs, _, _)| crate::pdf_find::PageIndex::of(glyphs))
            .collect();
        DocText::joined(indexes.iter().map(|index| Leaf {
            text: Some(index.folded()),
            lead: index.lead(),
        }))
    }

    const BROKEN: &str = "BT /F1 12 Tf 72 700 Td (Deep networks learn a word hyphen-) Tj ET";

    #[test]
    fn a_word_hyphenated_over_a_page_break_copies_whole_when_the_next_page_opens_with_a_figure_and_its_caption() {
        // A drawing with a label in it, then its caption in a smaller size, then the body that goes on.
        let next = "0.9 g 72 500 300 150 re f 0 g BT /F1 12 Tf 90 560 Td (loss) Tj ET \
                    BT /F1 9 Tf 72 480 Td (Figure 3.1 A shallow network of a few) Tj 0 -11 Td (layers.) Tj ET \
                    BT /F1 12 Tf 72 440 Td (ated and read whole.) Tj 0 -16 Td (A second line.) Tj ET";
        let read = read_pages(pdf_pages(&[BROKEN, next]));
        assert_eq!(
            copied(&read),
            "Deep networks learn a word hyphenated loss Figure 3.1 A shallow network of a few layers. and read whole. A second line."
        );
    }

    #[test]
    fn a_page_that_opens_with_a_capital_after_a_hyphen_keeps_the_hyphen_and_a_new_sentence_is_not_joined() {
        let next = "BT /F1 9 Tf 72 700 Td (Figure 3.1 A caption.) Tj ET BT /F1 12 Tf 72 660 Td (Bayesian methods start here.) Tj ET";
        let read = read_pages(pdf_pages(&[BROKEN, next]));
        assert_eq!(
            copied(&read),
            "Deep networks learn a word hyphen- Figure 3.1 A caption. Bayesian methods start here."
        );
    }

    #[test]
    fn the_documents_text_joins_a_hyphenated_word_over_a_page_break_past_a_header_and_a_caption() {
        let next = "BT /F1 12 Tf 72 760 Td (40 3 Shallow neural networks) Tj ET \
                    BT /F1 9 Tf 72 700 Td (Figure 3.1 A shallow network.) Tj ET \
                    BT /F1 12 Tf 72 660 Td (ated and read whole.) Tj ET";
        let doc = anchored(&read_pages(pdf_pages(&[BROKEN, next])));
        assert!(
            doc.whole()
                .starts_with("deep networks learn a word hyphenated 40 3 shallow neural networks figure 3.1"),
            "{:?}",
            doc.whole()
        );
        assert_eq!(doc.page(1), "deep networks learn a word hyphenated");
        assert!(doc.page(2).ends_with("ated and read whole."));
    }

    #[test]
    fn the_documents_text_joins_a_hyphenated_word_whole_when_the_next_page_opens_with_its_end() {
        let doc = anchored(&read_pages(pdf_pages(&[
            BROKEN,
            "BT /F1 12 Tf 72 700 Td (ated and read whole.) Tj ET",
        ])));
        assert_eq!(doc.whole(), "deep networks learn a word hyphenated and read whole.");
        assert_eq!(doc.page(1), "deep networks learn a word hyphen");
        assert_eq!(doc.page(2), "ated and read whole.");
    }

    /// Words hyphenated over a page break in a real book, and how many of them copying and the document's text join
    /// whole: `PDF_BENCH=book.pdf cargo test -p nexus-desktop-side -- pdf::tests::real_book_hyphen_breaks --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_book_hyphen_breaks() {
        use crate::reader::{self, Mark, Page, text_between};
        let Ok(path) = std::env::var("PDF_BENCH") else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let read = read_pages(bytes);
        let leaf = |n: usize| {
            read.get(n).map_or(Page::default(), |(glyphs, ink, height)| Page {
                blocks: None,
                glyphs,
                height: *height,
                ink,
            })
        };
        let (mut breaks, mut copy_whole, mut doc_whole) = (0, 0, 0);
        let doc = anchored(&read);
        for at in 0..read.len().saturating_sub(1) {
            let glyphs = &read[at].0;
            let running = reader::running_lines(at, leaf);
            let last = reader::lines(glyphs)
                .into_iter()
                .filter(|line| !running.contains(line))
                .max_by(|a, b| glyphs[a.0].rect[1].total_cmp(&glyphs[b.0].rect[1]));
            let Some((first, end)) = last else { continue };
            let line = text_between(glyphs, first, end);
            if !reader::broken(&line) {
                continue;
            }
            breaks += 1;
            let tail = line.split(' ').next_back().unwrap_or_default().to_string();
            let stem = tail.trim_end_matches(['-', '\u{2010}', '\u{ad}']).to_string();
            let from = Mark { page: at, glyph: 0 };
            // Up to two pages on: a page of nothing but a figure may part the word from its end.
            let stop = (at + 2).min(read.len() - 1);
            let to = Mark {
                page: stop,
                glyph: read[stop].0.len().saturating_sub(1),
            };
            let copy = reader::text_across(from, to, leaf);
            // The word whole where the next page has its end; where only a later page has it (a page of a figure
            // between), the hyphen gone and a space not after it. Other line breaks on the pages copy as they read.
            let resume = reader::resumes(leaf(at + 1), &reader::running_lines(at + 1, leaf));
            let copy_ok = match resume {
                reader::Resume::Word(from, to) => {
                    copy.contains(&format!("{stem}{}", text_between(&read[at + 1].0, from, to)))
                }
                _ => !copy.contains(&format!("{tail} ")),
            };
            let doc_ok = !reader::broken(doc.page(at + 1));
            copy_whole += usize::from(copy_ok);
            doc_whole += usize::from(doc_ok);
            let resumed = match resume {
                reader::Resume::Word(from, to) => text_between(&read[at + 1].0, from, to),
                other => format!("{other:?}"),
            };
            println!(
                "page {}: ends {tail:?}, continues {resumed:?}; copy {}, doc {}",
                at + 1,
                if copy_ok { "joined" } else { "NOT joined" },
                if doc_ok { "joined" } else { "NOT joined" }
            );
        }
        println!("{breaks} breaks: copy joins {copy_whole} of {breaks}, the document text {doc_whole} of {breaks}");
    }

    #[test]
    fn a_spread_draws_two_pages_side_by_side_and_places_the_right_pages_glyphs_after_the_left_ones() {
        let stream = "BT /F1 18 Tf 72 700 Td (AB) Tj ET";
        let drawn = draw_pages(Arc::new(pdf_of(3, stream)), 2, 2, 612., 1., Theme::Light).expect("the spread draws");
        let placed: Vec<(usize, f32)> = drawn.sheets.iter().map(|sheet| (sheet.page, sheet.left)).collect();
        assert_eq!(placed, [(2, 0.), (3, 306.)]);
        assert!((drawn.size.0 - 612.).abs() < 0.01 && (drawn.size.1 - 396.).abs() < 0.01);
        assert_eq!(drawn.glyphs.len(), 4);
        assert!(
            (drawn.glyphs[2].rect[0] - (306. + 36.)).abs() < 0.5,
            "the right page's A: {:?}",
            drawn.glyphs[2]
        );
        assert_eq!(drawn.text, "AB AB");
        // The last page alone when its spread has no right page.
        let last = draw_pages(Arc::new(pdf_of(3, stream)), 3, 2, 612., 1., Theme::Light).expect("the last page draws");
        assert_eq!(last.sheets.len(), 1);
    }

    #[test]
    fn a_word_space_made_by_moving_the_next_word_copies_as_a_space_and_a_kern_does_not() {
        // TeX's way: no space glyph, the next word moved along by a third of an em; and a kern inside a word.
        let stream = "BT /F1 18 Tf 72 700 Td [(Shallow) -333 (nets) ( ) (are) 120 (wide)] TJ ET";
        let drawn = draw(Arc::new(pdf_of(1, stream)), 1, 306., 1.).expect("the page draws");
        let last = drawn.glyphs.len() - 1;
        assert_eq!(
            crate::reader::text_between(&drawn.glyphs, 0, last),
            "Shallow nets arewide"
        );
    }

    #[test]
    fn a_pages_links_go_to_pages_directly_by_name_or_to_the_web() {
        let annotations = "/Annots [\
             << /Type /Annot /Subtype /Link /Rect [72 700 172 720] /Dest [5 0 R /XYZ 0 792 null] >> \
             << /Type /Annot /Subtype /Link /Rect [72 600 172 620] /A << /S /GoTo /D (chapter.2) >> >> \
             << /Type /Annot /Subtype /Link /Rect [72 500 172 520] /A << /S /URI /URI (https://udlbook.github.io) >> >> \
             << /Type /Annot /Subtype /Link /Rect [72 400 172 420] /A << /S /GoTo /D (nowhere) >> >> \
             << /Type /Annot /Subtype /Text /Rect [72 300 172 320] >> ]";
        let names = "/Names << /Dests << /Kids [ << /Limits [(a) (d)] /Names [(chapter.2) [5 0 R /Fit]] >> ] >> >>";
        let drawn = draw(Arc::new(pdf_built(2, "", names, annotations)), 1, 306., 1.).expect("the page draws");
        let targets: Vec<&LinkTarget> = drawn.links.iter().map(|link| &link.target).collect();
        assert_eq!(
            targets,
            [
                &LinkTarget::Page(2),
                &LinkTarget::Page(2),
                &LinkTarget::Web("https://udlbook.github.io".into())
            ],
            "a name that leads nowhere, and a note, are no links"
        );
        // Half a pixel per point, y down from the page's top.
        assert_eq!(drawn.links[0].rect, [36., 36., 86., 46.]);
        // The first lands at its page's top (y 792 up is 0 down), the named /Fit one on the page with no top given.
        let lands: Vec<Option<f32>> = drawn.links.iter().map(|link| link.lands).collect();
        assert_eq!(lands, [Some(0.), None, None]);
    }

    #[test]
    fn a_link_lands_where_its_destination_says_down_its_page() {
        let annotations = "/Annots [\
             << /Type /Annot /Subtype /Link /Rect [72 700 172 720] /Dest [5 0 R /XYZ 72 500 0] >> \
             << /Type /Annot /Subtype /Link /Rect [72 600 172 620] /Dest [5 0 R /FitH 200] >> \
             << /Type /Annot /Subtype /Link /Rect [72 500 172 520] /Dest [5 0 R /FitR 0 100 300 400] >> \
             << /Type /Annot /Subtype /Link /Rect [72 400 172 420] /Dest [5 0 R /XYZ null null null] >> ]";
        let drawn = draw(Arc::new(pdf_built(2, "", "", annotations)), 1, 306., 1.).expect("the page draws");
        let lands: Vec<Option<f32>> = drawn.links.iter().map(|link| link.lands).collect();
        // In points down a 792-point page: 792 − 500, 792 − 200, 792 − 400.
        assert_eq!(lands, [Some(292.), Some(592.), Some(392.), None]);
    }

    /// Drawing a page per request (parse, render) against a document kept open, on a real PDF:
    /// `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf::tests::render_bench --ignored --nocapture`.
    /// `PDF_BENCH_EVERY` samples every Nth page (default 10). Without `PDF_BENCH` it does nothing.
    #[test]
    #[ignore]
    fn render_bench() {
        use std::time::Instant;
        let Ok(path) = std::env::var("PDF_BENCH") else {
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("no PDF at {path}");
            return;
        };
        let every: usize = std::env::var("PDF_BENCH_EVERY")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(10);
        let bytes = Arc::new(bytes);
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.;
        let started = Instant::now();
        let pdf = Pdf::new(bytes.clone()).expect("the PDF reads");
        let pages = pdf.pages();
        println!(
            "{path}: {} pages, {:.1} MB; parse + page tree {:.1} ms",
            pages.len(),
            bytes.len() as f64 / 1e6,
            ms(started)
        );
        let sample: Vec<usize> = (1..=pages.len()).step_by(every.max(1)).collect();
        let report_in = |name: &str, unit: &str, mut values: Vec<f64>| {
            values.sort_by(f64::total_cmp);
            let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
            println!(
                "  {name:<44} p50 {:>7.1} {unit}  p95 {:>7.1} {unit}  max {:>7.1} {unit}",
                at(0.5),
                at(0.95),
                at(1.)
            );
        };
        let report = |name: &str, times: Vec<f64>| report_in(name, "ms", times);
        // One page at a time: every draw parses the PDF and renders with a new cache, to GPUI's pixels.
        for (label, width, ratio) in [
            ("1x (612 px wide, 1x screen)", 612., 1.),
            ("2x (612 px wide, 2x screen)", 612., 2.),
        ] {
            let mut total = Vec::new();
            for &page in &sample {
                let since = Instant::now();
                let _ = draw(bytes.clone(), page, width, ratio).expect("the page draws");
                total.push(ms(since));
            }
            println!("one page at a time, {label}:");
            report("draw (parse + render + text + links)", total);
        }
        // Kept open: one parsed document, one render cache, raw pixels; text and links timed apart.
        let cache = RenderCache::new();
        for scale in [1f32, 2., 4.] {
            let (mut render, mut text, mut bytes_per) = (Vec::new(), Vec::new(), Vec::new());
            for &page in &sample {
                let sheet = &pages[page - 1];
                let since = Instant::now();
                let pixmap = hayro::render(
                    sheet,
                    &cache,
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &PixmapSettings {
                        x_scale: scale,
                        y_scale: scale,
                        bg_color: WHITE,
                    },
                );
                render.push(ms(since));
                bytes_per.push(pixmap.data_as_u8_slice().len() as f64 / 1e6);
                let since = Instant::now();
                let start = Affine::scale(f64::from(scale)) * sheet.initial_transform(true).to_kurbo();
                let _ = text_of(sheet, start);
                let _ = links_of(pages, sheet, start);
                text.push(ms(since));
            }
            println!("kept open, {scale}x pixels per point:");
            report("render to raw pixels", render);
            report("glyph boxes + links", text);
            report_in("per page (raw RGBA)", "MB", bytes_per);
        }
        // A page rendered again at the same scale, the second time (what the cache saves on a revisit).
        let since = Instant::now();
        for &page in sample.iter().take(10) {
            let _ = hayro::render(
                &pages[page - 1],
                &cache,
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &PixmapSettings {
                    x_scale: 2.,
                    y_scale: 2.,
                    bg_color: WHITE,
                },
            );
        }
        println!("kept open, 10 pages again at 2x: {:.1} ms each", ms(since) / 10.);
    }

    #[test]
    fn a_bad_file_or_a_missing_page_says_why() {
        assert_eq!(
            draw(Arc::new(b"not a pdf".to_vec()), 1, 300., 1.).err().as_deref(),
            Some("It is not a valid PDF.")
        );
        assert_eq!(
            draw(Arc::new(pdf(1)), 2, 300., 1.).err().as_deref(),
            Some("It has no page 2.")
        );
    }

    mod overprinted_spaces {
        use super::{pdf_pages, read_pages};
        use crate::pdf_find::PageIndex;
        use crate::reader::text_between;

        #[test]
        fn a_space_written_over_a_ligatures_tail_reads_as_no_space() {
            let prefix = "BT /F1 10 Tf 100 700 Td (research fi) Tj ET";
            let end = read_pages(pdf_pages(&[prefix]))[0].0.last().unwrap().rect[2];
            let page = |space: f32, next: f32| {
                format!(
                    "{prefix} BT /F1 10 Tf {space} 700 Td ( ) Tj ET BT /F1 10 Tf {next} 700 Td (ndings are false) Tj ET"
                )
            };
            let pages = read_pages(pdf_pages(&[&page(end - 2., end), &page(end, end + 2.78)]));
            let glyphs = &pages[0].0;
            assert_eq!(glyphs.iter().filter(|g| g.text.trim().is_empty()).count(), 3);
            assert_eq!(PageIndex::of(glyphs).folded(), "research findings are false");
            assert_eq!(text_between(glyphs, 0, glyphs.len() - 1), "research findings are false");
            assert_eq!(PageIndex::of(&pages[1].0).folded(), "research fi ndings are false");
        }
    }
}
