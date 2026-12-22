//! The PDF reader's canvas: every page of the PDF laid out at once (`pdf_layout.rs`) in a scroller, in one column or a book's rows, drawing only the pages near the view through the
//! render thread (`pdf_engine.rs`). Zoom by pinch, by ⌘ or Ctrl with the wheel (both keep the point under the pointer
//! still), or by ⌘+ / ⌘− / ⌘0; Fit width until the person zooms. A PDF opens at the spot, zoom and layout it was last
//! read at (`pdf_reading.rs`), once its pages are laid out. While a sharper drawing is on its way the view shows
//! the nearest one it has, scaled. Drawings past a byte budget are let go, least recently shown first, and their GPU
//! textures freed. Text is selected and links followed on the page under the pointer, in its own points; a selection
//! dragged on into the next pages takes them in too, scrolling while the drag holds at the view's top or bottom edge,
//! and copies once every page of it (and the pages around, for their running headers and footers) has its text, with
//! its citation on ⇧⌘C or from the right-click menu. Back returns from a link or a page gone to, to the line the view
//! was on (`pdf_history.rs`).

use std::collections::HashMap;

use super::super::pdf::LinkTarget;
use super::super::pdf_engine::{Done, Engine, Key, PageText, capped_bucket};
use super::super::pdf_layout::{self as layout, Layout, Spot, Zoom};
use super::super::reader::{self, Mark};
use super::*;

/// Drawn pages kept, in bytes: about fifty pages at 100% on a Retina screen.
const BUDGET: usize = 400 * 1024 * 1024;

/// How often a drag held at the view's edge scrolls it.
const EDGE_TICK: std::time::Duration = std::time::Duration::from_millis((1000. / crate::motion::LOOP_FPS) as u64);

pub(super) struct Canvas {
    engine: Engine,
    sizes: Vec<(f32, f32)>,
    book: bool,
    pub(super) layout: Option<Layout>,
    /// The view width the layout was made for.
    laid_for: f32,
    scroll: ScrollHandle,
    /// Where the view was painted, to place the pointer.
    pub(super) view: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// A spot to bring to the reading line at the next frame, and whether to bring its page across into view too.
    jump: Option<(Spot, bool)>,
    /// The spot last brought to the reading line, and the scroll that shows it: until the view moves it is where the
    /// reader is, the side of a spread included, which the view alone cannot tell when it shows both pages.
    held: Option<(Spot, (f32, f32))>,
    drawings: HashMap<Key, (Arc<RenderImage>, u64)>,
    frame: u64,
    pub(super) texts: HashMap<usize, Arc<PageText>>,
    /// The pages to paint this frame: index, box, and the drawing to show.
    pub(super) shown: Vec<(usize, [f32; 4], Option<Arc<RenderImage>>)>,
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
    pressed_link: Option<LinkTarget>,
    /// How many drawings have come back: a page in view is drawn once at a zoom, not again on every paint.
    pub(super) rendered: usize,
    _answers: Task<()>,
}

impl Canvas {
    /// Lay out again as a book or a column, keeping `spot` on the reading line, its page across in view.
    pub(super) fn relayout(&mut self, book: bool, spot: Spot) {
        self.book = book;
        self.layout = None;
        self.jump = Some((spot, true));
    }

    /// Bring page `page` (from 1) to the top of the view.
    pub(super) fn jump(&mut self, page: usize) {
        self.jump = Some((Spot::top(page), false));
    }

