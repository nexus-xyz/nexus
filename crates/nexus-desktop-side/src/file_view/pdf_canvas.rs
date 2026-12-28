//! The PDF reader's canvas: every page of the PDF laid out at once (`pdf_layout.rs`) in a scroller, in one column or a book's rows, drawing only the pages near the view through the
//! render thread (`pdf_engine.rs`). Zoom by pinch, by ⌘ or Ctrl with the wheel (both keep the point under the pointer
//! still), or by ⌘+ / ⌘− / ⌘0; Fit width until the person zooms. A PDF opens at the spot, zoom and layout it was last
//! read at (`pdf_reading.rs`), once its pages are laid out. While a sharper drawing is on its way the view shows
//! the nearest one it has, scaled. Drawings past a byte budget are let go, least recently shown first, and their GPU
//! textures freed; every drawing let go otherwise (a theme change, a page drawn again, the view going) is freed too, by
//! the reader itself, never left for GPUI to notice. Every PDF open together keeps under the reader's hard cap
//! (`pdf_memory.rs`): the pages around the view are asked for only while they fit under it, and the pages in view
//! draw smaller should they alone pass it. Text is selected and links followed on the page under the
//! pointer, in its own points. A drag follows the text blocks in reading order (`pdf_blocks.rs`).
//! A drag extends onto later pages, scrolling while the pointer
//! holds at the view's top or bottom edge (until the button is seen up or the window goes inactive, should its release
//! go elsewhere), and copies once every page of it (and the pages around, for their running headers and footers) has
//! its text, with its citation on ⇧⌘C or from the right-click menu. Back returns from a link or a page gone to, to the line the view
//! was on (`pdf_history.rs`). Resting the pointer on a link previews where it goes (`pdf_preview.rs`). Find tints its
//! matches on the pages in view and brings the one it goes to into view (`pdf_find.rs`). The pages, their ground, the
//! selection's and find's tints and the link preview take the page theme (`pdf_theme.rs`); a drawing is kept per
//! theme, and a change of theme lets the others go and draws the pages in view again.

use std::collections::HashMap;

use super::super::pdf::{LinkTarget, PageLink};
use super::super::pdf_engine::{Done, Engine, Key, PageText, TileKey, capped_bucket};
use super::super::pdf_layout::{self as layout, Layout, Spot, Zoom};
use super::super::pdf_preview;
use super::super::reader::{self, Mark};
use super::pdf_memory::{self, Held, Holder, Rank, Slot};
use super::pdf_tiles::{self, Tiles};
use super::pdf_toolbar::TOOLBAR;
use super::*;

mod retention;
mod text_cache;

use retention::AHEAD_SCREENS;

/// Extra pages of text to keep, half on either side of the view. PROVISIONAL.
pub(super) const TEXT_PAGES_KEPT: usize = 12;

/// How often a drag held at the view's edge scrolls it.
const EDGE_TICK: std::time::Duration = std::time::Duration::from_millis((1000. / crate::motion::LOOP_FPS) as u64);

/// How long the pointer rests on a link before its preview shows, and how long a preview stays once the pointer has
/// left both the link and the popover: time to cross from one to the other.
pub(super) const PREVIEW_DELAY: std::time::Duration = crate::motion::HOLD_OFF;
pub(super) const PREVIEW_GRACE: std::time::Duration = crate::motion::UI_LONG;

use pdf_preview::{FOOTER as PREVIEW_CAPTION, PAD as PREVIEW_PAD};

/// The link the pointer rests on: its page (from 0) and its place among that page's links; whether its preview shows
/// (after `PREVIEW_DELAY`), and whether the pointer is on the link and on the popover. The timer shows the preview, or
/// closes it once the pointer has left both.
struct Hover {
    page: usize,
    link: usize,
    shown: bool,
    on_link: bool,
    on_popover: bool,
    _timer: Option<Task<()>>,
}

pub(super) struct Canvas {
    pub(super) engine: Engine,
    sizes: Vec<(f32, f32)>,
    book: bool,
    pub(super) layout: Option<Layout>,
    /// The view width the layout was made for.
    laid_for: f32,
    scroll: ScrollHandle,
    movement: retention::Scroll,
    pub(super) drawing_budget: usize,
    /// Where the view was painted, to place the pointer.
    pub(super) view: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// A spot to bring to the reading line at the next frame, and whether to bring its page across into view too.
    jump: Option<(Spot, bool)>,
    /// The spot last brought to the reading line, and the scroll that shows it: until the view moves it is where the
    /// reader is, the side of a spread included, which the view alone cannot tell when it shows both pages.
    held: Option<(Spot, (f32, f32))>,
    drawings: HashMap<Key, (Arc<RenderImage>, u64)>,
    /// Tiles of the pages in view past the size cap, over their capped drawing (`pdf_tiles.rs`).
    pub(super) tiles: Tiles,
    frame: u64,
    pub(super) texts: HashMap<usize, Arc<PageText>>,
    /// The pages to paint this frame: index, box, and the drawing to show.
    pub(super) shown: Vec<(usize, [f32; 4], Option<Arc<RenderImage>>)>,
    /// The pages in view this frame, and the drawings asked for: those in view, and those around it that fit the cap.
    pub(super) in_view: std::ops::Range<usize>,
    wanted: Vec<Key>,
    /// The page the view shows most of, from 0.
    current: usize,
    /// The selection, from the glyph pressed on to the glyph under the pointer, on the same page or a later or earlier
    /// one; whether the button is down.
    pub(super) selection: Option<(Mark, Mark)>,
    selecting: bool,
    /// Where the pointer is while it drags a selection, and whether the drag is scrolling the view at its edge.
    drag_at: Option<Point<Pixels>>,
    scrolling: bool,
    _scrolling: Option<Task<()>>,
    /// The selection a copy waits on while its pages' text comes, and whether it copies with its citation.
    copying: Option<((Mark, Mark), bool)>,
    /// Keep pages together while Ask waits for the selected words.
    asking: Option<(Mark, Mark)>,
    pressed_link: Option<LinkTarget>,
    /// The link the pointer rests on, and a number each change to it counts up, so a timer set before does nothing.
    hover: Option<Hover>,
    hover_turn: u64,
    /// The drawing a shown preview crops: its page's nearest drawn.
    pub(super) preview: Option<Arc<RenderImage>>,
    /// How many drawings have come back: a page in view is drawn once at a zoom, not again on every paint.
    pub(super) rendered: usize,
    /// Drawings let go outside a frame (a theme change, a page drawn again): the next frame frees them from the GPU
    /// with its window (`FileView::release_pdf_images`).
    pub(super) retired: Vec<Arc<RenderImage>>,
    /// While a drag selects: the window going inactive ends it, its release may never come.
    _activation: Option<Subscription>,
    /// The two-finger double tap: where it goes back to, and its glide (`pdf_smart_zoom.rs`).
    pub(super) smart: pdf_smart_zoom::SmartZoom,
    _answers: Task<()>,
}

impl Canvas {
    /// Lay out again as a book or a column, keeping `spot` on the reading line, its page across in view.
    pub(super) fn relayout(&mut self, book: bool, spot: Spot) {
        self.book = book;
        self.layout = None;
        self.jump = Some((spot, true));
        self.hover = None;
    }

    /// Bring page `page` (from 1) to the top of the view.
    pub(super) fn jump(&mut self, page: usize) {
        self.jump = Some((Spot::top(page), false));
        self.hover = None;
    }

    /// Bring `spot` back into view: its line to the reading line, its page across (Back and Forward).
    pub(super) fn show(&mut self, spot: Spot) {
        self.jump = Some((spot, true));
        self.hover = None;
    }

    pub(super) fn page_count(&self) -> usize {
        self.sizes.len()
    }

    /// Page `page`'s (from 1) height in points, for a place on it as a share of the page (the Notes list, the flags).
    pub(super) fn page_height(&self, page: usize) -> Option<f32> {
        self.sizes.get(page.checked_sub(1)?).map(|size| size.1)
    }

    /// Page `page`'s (from 0) width and height in points.
    pub(super) fn page_size(&self, page: usize) -> Option<[f32; 2]> {
        self.sizes.get(page).map(|size| [size.0, size.1])
    }

    /// Bring the box `[left, top, right, bottom]` (points) of page `page` (from 0) into view, a third of the way down
    /// the view below the toolbar and across in it, unless it shows already there (find). `covered` is what else lies
    /// over the view (the find bar, in the view's pixels): a box under it does not show, and lands below it instead.
    /// Before the layout exists, its page's top. Answers whether the view moves.
    pub(super) fn reveal(
        &mut self,
        page: usize,
        [left, top, right, bottom]: [f32; 4],
        covered: [f32; 4],
        fallback_width: f32,
    ) -> bool {
        const MARGIN: f32 = 24.;
        let Some(placed) = self.layout.as_ref() else {
            self.jump = Some((Spot::top(page + 1), true));
            return true;
        };
        let view = self.view_size(fallback_width);
        let (left, top) = placed.place(page, left, top);
        let (right, bottom) = placed.place(page, right, bottom);
        let under = |x: f32, y: f32| {
            left - x < covered[2] && right - x > covered[0] && top - y < covered[3] && bottom - y > covered[1]
        };
        let (x, y) = self.scrolled();
        // The view shows the pages below the toolbar.
        let inset = placed.inset;
        let down = top >= y + inset + MARGIN && bottom <= y + view.1 - MARGIN;
        let across = left >= x && right <= x + view.0;
        if down && across && !under(x, y) {
            return false;
        }
        let to_x = if across {
            x
        } else {
            ((left + right - view.0) / 2.).clamp(0., (placed.width - view.0).max(0.))
        };
        let mut lands = inset + (view.1 - inset) / 3.;
        if under(to_x, top - lands) {
            lands = covered[3] + MARGIN;
        }
        let to_y = (top - lands).clamp(0., (placed.height - view.1).max(0.));
        if (to_x - x).abs() < 0.5 && (to_y - y).abs() < 0.5 {
            return false;
        }
        self.jump = None;
        self.hover = None;
        self.scroll_to((to_x, to_y));
        true
    }

    /// The link whose preview shows, and its page (from 0).
    pub(super) fn previewed(&self) -> Option<(usize, &PageLink)> {
        let hover = self.hover.as_ref().filter(|hover| hover.shown)?;
        Some((hover.page, self.texts.get(&hover.page)?.links.get(hover.link)?))
    }

    /// How many drawings of page `page` (from 0) are kept.
    #[cfg(test)]
    pub(super) fn drawings_of(&self, page: usize) -> usize {
        self.drawings.keys().filter(|key| key.page == page).count()
    }

    /// Whether a drag selects, and whether it scrolls the view at its edge.
    #[cfg(test)]
    pub(super) fn drag_state(&self) -> (bool, bool) {
        (self.selecting, self.scrolling)
    }

    /// The drawings kept.
    #[cfg(test)]
    pub(super) fn drawn_keys(&self) -> Vec<Key> {
        self.drawings.keys().copied().collect()
    }

    /// The drawings kept, and those shown (a drawing replaced stays shown until the next frame).
    #[cfg(test)]
    pub(super) fn drawn_images(&self) -> Vec<Arc<RenderImage>> {
        let kept = self.drawings.values().map(|(image, _)| image.clone());
        kept.chain(self.shown.iter().filter_map(|(_, _, image)| image.clone()))
            .chain(self.preview.clone())
            .chain(self.tiles.images())
            .collect()
    }

    /// Whether every page in view has the drawing it asked for, and the last frame showed it, as the buckets it is
    /// drawn at.
    #[cfg(test)]
    pub(super) fn view_drawn(&self) -> Option<Vec<i32>> {
        let asked: Vec<&Key> = self
            .wanted
            .iter()
            .filter(|key| self.in_view.contains(&key.page))
            .collect();
        let drawn = !asked.is_empty()
            && asked
                .iter()
                .all(|key| self.drawings.get(key).is_some_and(|(_, used)| *used == self.frame));
        drawn.then(|| asked.iter().map(|key| key.bucket).collect())
    }

    /// The pages are coloured as `theme` now: let go of the drawings in any other, their GPU textures freed at the next
    /// frame, so it asks for the pages in view again in it. Meanwhile each shows its bare paper.
    pub(super) fn retheme(&mut self, theme: Theme) {
        self.shown.clear();
        self.preview = None;
        let tiles = self.tiles.retheme(theme);
        self.retired.extend(tiles);
        let old: Vec<Key> = self.drawings.keys().filter(|key| key.theme != theme).copied().collect();
        for key in old {
            if let Some((image, _)) = self.drawings.remove(&key) {
                self.engine.settle(key);
                self.retired.push(image);
            }
        }
    }