    /// Bring `spot` back into view: its line to the reading line, its page across (Back and Forward).
    pub(super) fn show(&mut self, spot: Spot) {
        self.jump = Some((spot, true));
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
        let around = if first == last { 0 } else { reader::AROUND };
        let end = (last + around).min(self.sizes.len().saturating_sub(1));
        let missing: Vec<usize> = (first.saturating_sub(around)..=end)
            .filter(|page| !self.texts.contains_key(page))
            .collect();
        if !missing.is_empty() {
            return Some(Err(missing));
        }
        let text = reader::text_across(a, b, |page| reader::Page {
            glyphs: self.texts.get(&page).map_or(&[], |text| text.glyphs.as_slice()),
            height: self.sizes.get(page).map_or(0., |size| size.1),
        });
        Some(Ok((text, (first + 1, last + 1))))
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
    fn view_size(&self, fallback_width: f32) -> (f32, f32) {
        self.view.get().map_or((fallback_width, 800.), |bounds| {
            (f32::from(bounds.size.width), f32::from(bounds.size.height))
        })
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
    fn locate(&self, position: Point<Pixels>) -> Option<(usize, f32, f32)> {
        let origin = self.view.get()?.origin;
        let layout = self.layout.as_ref()?;
        let (x, y) = self.scrolled();
        Some(layout.locate(
            f32::from(position.x - origin.x) + x,
            f32::from(position.y - origin.y) + y,
        ))
    }

    /// How far a drag at `position` scrolls the view each tick (`layout::edge_scroll`).
    fn edge_speed(&self, position: Point<Pixels>) -> f32 {
        self.view.get().map_or(0., |view| {
            let top = f32::from(view.origin.y);
            layout::edge_scroll(f32::from(position.y), top, top + f32::from(view.size.height))
        })
    }
}

impl FileView {
    /// Open the canvas's render thread for the PDF, once.
    fn open_canvas(&mut self, cx: &mut Context<Self>) {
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
        let opening = cx.background_executor().spawn(async move {
            if cfg!(test) {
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
                        pdf.page = page;
                        pdf.canvas = Some(Canvas {
                            engine,
                            sizes: opened.sizes,
                            book: pdf.mode == ReadMode::Book,
                            layout: None,
                            laid_for: 0.,
                            scroll: ScrollHandle::new(),
                            view: Rc::default(),
                            jump: Some((spot, true)),
                            held: None,
                            drawings: HashMap::new(),
                            frame: 0,
                            texts: HashMap::new(),
                            shown: Vec::new(),
                            current: page - 1,
                            selection: None,
                            selecting: false,
                            drag_at: None,
                            scrolling: false,
                            _scrolling: None,
                            copying: None,
                            pressed_link: None,
                            rendered: 0,
                            _answers: task,
                        });
                        // The drawn pages' textures leave the GPU atlas with the view.
                        cx.on_release(|this, cx| this.free_pdf_drawings(cx)).detach();
                    }
                    Err(error) => pdf.error = Some(error),
                }
                cx.notify();
            });
        }));
    }

    /// Let go of the PDF's drawn pages and free their GPU textures: the file reads again, its view retires, or the
    /// view goes. The cache already frees what it evicts while reading.
    pub(super) fn free_pdf_drawings(&mut self, cx: &mut App) {
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
            && let Some(canvas) = pdf.canvas.as_mut()
        {
            canvas.shown.clear();
            for (key, (image, _)) in canvas.drawings.drain() {
                canvas.engine.settle(key);
                cx.drop_image(image, None);
            }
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
        match done {
            Done::Page(key, image) => {
                canvas.engine.settle(key);
                canvas.rendered += 1;
                // A drawing that comes back twice replaces the first: its texture leaves the GPU atlas.
                if let Some((old, _)) = canvas.drawings.insert(key, (image, canvas.frame)) {
                    cx.drop_image(old, None);
                }
            }
            Done::Skipped(key) => canvas.engine.settle(key),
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
            }
        }
        if let Some(passage) = copied {
            pdf.write(passage, cx);
        }
        cx.notify();
    }

    /// Before painting: lay out for the zoom and the view, find the pages near the view, ask for their drawings at
    /// the zoom, pick what each shows meanwhile, and let go of drawings past the budget.
    pub(super) fn prepare_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fallback = self.width;
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let zoom = pdf.zoom;
        let Some(canvas) = pdf.canvas.as_mut() else {
            self.open_canvas(cx);
            return;
        };
        let view = canvas.view_size(fallback);
        let scale = zoom.scale(&canvas.sizes, canvas.book, view);
        let stale =
            canvas.layout.as_ref().is_none_or(|old| old.scale != scale) || (canvas.laid_for - view.0).abs() > 0.5;
        if stale {
            canvas.laid_for = view.0;
            let next = Layout::new(&canvas.sizes, scale, canvas.book, view.0);
            // Keep the spot held on the reading line, else what is at the top left of the view there (a resize, a fit).
            let held = canvas.still_at();
            if let Some(old) = &canvas.layout
                && held.is_none()
            {
                canvas.scroll_to(layout::anchored(old, &next, canvas.scrolled(), (0., 0.), view));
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
        let (_, top) = canvas.scrolled();
        let bottom = top + view.1;
        let near = placed.visible(top - view.1 * 0.5, bottom + view.1);
        canvas.current = placed.most_visible(top, bottom, pdf.page - 1);
        pdf.page = canvas.current + 1;
        // Most wanted first: the pages in view, nearest the middle, then the ones around.
        let middle = (top + bottom) / 2.;
        let mut order: Vec<usize> = near.clone().collect();
        order.sort_by(|a, b| {
            let distance = |n: usize| ((placed.pages[n][1] + placed.pages[n][3]) / 2. - middle).abs();
            distance(*a).total_cmp(&distance(*b))
        });
        let ratio = window.scale_factor();
        let keys: Vec<Key> = order
            .iter()
            .map(|&page| Key {
                page,
                bucket: capped_bucket(canvas.sizes[page], scale * ratio),
            })
            .collect();
        // Only what is not drawn yet: an answered page is settled in the engine, so asking for it again would draw it
        // again, and each drawing repaints.
        let missing: Vec<Key> = keys
            .iter()
            .filter(|key| !canvas.drawings.contains_key(key))
            .copied()
            .collect();
        canvas.engine.want(&missing);
        for page in placed.visible(top, bottom) {
            canvas.engine.text(page);
        }
        canvas.frame += 1;
        let frame = canvas.frame;
        canvas.shown = near
            .map(|page| {
                let wanted = keys.iter().find(|key| key.page == page).map_or(0, |key| key.bucket);
                let best = canvas
                    .drawings
                    .iter_mut()
                    .filter(|(key, _)| key.page == page)
                    .min_by_key(|(key, _)| (key.bucket - wanted).abs() * 2 + i32::from(key.bucket < wanted))
                    .map(|(_, (image, used))| {
                        *used = frame;
                        image.clone()
                    });
                (page, placed.pages[page], best)
            })
            .collect();
        // Let go of the least recently shown drawings past the budget.
        let bytes = |image: &RenderImage| {
            let size = image.size(0);
            (size.width.0.max(0) as usize) * (size.height.0.max(0) as usize) * 4
        };
        let mut total: usize = canvas.drawings.values().map(|(image, _)| bytes(image)).sum();
        if total > BUDGET {
            let mut old: Vec<(Key, u64)> = canvas
                .drawings
                .iter()
                .filter(|(_, (_, used))| *used != frame)
                .map(|(key, (_, used))| (*key, *used))
                .collect();
            old.sort_by_key(|(_, used)| *used);
            for (key, _) in old {
                if total <= BUDGET {
                    break;
                }
                if let Some((image, _)) = canvas.drawings.remove(&key) {
                    total -= bytes(&image);
                    canvas.engine.settle(key);
                    let _ = window.drop_image(image);
                }
            }
        }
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
        let view = canvas.view_size(fallback);
        let zoom = zoom.valid();
        let target = zoom.scale(&canvas.sizes, canvas.book, view);
        let next = Layout::new(&canvas.sizes, target, canvas.book, view.0);
        if let Zoom::Scale(_) = zoom {
            let origin = canvas.view.get().map(|bounds| bounds.origin);
            let at = match (anchor, origin) {
                (Some(anchor), Some(origin)) => (f32::from(anchor.x - origin.x), f32::from(anchor.y - origin.y)),
                _ => (view.0 / 2., view.1 / 2.),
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

    fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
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
            .and_then(|text| reader::glyph_at(&text.glyphs, x, y))
            .map(|glyph| Mark { page, glyph });
        if start {
            if let Some(focus) = &focus {
                window.focus(focus, cx);
            }
            canvas.pressed_link = link.clone();
            canvas.selection = at.map(|at| (at, at));
            canvas.selecting = at.is_some();
            canvas.copying = None;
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
    /// end.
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
}

/// Zoom out, the zoom (pressing it fits the width), zoom in: only on the canvas.
pub(super) fn zoom_tools(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Option<Div> {
    let canvas = pdf.canvas.as_ref().filter(|_| pdf.mode != ReadMode::OnePage)?;
    let fitted = pdf.zoom == Zoom::FitWidth;
    let percent = format!("{:.0}%", canvas.scale() * 100.);
    Some(
        h_flex()
            .gap(px(2.))
            .child(
                icon_button("pdf-zoom-out", Lucide::ZoomOut, palette)
                    .tip_icon("Zoom out")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(false, cx))),
            )
            .child(
                div()
                    .id("pdf-zoom")
                    .px(px(4.))
                    .min_w(px(44.))
                    .text_size(px(12.))
                    .text_color(palette.foreground)
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.menu_hover))
                    .child(percent)
                    // A text label shows no tooltip; its accessible name says what pressing it does.
                    .aria_label(if fitted {
                        "Zoom, fitted to the width"
                    } else {
                        "Fit width"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_canvas(Zoom::FitWidth, None, cx))),
            )
            .child(
                icon_button("pdf-zoom-in", Lucide::ZoomIn, palette)
                    .tip_icon("Zoom in")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_step(true, cx))),
            ),
    )
}