    /// Every image the canvas holds, for the cap (`pdf_memory.rs`): its drawings, ranked by where the last frame showed
    /// them (all off screen when `off`: one page at a time, a view not on screen), and those let go.
    pub(super) fn held(&self, off: bool) -> Vec<Held> {
        let on_a_page = |image: &Arc<RenderImage>| {
            self.shown
                .iter()
                .any(|(_, _, shown)| shown.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, image)))
        };
        let mut held: Vec<Held> = self
            .drawings
            .iter()
            .map(|(key, (image, used))| {
                let preview = self.preview.as_ref().is_some_and(|preview| Arc::ptr_eq(preview, image));
                let rank = if off || *used != self.frame {
                    Rank::Off
                } else if preview || self.in_view.contains(&key.page) {
                    Rank::Visible
                } else {
                    Rank::Ahead
                };
                let order = match rank {
                    Rank::Off => *used,
                    // Ahead, a stand-in goes before a page asked for, and the farthest page from the one read first.
                    Rank::Ahead if self.wanted.contains(key) => u64::MAX - key.page.abs_diff(self.current) as u64,
                    _ => 0,
                };
                Held {
                    slot: Slot::Drawing(*key),
                    holder: if preview && !on_a_page(image) {
                        Holder::Preview
                    } else {
                        Holder::Drawings
                    },
                    bytes: pdf_memory::bytes(image),
                    rank,
                    order,
                }
            })
            .collect();
        held.extend(self.retired.iter().map(|image| Held {
            slot: Slot::Fixed,
            holder: Holder::LetGo,
            bytes: pdf_memory::bytes(image),
            rank: Rank::Off,
            order: 0,
        }));
        held.extend(self.tiles.held(off));
        held
    }

    /// The bytes the drawings and tiles asked for this frame and not back yet will take.
    pub(super) fn pending(&self) -> usize {
        self.tiles.pending()
            + self
                .wanted
                .iter()
                .filter(|key| !self.drawings.contains_key(key))
                .map(|key| pdf_memory::page_bytes(self.sizes[key.page], key.bucket))
                .sum::<usize>()
    }

    /// Let go of tile `key`, to be freed.
    pub(super) fn let_go_tile(&mut self, key: TileKey) -> Option<Arc<RenderImage>> {
        self.tiles.let_go(&mut self.engine, key)
    }

    /// Let go of drawing `key`, to be freed: off the pages shown and the link preview too, so nothing paints it after.
    pub(super) fn let_go(&mut self, key: Key) -> Option<Arc<RenderImage>> {
        let (image, _) = self.drawings.remove(&key)?;
        self.engine.settle(key);
        for (_, _, shown) in &mut self.shown {
            if shown.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, &image)) {
                *shown = None;
            }
        }
        if self
            .preview
            .as_ref()
            .is_some_and(|preview| Arc::ptr_eq(preview, &image))
        {
            self.preview = None;
        }
        Some(image)
    }

    /// End a drag whose release never came (the button is up, or the window went inactive): the selection stays as it
    /// reached, no link is followed, and the view stops scrolling at its edge.
    fn end_drag(&mut self) {
        self.pressed_link = None;
        self.selecting = false;
        self.drag_at = None;
        // The edge's ticks see the drag gone and stop.
        self.scrolling = false;
        self._activation = None;
        if self.selection.is_some_and(|(a, b)| a == b) {
            self.selection = None;
        }
    }

    /// The page (from 0) a shown preview crops, for a link to a page.
    pub(super) fn preview_page(&self) -> Option<usize> {
        let hover = self.hover.as_ref().filter(|hover| hover.shown)?;
        self.link_page(hover.page, hover.link)
    }

    fn link_page(&self, page: usize, link: usize) -> Option<usize> {
        match &self.texts.get(&page)?.links.get(link)?.target {
            LinkTarget::Page(page) => page.checked_sub(1).filter(|page| *page < self.sizes.len()),
            LinkTarget::Web(_) => None,
        }
    }

    /// The shown preview's link and the view below the toolbar, `[left, top, right, bottom]` in window pixels, once the
    /// view is painted.
    fn preview_anchor(&self) -> Option<([f32; 4], [f32; 4])> {
        let (page, link) = self.previewed()?;
        let placed = self.layout.as_ref()?;
        let view = self.view.get()?;
        let (scroll_x, scroll_y) = self.scrolled();
        let (left, top) = (f32::from(view.origin.x), f32::from(view.origin.y));
        let [page_left, page_top, ..] = placed.pages[page];
        let at = |x: f32, y: f32| {
            (
                left + page_left + x * placed.scale - scroll_x,
                top + page_top + y * placed.scale - scroll_y,
            )
        };
        let (link_left, link_top) = at(link.rect[0], link.rect[1]);
        let (link_right, link_bottom) = at(link.rect[2], link.rect[3]);
        let (wide, high) = (f32::from(view.size.width), f32::from(view.size.height));
        Some((
            [link_left, link_top, link_right, link_bottom],
            [left, top + placed.inset.min(high), left + wide, top + high],
        ))
    }

    /// What a shown preview of a page shows in a view of `view` size: the page (from 0), its band (across its text
    /// once read), and the pixels per point the popover draws it at, beside its link.
    fn preview_band(&self, view: (f32, f32)) -> Option<(usize, [f32; 4], f32)> {
        let (_, link) = self.previewed()?;
        let page = self.preview_page()?;
        let text = self.texts.get(&page);
        let glyphs = text.map_or(&[][..], |text| text.glyphs.as_slice());
        let ink = text.map_or(&[][..], |text| text.ink.as_slice());
        let band = pdf_preview::band(self.sizes[page], link.lands, glyphs, ink);
        let anchor = self.preview_anchor();
        let bounds = anchor.map_or([0., 0., view.0, view.1], |(_, bounds)| bounds);
        let room = pdf_preview::room(anchor.map(|(link, _)| link), bounds);
        let chrome = (2. * PREVIEW_PAD, PREVIEW_PAD + PREVIEW_CAPTION);
        Some((page, band, pdf_preview::scale(band, view.0, room, chrome)))
    }

    /// Where the view is: a jump not yet shown, the spot last shown while the view has not moved, else the spot at the
    /// reading line. None until laid out.
    pub(super) fn spot(&self, fallback_width: f32) -> Option<Spot> {
        if let Some((spot, _)) = self.jump {
            return Some(spot);
        }
        let layout = self.layout.as_ref()?;
        Some(
            self.still_at()
                .unwrap_or_else(|| layout.spot(self.scrolled(), self.view_size(fallback_width), self.current)),
        )
    }

    /// The spot last shown, while the view is still scrolled where it showed it.
    fn still_at(&self) -> Option<Spot> {
        let (spot, (x, y)) = self.held?;
        let (now_x, now_y) = self.scrolled();
        ((now_x - x).abs() < 0.5 && (now_y - y).abs() < 0.5).then_some(spot)
    }

    /// Scroll to show `spot` (its page across too when `across`), and hold it as where the reader is.
    fn bring(&mut self, spot: Spot, across: bool, view: (f32, f32)) {
        let Some(layout) = self.layout.as_ref() else {
            return;
        };
        let (x, y) = layout.scroll_for(spot, self.scrolled(), view);
        self.scroll_to((if across { x } else { self.scrolled().0 }, y));
        self.held = Some((spot, self.scrolled()));
    }

    /// Whether a selection of two glyphs or more is made and the button is up.
    pub(super) fn has_selection(&self) -> bool {
        !self.selecting && self.selection.is_some_and(|(a, b)| a != b)
    }

    /// The selected passage in reading order and its first and last page (from 1), once the button is up and it spans
    /// two glyphs or more; or the pages it needs whose text has not come yet. Over pages it needs the pages around
    /// too, whose running headers and footers tell its own apart (`reader::running_lines`).
    pub(super) fn selected_text(&self) -> Option<Result<(String, (usize, usize)), Vec<usize>>> {
        let (a, b) = self.selection.filter(|_| self.has_selection())?;
        let (first, last) = (a.page.min(b.page), a.page.max(b.page));
        let missing: Vec<usize> = self
            .selection_pages(a, b)
            .filter(|page| !self.texts.contains_key(page))
            .collect();
        if !missing.is_empty() {
            return Some(Err(missing));
        }
        let text = reader::text_across(a, b, |page| reader::Page {
            blocks: self.texts.get(&page).map(|t| &t.blocks),
            glyphs: self.texts.get(&page).map_or(&[], |text| text.glyphs.as_slice()),
            height: self.sizes.get(page).map_or(0., |size| size.1),
            ink: self.texts.get(&page).map_or(&[], |text| text.ink.as_slice()),
        });
        Some(Ok((text, (first + 1, last + 1))))
    }

    /// The selected passage and its pages for Ask (`pdf_ask.rs`); `Err` while a page it needs has no text yet, which is
    /// asked of the render thread, so asking again once it has come answers.
    pub(super) fn ask(&mut self) -> Option<Result<(String, (usize, usize)), ()>> {
        self.asking = None;
        match self.selected_text()? {
            Ok(found) => Some(Ok(found)),
            Err(missing) => {
                self.asking = self.selection;
                for page in missing {
                    self.engine.text(page);
                }
                Some(Err(()))
            }
        }
    }

    /// The selected passage to copy, with its citation when `cite`. While a page it needs has no text yet, ask the
    /// render thread for it and answer none: the copy comes once the text has (`FileView::answered`), so it is never
    /// short.
    pub(super) fn copy(&mut self, cite: bool) -> Option<Passage> {
        match self.selected_text() {
            Some(Ok((text, pages))) => {
                self.copying = None;
                Some(Passage { text, pages, cite })
            }
            Some(Err(missing)) => {
                self.copying = self.selection.map(|selection| (selection, cite));
                for page in missing {
                    self.engine.text(page);
                }
                None
            }
            None => {
                self.copying = None;
                None
            }
        }
    }

    /// The zoom shown, in logical pixels per point.
    fn scale(&self) -> f32 {
        self.layout.as_ref().map_or(1., |layout| layout.scale)
    }

    /// The view's size, before it has been painted the pane's.
    pub(super) fn view_size(&self, fallback_width: f32) -> (f32, f32) {
        self.view.get().map_or((fallback_width, 800.), |bounds| {
            (f32::from(bounds.size.width), f32::from(bounds.size.height))
        })
    }

    /// The scale `zoom` shows the pages at in a view of `view` size: a fit fits them in the room below the toolbar.
    fn scale_for(&self, zoom: Zoom, view: (f32, f32)) -> f32 {
        zoom.scale(&self.sizes, self.book, (view.0, (view.1 - TOOLBAR).max(1.)))
    }

    /// The document laid out at `scale` for a view `width` wide, under the toolbar.
    fn lay_out(&self, scale: f32, width: f32) -> Layout {
        Layout::new(&self.sizes, scale, self.book, width).below(TOOLBAR)
    }

    /// The scroll position, positive.
    pub(super) fn scrolled(&self) -> (f32, f32) {
        let offset = self.scroll.offset();
        (-f32::from(offset.x), -f32::from(offset.y))
    }

    pub(super) fn scroll_to(&self, (x, y): (f32, f32)) {
        self.scroll.set_offset(point(px(-x), px(-y)));
    }

    /// The pointer at `position` (window pixels) as a page and a point on it, at the scroll set now (a drag at the edge
    /// scrolls before the next paint).
    pub(super) fn locate(&self, position: Point<Pixels>) -> Option<(usize, f32, f32)> {
        let origin = self.view.get()?.origin;
        let layout = self.layout.as_ref()?;
        let (x, y) = self.scrolled();
        Some(layout.locate(
            f32::from(position.x - origin.x) + x,
            f32::from(position.y - origin.y) + y,
        ))
    }

    /// How far a drag at `position` scrolls the view each tick (`layout::edge_scroll`): its top edge is the toolbar's
    /// bottom.
    fn edge_speed(&self, position: Point<Pixels>) -> f32 {
        self.view.get().map_or(0., |view| {
            let top = f32::from(view.origin.y);
            layout::edge_scroll(f32::from(position.y), top + TOOLBAR, top + f32::from(view.size.height))
        })
    }
}

impl FileView {
    /// Open the canvas's render thread for the PDF, once.
    pub(super) fn open_canvas(&mut self, cx: &mut Context<Self>) {
        let permit = self.lifetime.capture();
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        if pdf.canvas.is_some() || pdf._opening.is_some() {
            return;
        }
        let bytes = pdf.bytes.clone();
        // The app's UI tests (`test-support`) run on the same deterministic scheduler as this crate's.
        let opening = cx.background_executor().spawn(async move {
            if cfg!(any(test, feature = "test-support")) {
                Engine::open_inline(bytes)
            } else {
                Engine::open(bytes)
            }
        });
        pdf._opening = Some(cx.spawn(async move |this, cx| {
            let opened = opening.await;
            let _ = this.update(cx, |this, cx| {
                if !permit.current() {
                    return;
                }
                let resume = this.pdf_resume.take();
                let State::Ready {
                    body: Body::Pdf(pdf), ..
                } = &mut this.state
                else {
                    return;
                };
                match opened {
                    Ok((engine, opened, mut answers)) => {
                        let answer_permit = permit.clone();
                        let task = cx.spawn(async move |this, cx| {
                            while let Some(done) = futures::StreamExt::next(&mut answers).await {
                                if !answer_permit.current()
                                    || this.update(cx, |this, cx| this.answered(done, cx)).is_err()
                                {
                                    return;
                                }
                            }
                        });
                        let pages = opened.sizes.len();
                        // The spot read last comes back once the layout exists, kept within the pages there are now.
                        let spot =
                            resume.map_or(Spot::top(pdf.page.clamp(1, pages)), |resume| resume.within(pages).spot);
                        let page = spot.page;
                        pdf.pages = Some(pages);
                        pdf.labels = opened.labels;
                        pdf.info = opened.info;
                        pdf.contents.set_outline(opened.outline);
                        pdf.page = page;
                        pdf.canvas = Some(Canvas {
                            engine,
                            sizes: opened.sizes,
                            book: pdf.mode == ReadMode::Book,
                            layout: None,
                            laid_for: 0.,
                            scroll: ScrollHandle::new(),
                            movement: retention::Scroll::default(),
                            drawing_budget: 0,
                            view: Rc::default(),
                            jump: Some((spot, true)),
                            held: None,
                            drawings: HashMap::new(),
                            tiles: Tiles::default(),
                            frame: 0,
                            texts: HashMap::new(),
                            shown: Vec::new(),
                            in_view: 0..0,
                            wanted: Vec::new(),
                            current: page - 1,
                            selection: None,
                            selecting: false,
                            drag_at: None,
                            scrolling: false,
                            _scrolling: None,
                            copying: None,
                            asking: None,
                            pressed_link: None,
                            hover: None,
                            hover_turn: 0,
                            preview: None,
                            rendered: 0,
                            retired: Vec::new(),
                            _activation: None,
                            smart: Default::default(),
                            _answers: task,
                        });
                    }
                    Err(error) => pdf.error = Some(error),
                }
                cx.notify();
            });
        }));
    }