/// The layout choices: all pages in a column, a book's spreads, or one page at a time.
pub(super) fn mode_tools(mode: ReadMode, palette: Palette, cx: &mut Context<FileView>) -> Div {
    let choice = |id: &'static str, icon: Lucide, label: &'static str, this_mode: ReadMode| {
        icon_button(id, icon, palette)
            .when(mode == this_mode, |button| button.bg(palette.menu_hover))
            .tip_icon(label)
            .on_click(cx.listener(move |this, _, _, cx| this.set_mode(this_mode, cx)))
    };
    h_flex()
        .gap(px(2.))
        .child(choice(
            "pdf-continuous",
            Lucide::Rows3,
            "Continuous scroll",
            ReadMode::Continuous,
        ))
        .child(choice("pdf-book", Lucide::Columns2, "Book pages", ReadMode::Book))
        .child(choice("pdf-one-page", Lucide::File, "One page", ReadMode::OnePage))
}

/// The canvas: a scroller over the laid-out document, painting the pages near the view.
pub(super) fn element(
    pdf: &PdfPages,
    measure: impl IntoElement,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    let Some(canvas) = pdf.canvas.as_ref() else {
        return div().flex_1().child(measure).into_any_element();
    };
    let Some(placed) = canvas.layout.as_ref() else {
        return div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .child(measure)
            .into_any_element();
    };
    let scale = placed.scale;
    let pages = canvas.shown.iter().map(|(page, [left, top, right, bottom], image)| {
        div()
            .absolute()
            .left(px(*left))
            .top(px(*top))
            .w(px(right - left))
            .h(px(bottom - top))
            .bg(gpui_kit::white())
            .when_some(image.clone(), |sheet, image| {
                sheet.child(img(ImageSource::Render(image)).size_full().object_fit(ObjectFit::Fill))
            })
            .id(("pdf-canvas-page", *page))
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
    // Each page shown tints its share of the selection.
    let tints: Vec<Div> = canvas
        .selection
        .map(|(a, b)| {
            canvas
                .shown
                .iter()
                .filter_map(|(page, ..)| {
                    let glyphs = &canvas.texts.get(page)?.glyphs;
                    let (first, last) = reader::span_on(a, b, *page, glyphs.len())?;
                    Some((*page, reader::line_boxes(glyphs, first, last)))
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
                            .bg(selection_tint())
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let links: Vec<Stateful<Div>> = canvas
        .shown
        .iter()
        .filter_map(|(page, ..)| Some((*page, canvas.texts.get(page)?)))
        .flat_map(|(page, text)| {
            text.links.iter().enumerate().map(move |(n, link)| {
                let [left, top, right, bottom] = on_page(page, link.rect);
                div()
                    .id(("pdf-canvas-link", page * 10_000 + n))
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(right - left))
                    .h(px(bottom - top))
                    .cursor_pointer()
            })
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
    let page_document = with_travel_keys(page_document, cx)
        .when_some(pdf.focus.as_ref(), |page, focus| page.track_focus(focus))
        .on_action(cx.listener(FileView::copy_selection))
        .on_action(cx.listener(FileView::copy_with_citation))
        .on_action(cx.listener(|this, _: &PdfPreviousPage, _, cx| this.turn(-1, cx)))
        .on_action(cx.listener(|this, _: &PdfNextPage, _, cx| this.turn(1, cx)))
        .on_action(cx.listener(|this, _: &PdfZoomIn, _, cx| this.zoom_step(true, cx)))
        .on_action(cx.listener(|this, _: &PdfZoomOut, _, cx| this.zoom_step(false, cx)))
        .on_action(cx.listener(|this, _: &PdfActualSize, _, cx| this.zoom_canvas(Zoom::Scale(1.), None, cx)))
        .relative()
        .w(px(placed.width))
        .h(px(placed.height))
        .cursor(CursorStyle::IBeam)
        .children(pages)
        .children(tints)
        .children(links)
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
    let area = div()
        .relative()
        .flex_1()
        .min_h(px(0.))
        .bg(palette.menu_hover)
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
                // A scroll shows other pages: paint again.
                .on_scroll(cx.listener(|_, _: &ScrollEvent, _, cx| cx.notify()))
                .child(page_document),
        )
        .children(chip)
        .children(menu);
    with_travel(area, cx).into_any_element()
}