    /// Let go of the PDF's drawn pages, on the canvas and one page at a time, and free their GPU textures: the file
    /// reads again, its view retires, or the view goes. While reading, each frame frees what it no longer shows
    /// (`release_pdf_images`).
    pub(super) fn free_pdf_drawings(&mut self, cx: &mut App) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let mut gone = pdf.take_page_images();
        gone.append(&mut pdf.notes.ink.take_images());
        if let Some(canvas) = pdf.canvas.as_mut() {
            canvas.shown.clear();
            canvas.preview = None;
            gone.append(&mut canvas.tiles.take_images(&mut canvas.engine));
            gone.append(&mut canvas.retired);
            for (key, (image, _)) in canvas.drawings.drain() {
                canvas.engine.settle(key);
                gone.push(image);
            }
        }
        for image in gone {
            free_image(image, None, cx);
        }
    }

    /// Before a frame: free from the GPU, with its window, the PDF's images it no longer shows. On the canvas, the
    /// drawings let go since the last frame (a theme change, a page drawn again; the budget frees its own as it lets
    /// them go). One page at a time, the pages no longer on screen: turned from, drawn again at another width, ratio
    /// or theme, or the layout is no longer one page at a time.
    pub(super) fn release_pdf_images(&mut self, window: &mut Window, cx: &mut App) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let mut gone = pdf
            .canvas
            .as_mut()
            .map(|canvas| std::mem::take(&mut canvas.retired))
            .unwrap_or_default();
        let shown = pdf.page_images();
        gone.extend(
            std::mem::take(&mut pdf.painted)
                .into_iter()
                .filter(|image| !shown.iter().any(|kept| Arc::ptr_eq(kept, image))),
        );
        pdf.painted = shown;
        for image in gone {
            free_image(image, Some(&mut *window), cx);
        }
    }

    /// A drawing or a page's text came back from the render thread.
    fn answered(&mut self, done: Done, cx: &mut Context<Self>) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let Some(canvas) = pdf.canvas.as_mut() else {
            return;
        };
        let mut copied = None;
        let mut reveal = false;
        match done {
            Done::Page(key, image) => {
                canvas.engine.settle(key);
                canvas.rendered += 1;
                // A drawing that comes back twice replaces the first: its texture leaves the GPU atlas at the next
                // frame, which no longer shows it.
                if let Some((old, _)) = canvas.drawings.insert(key, (image, canvas.frame)) {
                    canvas.retired.push(old);
                }
            }
            Done::Skipped(key) => canvas.engine.settle(key),
            Done::Tile(key, image) => {
                // A tile drawn again, or no longer wanted, leaves the GPU at the next frame.
                let gone = canvas.tiles.answered(&mut canvas.engine, key, image);
                canvas.retired.extend(gone);
            }
            Done::Text(page, text) => {
                canvas.texts.insert(page, text);
                // A copy waiting on this page's text copies now, unless the selection changed meanwhile.
                if let Some((selection, cite)) = canvas.copying {
                    if Some(selection) == canvas.selection && !canvas.selecting {
                        copied = canvas.copy(cite);
                    } else {
                        canvas.copying = None;
                    }
                }
                // A match waiting on it comes into view.
                reveal = pdf.find.revealing.as_ref().is_some_and(|hit| hit.page == page);
            }
            // The first match to show may be on the page just indexed.
            Done::Indexed(page, index) => reveal = pdf.find.find.indexed(page, index),
        }
        if let Some(passage) = copied {
            pdf.write(passage, cx);
        }
        if reveal {
            self.reveal_found(cx);
        }
        cx.notify();
    }

    /// Before painting: lay out for the zoom and the view, find the pages near the view, ask for their drawings at
    /// the zoom (those around the view while they fit under the cap), and pick what each shows meanwhile. What is let
    /// go is chosen after (`hold_pdf_images`).
    pub(super) fn prepare_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.resume_highlight(window, cx);
        let fallback = self.width;
        let id = cx.entity_id();
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let fixed = pdf_memory::fixed(&pdf.held(false));
        let (zoom, theme) = (pdf.zoom, pdf.theme);
        let Some(canvas) = pdf.canvas.as_mut() else {
            self.open_canvas(cx);
            return;
        };
        let view = canvas.view_size(fallback);
        let scale = canvas.scale_for(zoom, view);
        let stale =
            canvas.layout.as_ref().is_none_or(|old| old.scale != scale) || (canvas.laid_for - view.0).abs() > 0.5;
        if stale {
            canvas.laid_for = view.0;
            let next = canvas.lay_out(scale, view.0);
            // Keep the spot held on the reading line, else what is at the top left of the view below the toolbar there
            // (a resize, a fit).
            let held = canvas.still_at();
            if let Some(old) = &canvas.layout
                && held.is_none()
            {
                canvas.scroll_to(layout::anchored(old, &next, canvas.scrolled(), (0., TOOLBAR), view));
            }
            canvas.layout = Some(next);
            if let Some(spot) = held {
                canvas.bring(spot, true, view);
            }
        }
        if canvas.layout.is_some()
            && let Some((spot, across)) = canvas.jump.take()
        {
            canvas.bring(spot, across, view);
        }
        let Some(placed) = canvas.layout.as_ref() else {
            return;
        };
        let (scroll_x, top) = canvas.scrolled();
        let bottom = top + view.1;
        canvas.movement.update(top);
        let ahead = view.1 * AHEAD_SCREENS;
        let near = placed.visible(top - ahead, bottom + ahead);
        // The page read is the one shown most below the toolbar; the pages under it draw too, seen through it.
        canvas.current = placed.most_visible(top + placed.inset, bottom, pdf.page - 1);
        pdf.page = canvas.current + 1;
        // Most wanted first: the pages in view, nearest the middle, then the ones around.
        let middle = (top + bottom) / 2.;
        let mut order: Vec<usize> = near.collect();
        order.sort_by(|a, b| {
            let distance = |n: usize| ((placed.pages[n][1] + placed.pages[n][3]) / 2. - middle).abs();
            distance(*a).total_cmp(&distance(*b))
        });
        let ratio = window.scale_factor();
        let in_view = placed.visible(top, bottom);
        let mut keys: Vec<Key> = order
            .iter()
            .map(|&page| Key {
                page,
                bucket: capped_bucket(canvas.sizes[page], scale * ratio),
                theme,
            })
            .collect();
        // Keep distance order within the view, then on each side in scroll order.
        keys.sort_by_key(|key| canvas.movement.priority(key.page, &in_view));
        // The pages in view alone never ask for more than the cap: past it they all draw smaller.
        let sizes = &canvas.sizes;
        let down = pdf_memory::shrink(
            |step| {
                keys.iter()
                    .filter(|key| in_view.contains(&key.page))
                    .map(|key| pdf_memory::page_bytes(sizes[key.page], key.bucket - step))
                    .sum()
            },
            cx,
        );
        for key in &mut keys {
            key.bucket -= down;
        }
        // What each page takes once drawn as asked. The pages around the view are asked for only while they fit
        // under the cap, so none is let go for it and asked for again at the next frame.
        let cost = |key: &Key| {
            canvas.drawings.get(key).map_or_else(
                || pdf_memory::page_bytes(canvas.sizes[key.page], key.bucket),
                |(image, _)| pdf_memory::bytes(image),
            )
        };
        let page = keys
            .iter()
            .filter(|key| in_view.contains(&key.page))
            .map(|key| pdf_memory::page_bytes(sizes[key.page], key.bucket))
            .max()
            .unwrap_or(0);
        canvas.drawing_budget = retention::budget(view, ratio, page);
        // Use the same rounded dimensions for the floor and nearby pages. Otherwise a drawing
        // arriving a pixel smaller can change which pages fit on the next frame.
        let mut requested = 0;
        keys.retain(|key| {
            let bytes = pdf_memory::page_bytes(sizes[key.page], key.bucket);
            if requested + bytes > canvas.drawing_budget && !in_view.contains(&key.page) {
                return false;
            }
            requested += bytes;
            true
        });
        let room = pdf_memory::room(id, fixed, keys.iter().map(cost).sum(), cx);
        let mut taken = 0;
        let mut wanted: Vec<Key> = keys
            .iter()
            .filter(|key| {
                let fits = in_view.contains(&key.page) || taken + cost(key) <= room;
                if fits {
                    taken += cost(key);
                }
                fits
            })
            .copied()
            .collect();
        // Only what is not drawn yet: an answered page is settled in the engine, so asking for it again would draw it
        // again, and each drawing repaints.
        let mut missing: Vec<Key> = wanted
            .iter()
            .filter(|key| !canvas.drawings.contains_key(key))
            .copied()
            .collect();
        // A shown preview's page at the popover's scale, unless a drawing as sharp is already kept: asked for last, and
        // only once every page in view is drawn, so it never holds them up. Once the preview closes it is no longer
        // wanted, and the render thread skips it if it has not drawn it yet.
        let preview = canvas
            .preview_band(view)
            .map(|(page, _, scale)| (page, capped_bucket(canvas.sizes[page], scale * ratio)));
        if let Some((page, bucket)) = preview {
            let sharp = canvas
                .drawings
                .keys()
                .any(|key| key.page == page && key.bucket >= bucket && key.theme == theme);
            let view_drawn = !missing.iter().any(|key| in_view.contains(&key.page));
            if !sharp && view_drawn {
                let key = Key { page, bucket, theme };
                missing.push(key);
                wanted.push(key);
            }
        }
        canvas.engine.want_view(&missing, &in_view);
        // The pages in view past the size cap also draw as tiles at the true zoom, over their capped drawing, in the
        // room the pages leave under the cap; only in a column, and only while the pages in view fit as asked.
        // Pages within `KEEP` of the view too, so a tile near a page break is kept and the next page's are asked ahead.
        let tiled = if canvas.book || down > 0 {
            0..0
        } else {
            placed.visible(top - pdf_tiles::KEEP, bottom + pdf_tiles::KEEP)
        };
        let gone = canvas.tiles.prepare(
            &mut canvas.engine,
            &pdf_tiles::Frame {
                layout: placed,
                sizes: &canvas.sizes,
                in_view: tiled,
                scroll: (scroll_x, top),
                view,
                ratio,
                theme,
                room: room.saturating_sub(taken),
            },
        );
        // Freed now, with the window: kept to the next frame they would count twice beside the tiles asked instead.
        for image in gone {
            free_image(image, Some(&mut *window), cx);
        }
        for page in in_view.clone() {
            canvas.engine.text(page);
        }
        canvas.in_view = in_view;
        canvas.wanted = wanted;
        canvas.frame += 1;
        let frame = canvas.frame;
        // Paint in document order, independent of the order sent to the render thread.
        keys.sort_by_key(|key| key.page);
        canvas.shown = keys
            .into_iter()
            .map(|key| {
                (
                    key.page,
                    placed.pages[key.page],
                    nearest(&mut canvas.drawings, key, frame),
                )
            })
            .collect();
        canvas.keep_text(
            pdf.find.revealing.as_ref().map(|hit| hit.page),
            self.quotes.waiting_page(),
            &pdf.notes,
        );
        canvas.preview =
            preview.and_then(|(page, bucket)| nearest(&mut canvas.drawings, Key { page, bucket, theme }, frame));
    }

    /// Zoom to `zoom`. A scale keeps what is under `anchor` (window pixels; the view's middle when None) where it is; a
    /// fit keeps the line read on the reading line.
    pub(super) fn zoom_canvas(&mut self, zoom: Zoom, anchor: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let fallback = self.width;
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let Some(canvas) = pdf.canvas.as_mut() else {
            return;
        };
        let Some(old) = canvas.layout.clone() else {
            return;
        };
        canvas.hover = None;
        let view = canvas.view_size(fallback);
        let zoom = zoom.valid();
        let target = canvas.scale_for(zoom, view);
        let next = canvas.lay_out(target, view.0);
        if let Zoom::Scale(_) = zoom {
            let origin = canvas.view.get().map(|bounds| bounds.origin);
            // Without a pointer, the middle of the view below the toolbar stays.
            let at = match (anchor, origin) {
                (Some(anchor), Some(origin)) => (f32::from(anchor.x - origin.x), f32::from(anchor.y - origin.y)),
                _ => (view.0 / 2., (view.1 + TOOLBAR) / 2.),
            };
            canvas.scroll_to(layout::anchored(&old, &next, canvas.scrolled(), at, view));
            canvas.layout = Some(next);
        } else if let Some(spot) = canvas.spot(fallback) {
            canvas.layout = Some(next);
            canvas.bring(spot, true, view);
        }
        pdf.zoom = zoom;
        cx.notify();
    }

    pub(super) fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
        let scale = self.canvas().map(|canvas| layout::step(canvas.scale(), up));
        if let Some(scale) = scale {
            self.zoom_canvas(Zoom::Scale(scale), None, cx);
        }
    }

    fn canvas(&self) -> Option<&Canvas> {
        match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } if pdf.mode != ReadMode::OnePage => pdf.canvas.as_ref(),
            _ => None,
        }
    }

    /// Start (`start`) or extend the selection to the glyph under `position`, on the page pressed on or any other;
    /// `done` ends a drag. A drag held near or past the view's top or bottom edge scrolls it (`autoscroll`). A press
    /// and a release on the same glyph select nothing; on a link they follow it.
    pub(super) fn select_on_canvas(
        &mut self,
        position: Point<Pixels>,
        start: bool,
        done: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let focus = pdf.focus.clone();
        let Some(canvas) = pdf.canvas.as_mut() else {
            return;
        };
        if !start && !canvas.selecting && canvas.pressed_link.is_none() {
            return;
        }
        let Some((page, x, y)) = canvas.locate(position) else {
            return;
        };
        let text = canvas.texts.get(&page).cloned();
        let link = text
            .as_ref()
            .and_then(|text| reader::link_at(&text.links, x, y))
            .map(|link| link.target.clone());
        // A page whose text has not come yet extends nothing until it has (the view asks for it as it shows).
        let at = text
            .as_ref()
            .and_then(|text| {
                if start {
                    reader::glyph_at(&text.glyphs, x, y)
                } else {
                    let anchor = canvas
                        .selection
                        .filter(|(from, _)| canvas.selecting && from.page == page)
                        .map(|(from, _)| from.glyph);
                    text.blocks.focus_at(&text.glyphs, anchor, x, y)
                }
            })
            .map(|glyph| Mark { page, glyph });
        if start {
            if let Some(focus) = &focus {
                window.focus(focus, cx);
            }
            // A press closes a preview: a click on its link follows it as before.
            canvas.hover = None;
            canvas.pressed_link = link.clone();
            canvas.selection = at.map(|at| (at, at));
            canvas.selecting = at.is_some();
            canvas.copying = None;
            // Switching away mid-drag, its release goes to another app: the drag ends there.
            canvas._activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active()
                    && let Some(canvas) = this.canvas_mut()
                {
                    canvas.end_drag();
                    cx.notify();
                }
            }));
        } else if let Some((from, _)) = canvas.selection
            && canvas.selecting
            && let Some(at) = at
        {
            canvas.selection = Some((from, at));
        }
        if canvas.selecting && !done {
            canvas.drag_at = Some(position);
            if !canvas.scrolling && canvas.edge_speed(position) != 0. {
                canvas.scrolling = true;
                canvas._scrolling = Some(cx.spawn_in(window, async move |this, cx| {
                    loop {
                        cx.background_executor().timer(EDGE_TICK).await;
                        let going = this.update_in(cx, |this, window, cx| this.autoscroll(window, cx));
                        if !matches!(going, Ok(true)) {
                            return;
                        }
                    }
                }));
            }
        }
        if done {
            canvas.selecting = false;
            canvas.drag_at = None;
            canvas._activation = None;
            let dragged = canvas.selection.is_some_and(|(a, b)| a != b);
            if !dragged {
                canvas.selection = None;
            }
            let follow = canvas
                .pressed_link
                .take()
                .filter(|pressed| !dragged && link.as_ref() == Some(pressed));
            if let Some(target) = follow {
                self.follow(target, cx);
            } else if !dragged {
                // A click on a highlight opens its popover (`pdf_passages.rs`).
                self.click_passage(page, (x, y), position, cx);
            }
        }
        cx.notify();
    }

    /// The pointer moved while a press drags. With the button up the release went elsewhere: the drag ends where it got
    /// to, and follows no link.
    fn drag_on_canvas(&mut self, position: Point<Pixels>, held: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !held
            && let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &mut self.state
            && let Some(canvas) = pdf.canvas.as_mut()
        {
            canvas.pressed_link = None;
        }
        self.select_on_canvas(position, false, !held, window, cx);
    }

    /// One tick of a drag held at the view's edge: scroll toward it and extend the selection to what is under the
    /// pointer now. Answers whether to tick again: not once the drag ends, leaves the edge, or reaches the document's
    /// end. With the button up the release went where the view never heard it (another window, a gesture): the drag
    /// ends where it got to, rather than scrolling on to the end.
    fn autoscroll(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return false;
        };
        let Some(canvas) = pdf.canvas.as_mut() else {
            return false;
        };
        if canvas.selecting && !primary_button_down() {
            canvas.end_drag();
            cx.notify();
            return false;
        }
        let held = canvas.drag_at.filter(|_| canvas.selecting);
        let height = canvas.view.get().map(|view| f32::from(view.size.height));
        let scrolled = canvas.scrolled();
        let to = match (held, height, canvas.layout.as_ref()) {
            (Some(at), Some(height), Some(placed)) => Some((
                at,
                (scrolled.1 + canvas.edge_speed(at)).clamp(0., (placed.height - height).max(0.)),
            )),
            _ => None,
        };
        let Some((at, to)) = to.filter(|(_, to)| (to - scrolled.1).abs() >= 0.5) else {
            canvas.scrolling = false;
            return false;
        };
        canvas.scroll_to((scrolled.0, to));
        self.select_on_canvas(at, false, false, window, cx);
        true
    }

    pub(super) fn canvas_mut(&mut self) -> Option<&mut Canvas> {
        match &mut self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } if pdf.mode != ReadMode::OnePage => pdf.canvas.as_mut(),
            _ => None,
        }
    }

    /// The pointer came onto (`over`) or left link `link` of page `page` (from 0). Resting on it `PREVIEW_DELAY` shows
    /// its preview, and leaving it sooner asks for nothing; leaving a shown preview's link closes it `PREVIEW_GRACE`
    /// later, unless the pointer is on the popover by then. A drag previews nothing.
    pub(super) fn hover_link(&mut self, page: usize, link: usize, over: bool, cx: &mut Context<Self>) {
        let Some(canvas) = self.canvas_mut() else {
            return;
        };
        let same = canvas
            .hover
            .as_ref()
            .is_some_and(|hover| (hover.page, hover.link) == (page, link));
        if over && !same {
            if canvas.selecting || canvas.pressed_link.is_some() {
                return;
            }
            // The page it goes to has its text read meanwhile (a few milliseconds), for the band to span it.
            if let Some(to) = canvas.link_page(page, link) {
                canvas.engine.text(to);
            }
            canvas.hover_turn += 1;
            let timer = preview_after(PREVIEW_DELAY, canvas.hover_turn, cx);
            let left = canvas.hover.replace(Hover {
                page,
                link,
                shown: false,
                on_link: true,
                on_popover: false,
                _timer: Some(timer),
            });
            if left.is_some_and(|hover| hover.shown) {
                cx.notify();
            }
            return;
        }
        let Some(hover) = canvas.hover.as_mut().filter(|_| same) else {
            return;
        };
        hover.on_link = over;
        if !hover.shown {
            if !over {
                canvas.hover = None;
            }
            return;
        }
        canvas.hover_turn += 1;
        hover._timer = (!over && !hover.on_popover).then(|| preview_after(PREVIEW_GRACE, canvas.hover_turn, cx));
    }

    /// The pointer came onto (`over`) or left a shown preview's popover.
    pub(super) fn hover_preview(&mut self, over: bool, cx: &mut Context<Self>) {
        let Some(canvas) = self.canvas_mut() else {
            return;
        };
        canvas.hover_turn += 1;
        let turn = canvas.hover_turn;
        let Some(hover) = canvas.hover.as_mut().filter(|hover| hover.shown) else {
            return;
        };
        hover.on_popover = over;
        hover._timer = (!over && !hover.on_link).then(|| preview_after(PREVIEW_GRACE, turn, cx));
    }

    /// A hover timer set at `turn` is due: show the preview the pointer rested for, or close the one it left.
    fn preview_due(&mut self, turn: u64, cx: &mut Context<Self>) {
        let Some(canvas) = self.canvas_mut() else {
            return;
        };
        if canvas.hover_turn != turn {
            return;
        }
        let Some(hover) = canvas.hover.as_mut() else {
            return;
        };
        if !hover.shown {
            hover.shown = true;
        } else if !hover.on_link && !hover.on_popover {
            canvas.hover = None;
        }
        cx.notify();
    }

    /// Whether a link preview shows, which Escape closes.
    pub(super) fn preview_shown(&self) -> bool {
        self.canvas()
            .and_then(|canvas| canvas.hover.as_ref())
            .is_some_and(|hover| hover.shown)
    }

    /// Close the link preview, shown or waiting to show (Escape, a scroll). Answers whether one showed.
    pub(super) fn close_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let shown = self
            .canvas_mut()
            .and_then(|canvas| canvas.hover.take())
            .is_some_and(|hover| hover.shown);
        if shown {
            cx.notify();
        }
        shown
    }

    /// A click on the popover follows its link, as a click on the link does.
    fn follow_preview(&mut self, cx: &mut Context<Self>) {
        let target = self.canvas_mut().and_then(|canvas| {
            let target = canvas.previewed()?.1.target.clone();
            canvas.hover = None;
            Some(target)
        });
        if let Some(target) = target {
            self.follow(target, cx);
        }
    }
}

/// Whether the primary mouse button is down now, as the system sees it: GPUI only says so with each event, and a drag
/// whose release went elsewhere sends none.
fn primary_button_down() -> bool {
    #[cfg(test)]
    {
        !BUTTON_UP.with(Cell::get)
    }
    #[cfg(all(not(test), target_os = "macos"))]
    {
        // SAFETY: a class method of AppKit's NSEvent that only reads the mouse's state.
        let pressed: usize = unsafe { objc2::msg_send![objc2::class!(NSEvent), pressedMouseButtons] };
        pressed & 1 != 0
    }
    #[cfg(all(not(test), not(target_os = "macos")))]
    {
        true
    }
}

#[cfg(test)]
thread_local! {
    /// Tests let the primary button go where the view never hears it.
    pub(super) static BUTTON_UP: Cell<bool> = const { Cell::new(false) };
}

/// Free a PDF image the view no longer shows from the GPU: with the window about to draw, from its atlas at once;
/// without one (the view goes), from every window's once the update under way is over, so the window being updated is
/// among them. The reader frees each image it lets go itself, so none waits on GPUI to notice it is gone.
pub(super) fn free_image(image: Arc<RenderImage>, window: Option<&mut Window>, cx: &mut App) {
    #[cfg(test)]
    FREED.with(|freed| freed.set(freed.get() + 1));
    match window {
        Some(window) => {
            let _ = window.drop_image(image);
        }
        None => cx.defer(move |cx| cx.drop_image(image, None)),
    }
}

#[cfg(test)]
thread_local! {
    /// How many PDF images this test's thread has freed.
    pub(super) static FREED: Cell<usize> = const { Cell::new(0) };
}

/// The drawing of `wanted`'s page in its theme nearest its bucket, a sharper one before a softer one, marked shown at
/// `frame`.
fn nearest(drawings: &mut HashMap<Key, (Arc<RenderImage>, u64)>, wanted: Key, frame: u64) -> Option<Arc<RenderImage>> {
    drawings
        .iter_mut()
        .filter(|(key, _)| key.page == wanted.page && key.theme == wanted.theme)
        .min_by_key(|(key, _)| (key.bucket - wanted.bucket).abs() * 2 + i32::from(key.bucket < wanted.bucket))
        .map(|(_, (image, used))| {
            *used = frame;
            image.clone()
        })
}

/// After `delay`, show the preview or close it (`FileView::preview_due`), unless the hover changed since `turn`.
fn preview_after(delay: std::time::Duration, turn: u64, cx: &mut Context<FileView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(delay).await;
        let _ = this.update(cx, |this, cx| this.preview_due(turn, cx));
    })
}

/// Zoom out, the zoom (pressing it fits the width), zoom in: only on the canvas. `compact`: the zoom alone, zooming in
/// and out from the View menu.
pub(super) fn zoom_tools(pdf: &PdfPages, compact: bool, palette: Palette, cx: &mut Context<FileView>) -> Option<Div> {
    let canvas = pdf.canvas.as_ref().filter(|_| pdf.mode != ReadMode::OnePage)?;
    let fitted = pdf.zoom == Zoom::FitWidth;
    let percent = format!("{:.0}%", canvas.scale() * 100.);
    let step = |id: &'static str, icon: Lucide, label: &'static str, keys: &'static str, up: bool| {
        icon_button(id, icon, palette)
            .debug_selector(move || id.into())
            .tip_icon_keys(label, keys)
            .on_click(cx.listener(move |this, _, _, cx| this.zoom_step(up, cx)))
    };
    Some(
        h_flex()
            .gap(px(2.))
            .when(!compact, |tools| {
                tools.child(step("pdf-zoom-out", Lucide::ZoomOut, "Zoom out", ZOOM_OUT_KEYS, false))
            })
            .child(
                div()
                    .id("pdf-zoom")
                    .debug_selector(|| "pdf-zoom".into())
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(px(44.))
                    .px(px(4.))
                    .text_size(px(12.))
                    .text_color(palette.foreground)
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover))
                    .child(percent)
                    // A text label shows no tooltip; its accessible name says what pressing it does.
                    .aria_label(if fitted {
                        "Zoom, fitted to the width"
                    } else {
                        "Fit width"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_canvas(Zoom::FitWidth, None, cx))),
            )
            .when(!compact, |tools| {
                tools.child(step("pdf-zoom-in", Lucide::ZoomIn, "Zoom in", ZOOM_IN_KEYS, true))
            }),
    )
}

/// The keys that zoom in and out and show the actual size (`main.rs`), as macOS apps and browsers use them.
pub(super) const ZOOM_IN_KEYS: &str = if cfg!(target_os = "macos") { "cmd-=" } else { "ctrl-=" };
pub(super) const ZOOM_OUT_KEYS: &str = if cfg!(target_os = "macos") { "cmd--" } else { "ctrl--" };
pub(super) const ACTUAL_SIZE_KEYS: &str = if cfg!(target_os = "macos") { "cmd-0" } else { "ctrl-0" };

/// The canvas: a scroller over the laid-out document, painting the pages near the view.
pub(super) fn element(
    pdf: &PdfPages,
    measure: impl IntoElement,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    let Some(canvas) = pdf.canvas.as_ref() else {
        return div().flex_1().min_w(px(0.)).child(measure).into_any_element();
    };
    let Some(placed) = canvas.layout.as_ref() else {
        return div()
            .relative()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .child(measure)
            .into_any_element();
    };
    let scale = placed.scale;
    let theme = pdf.theme;
    let paper: Hsla = rgb(theme.paper()).into();
    let pages = canvas.shown.iter().map(|(page, [left, top, right, bottom], image)| {
        div()
            .absolute()
            .left(px(*left))
            .top(px(*top))
            .w(px(right - left))
            .h(px(bottom - top))
            .bg(paper)
            .when_some(image.clone(), |sheet, image| {
                sheet.child(img(ImageSource::Render(image)).size_full().object_fit(ObjectFit::Fill))
            })
            // Over the drawing, so it takes no room from it.
            .children(page_edge(theme).map(|edge| div().absolute().inset_0().border_1().border_color(edge)))
            .id(("pdf-canvas-page", *page))
    });
    // The tiles of pages past the size cap, over their page's drawing: each box on device pixels, flush with the next.
    let tiles = canvas.tiles.shown.iter().map(|tile| {
        let [left, top, right, bottom] = tile.rect;
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(right - left))
            .h(px(bottom - top))
            .child(
                img(ImageSource::Render(tile.image.clone()))
                    .size_full()
                    .object_fit(ObjectFit::Fill),
            )
    });
    // The selection's lines, and the links' pointing hand, on their page.
    let on_page = |page: usize, [left, top, right, bottom]: [f32; 4]| {
        let origin = placed.pages[page];
        [
            origin[0] + left * scale,
            origin[1] + top * scale,
            origin[0] + right * scale,
            origin[1] + bottom * scale,
        ]
    };
    // Each page shown tints its find matches, under the selection.
    let found: Vec<Div> = canvas
        .shown
        .iter()
        .filter_map(|(page, ..)| Some((*page, canvas.texts.get(page)?)))
        .flat_map(|(page, text)| {
            pdf.find
                .tints_on(page, &text.glyphs, Some(&text.blocks), theme)
                .into_iter()
                .map(move |(line, colour)| {
                    let [left, top, right, bottom] = on_page(page, line);
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(right - left))
                        .h(px(bottom - top))
                        .bg(colour)
                })
        })
        .collect();
    // Each page shown tints its share of the selection.
    let tints: Vec<Div> = canvas
        .selection
        .map(|(a, b)| {
            let (from, to) = crate::pdf_blocks::ordered(a, b, |n| canvas.texts.get(&n).map(|t| &t.blocks));
            canvas
                .shown
                .iter()
                .filter_map(|(page, ..)| {
                    let text = canvas.texts.get(page)?;
                    let runs = crate::pdf_blocks::runs_on(from, to, *page, text.glyphs.len(), Some(&text.blocks));
                    Some((*page, crate::pdf_blocks::boxes(&text.glyphs, runs)))
                })
                .flat_map(|(page, lines)| {
                    lines.into_iter().map(move |line| {
                        let [left, top, right, bottom] = on_page(page, line);
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(top))
                            .w(px(right - left))
                            .h(px(bottom - top))
                            .bg(theme.selection())
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // Each page shown paints its notes (`pdf_marks.rs`): highlights under find's tints, ink under the selection, cards
    // over the page and its links.
    let (mut notes_under, mut notes_ink, mut notes_over) = (Vec::new(), Vec::new(), Vec::new());
    for (page, ..) in &canvas.shown {
        let origin = placed.pages[*page];
        let place = pdf_marks::PagePlace {
            page: *page,
            origin: [origin[0], origin[1]],
            scale,
        };
        let marks = pdf_marks::paint_page(pdf, place, cx);
        notes_under.extend(marks.under);
        notes_ink.extend(marks.ink);
        notes_over.extend(marks.over);
    }
    let view_marks = pdf_marks::paint_view(pdf, canvas.view_size(placed.width), cx);
    // Each link shows the pointing hand, and resting on it previews where it goes.
    let link_boxes: Vec<(usize, usize, [f32; 4])> = canvas
        .shown
        .iter()
        .filter_map(|(page, ..)| Some((*page, canvas.texts.get(page)?)))
        .flat_map(|(page, text)| {
            text.links
                .iter()
                .enumerate()
                .map(move |(n, link)| (page, n, on_page(page, link.rect)))
        })
        .collect();
    let links: Vec<Stateful<Div>> = link_boxes
        .into_iter()
        .map(|(page, n, [left, top, right, bottom])| {
            div()
                .id(("pdf-canvas-link", page * 10_000 + n))
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(right - left))
                .h(px(bottom - top))
                .cursor_pointer()
                .on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover_link(page, n, *over, cx)))
        })
        .collect();
    let view = canvas.view.clone();
    // While a press drags, the window's moves are the selection's wherever the pointer goes, past the view's edge
    // included; capture runs them before any element's own listener. A move with the button up ends a drag whose
    // release went elsewhere.
    let dragging = (canvas.selecting || canvas.pressed_link.is_some()).then(|| cx.entity().downgrade());
    let text: SharedString = canvas
        .texts
        .get(&canvas.current)
        .map(|text| text.text.clone().into())
        .unwrap_or_default();
    let current = canvas.current + 1;
    let page_document = div()
        .id("file-pdf-document")
        .debug_selector(|| "file-pdf-text".into())
        .role(accesskit::Role::Image)
        .aria_label(format!("PDF page {}", pdf.page_name(current)))
        .a11y_synthetic_children(move |builder| {
            if let Some(node) = page_text(&text) {
                builder.push_child(builder.synthetic_node_id("text"), node);
            }
        })
        .key_context("PdfPage");
    let page_document = pdf_flags::with_note_keys(page_document, cx);
    let page_document = pdf_find::with_find_keys(with_travel_keys(page_document, cx), cx);
    let page_document = pdf_ink::with_ink_keys(pdf_cards::with_note_keys(page_document, cx), cx);
    let page_document = pdf_passages::with_passage_keys(page_document, cx)
        .when_some(pdf.focus.as_ref(), |page, focus| page.track_focus(focus))
        .on_action(cx.listener(FileView::copy_selection))
        .on_action(cx.listener(FileView::copy_with_citation))
        .on_action(cx.listener(|this, _: &PdfPreviousPage, _, cx| this.turn(-1, cx)))
        .on_action(cx.listener(|this, _: &PdfNextPage, _, cx| this.turn(1, cx)))
        .on_action(cx.listener(|this, _: &PdfZoomIn, _, cx| this.zoom_step(true, cx)))
        .on_action(cx.listener(|this, _: &PdfZoomOut, _, cx| this.zoom_step(false, cx)))
        .on_action(cx.listener(|this, _: &PdfActualSize, _, cx| this.zoom_canvas(Zoom::Scale(1.), None, cx)))
        // Escape in the order every layout keeps (`FileView::escape_on_page`); with nothing left it goes on.
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" && this.escape_on_page(window, cx) {
                cx.stop_propagation();
            }
        }))
        .relative()
        .w(px(placed.width))
        .h(px(placed.height))
        .cursor(CursorStyle::IBeam)
        .children(pages)
        .children(tiles)
        .children(notes_under)
        .children(found)
        .children(notes_ink)
        .children(tints)
        .children(links)
        .children(notes_over)
        // ⌘ or Ctrl with the wheel zooms at the pointer instead of scrolling.
        .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
            let zooming = if cfg!(target_os = "macos") {
                event.modifiers.platform
            } else {
                event.modifiers.control
            };
            if !zooming {
                return;
            }
            let dy = f32::from(event.delta.pixel_delta(window.line_height()).y);
            if let Some(scale) = this.canvas().map(Canvas::scale) {
                this.zoom_canvas(Zoom::Scale(scale * (dy / 100.).exp()), Some(event.position), cx);
            }
            cx.stop_propagation();
        }))
        .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
            if let Some(scale) = this.canvas().map(Canvas::scale) {
                this.zoom_canvas(Zoom::Scale(scale * (1. + event.delta)), Some(event.position), cx);
            }
        }))
        .on_smart_zoom(cx.listener(|this, event: &SmartZoomEvent, _, cx| this.smart_zoom(event.position, cx)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                this.select_on_canvas(event.position, true, false, window, cx)
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, window, cx| {
                this.select_on_canvas(event.position, false, true, window, cx)
            }),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, window, cx| {
                this.select_on_canvas(event.position, false, true, window, cx)
            }),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, event: &MouseDownEvent, window, cx| this.open_pdf_menu(event.position, window, cx)),
        );
    let chip = back_chip(pdf, palette, cx);
    let menu = pdf_menu(pdf, palette, cx);
    let preview = link_preview(pdf, canvas, palette, cx);
    let bar = pdf_find::find_bar(pdf, canvas.view_size(placed.width), palette, cx);
    let area = div()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .bg(page_ground(theme, palette))
        .child(measure)
        .child(
            gpui_kit::canvas(
                move |painted, _, _| view.set(Some(painted)),
                move |_, _, window, _| {
                    let Some(this) = dragging else {
                        return;
                    };
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let held = event.pressed_button == Some(MouseButton::Left);
                        let _ = this.update(cx, |this, cx| this.drag_on_canvas(event.position, held, window, cx));
                    });
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(
            div()
                .id("file-pdf-canvas")
                .absolute()
                .inset_0()
                .overflow_scroll()
                .track_scroll(&canvas.scroll)
                // A scroll shows other pages: paint again. It closes a link's preview.
                .on_scroll(cx.listener(|this, _: &ScrollEvent, _, cx| {
                    this.close_preview(cx);
                    cx.notify();
                }))
                .child(page_document),
        )
        .children(view_marks)
        .children(chip)
        .children(bar)
        .children(menu)
        .children(preview);
    with_travel(area, cx).into_any_element()
}

/// The popover of the link the pointer rested on, beside it and inside the view: for a link to a page the band of that
/// page it lands on, drawn from the page's nearest drawing, over its printed label; for a web or mail link its address.
/// The pointer may move onto it, and a click on it follows the link.
fn link_preview(pdf: &PdfPages, canvas: &Canvas, palette: Palette, cx: &mut Context<FileView>) -> Option<AnyElement> {
    let (_, link) = canvas.previewed()?;
    let (anchor, view) = canvas.preview_anchor()?;
    let (view_wide, view_high) = (view[2] - view[0], view[3] - view[1]);
    let wide = pdf_preview::width(view_wide);
    let shell = |id: &'static str, label: String| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .occlude()
            .rounded(px(crate::tokens::radius::CARD))
            .floating_ground(crate::tokens::radius::CARD, palette.menu, false, &palette)
            .border_1()
            .border_color(palette.border)
            .shadow(palette.pop_shadow(palette.pop_ring()))
            .cursor_pointer()
            .aria_label(label)
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.hover_preview(*over, cx)))
            .on_click(cx.listener(|this, _, _, cx| this.follow_preview(cx)))
    };
    let (popover, size) = match &link.target {
        LinkTarget::Page(to) => {
            let (shown, [band_left, band_top, band_right, band_bottom], shrink) =
                canvas.preview_band((view_wide, view_high))?;
            let size = canvas.sizes[shown];
            let frame = pdf_preview::frame([band_left, band_top, band_right, band_bottom], shrink);
            let (inner, band_high, wide) = (frame.inner, frame.band_high, frame.wide);
            let name = pdf.page_name(*to);
            // The band never shrinks and the label sits under it, in a column, so the label never covers the band.
            let band = div()
                .relative()
                .flex_none()
                .w(px(inner))
                .h(px(band_high))
                .overflow_hidden()
                // The page's own theme: its drawing is one of the canvas's.
                .bg(rgb(pdf.theme.paper()))
                .when_some(canvas.preview.clone(), |band, image| {
                    band.child(
                        img(ImageSource::Render(image))
                            .absolute()
                            .left(px(-band_left * shrink))
                            .top(px(-band_top * shrink))
                            .w(px(size.0 * shrink))
                            .h(px(size.1 * shrink))
                            .object_fit(ObjectFit::Fill),
                    )
                });
            let caption = div()
                .flex_none()
                .h(px(PREVIEW_CAPTION))
                .px(px(6.))
                .flex()
                .items_center()
                .text_size(px(12.))
                .text_color(palette.secondary)
                .child(format!("Page {name}"));
            let popover = shell("pdf-preview", format!("Preview of page {name}"))
                .w(px(wide))
                .flex()
                .flex_col()
                .p(px(PREVIEW_PAD))
                .pb_0()
                .child(band)
                .child(caption);
            (popover, (frame.wide, frame.high))
        }
        LinkTarget::Web(address) => {
            // About 7 px a character at 12 px, inside 10 px of padding each side.
            let most = ((wide - 20.) / 7.).max(8.) as usize;
            let shown = pdf_preview::middle_cut(address, most);
            let size = (wide.min(shown.chars().count() as f32 * 7. + 20.), 28.);
            let popover = shell("pdf-preview", address.clone())
                .max_w(px(wide))
                .h(px(size.1))
                .px(px(10.))
                .flex()
                .items_center()
                .text_size(px(12.))
                .text_color(palette.secondary)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(shown);
            (popover, size)
        }
    };
    let (x, y) = pdf_preview::place(anchor, size, view);
    let hover = canvas.hover.as_ref()?;
    Some(
        deferred(
            anchored()
                .position(point(px(x), px(y)))
                .snap_to_window_with_margin(px(8.))
                .child(crate::motion::fade_in(
                    popover,
                    ("pdf-preview-in", hover.page * 10_000 + hover.link),
                )),
        )
        .with_priority(1)
        .into_any_element(),
    )
}
