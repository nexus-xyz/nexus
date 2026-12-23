//! PROTOTYPE, never merged: sticky notes laid over the PDF reader's canvas, with hard-coded notes, to try the design's
//! choices on a real book. Nothing is saved.
//!
//! Try it with environment variables:
//! - `PDF_PEEK_VARIANT`: `hover` (pointing fades a note), `hover-alt` (pointing, and holding ⌥ fades every note; the
//!   default, as the mock), `alt` (only ⌥ fades notes).
//! - `PDF_PEEK_ALPHA`: the faded note's opacity (default 0.16).
//! - `PDF_NOTE_TILT`: the resting tilt in degrees (default -2; the fill turns, the words stay level).
//! - `PDF_FLAG_H`, `PDF_FLAG_REACH`: a flag's height and how far it sticks out (default 24 and 24).
//! - `PDF_NOTES_CROWD=1`: ten more notes on file page 120.
//! Keys on the page: L lifts the note under the pointer (or the one edited) to the desk, P toggles the pen, ⌥ peeks
//! (variants with ⌥), Esc ends editing then the pen. A click on a note edits it; Put back returns a lifted note.

use std::time::Instant;

use super::pdf_canvas::Canvas;
use super::pdf_notes_measure::OneEuro;
use super::*;
use crate::pdf_layout::{Layout, Spot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Peek {
    Hover,
    HoverAlt,
    Alt,
}

impl Peek {
    fn from_env() -> Self {
        match std::env::var("PDF_PEEK_VARIANT").as_deref() {
            Ok("hover") => Peek::Hover,
            Ok("alt") => Peek::Alt,
            _ => Peek::HoverAlt,
        }
    }
    fn hover(self) -> bool {
        self != Peek::Alt
    }
    fn alt(self) -> bool {
        self != Peek::Hover
    }
}

fn env_f32(name: &str, default: f32) -> f32 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// A note: on a page (from 0) at a point of it and a size in points, or loose on the desk; its colour, words and ink
/// (strokes in the card's own points).
#[derive(Clone, Debug)]
pub(super) struct Note {
    pub id: usize,
    pub page: Option<usize>,
    pub at: (f32, f32),
    pub size: (f32, f32),
    pub hue: u32,
    pub hand: String,
    pub typed: String,
    pub ink: Vec<Vec<(f32, f32)>>,
    pub lifted: bool,
}

/// A stroke being drawn: its page (from 0) and its points in the page's points, filtered.
pub(super) struct Live {
    pub page: usize,
    pub points: Vec<(f32, f32)>,
    fx: OneEuro,
    fy: OneEuro,
    started: Instant,
}

/// The prototype's state, on the canvas.
pub(super) struct Proto {
    pub notes: Vec<Note>,
    pub hovered: Option<usize>,
    pub alt: bool,
    pub editing: Option<usize>,
    pub peek: Peek,
    pub alpha: f32,
    pub tilt: f32,
    pub flag_h: f32,
    pub reach: f32,
    pub pen: bool,
    pub live: Option<Live>,
    /// Finished strokes on pages: page (from 0), points in the page's points.
    pub page_ink: Vec<(usize, Vec<(f32, f32)>)>,
    pub flag_hover: Option<usize>,
    pub desk_open: bool,
    /// When the last pointer event came, for the event-to-paint time; and the times measured (ms).
    pub event_at: Option<Instant>,
    pub timings: Rc<std::cell::RefCell<Vec<f64>>>,
    /// With `PDF_INK_CACHE`, each page's finished strokes as one bitmap at a scale (only the live stroke is a path).
    pub cache_ink: bool,
    pub ink_images: std::cell::RefCell<std::collections::HashMap<usize, (f32, usize, Arc<RenderImage>)>>,
}

pub(super) const HUES: [u32; 5] = [0xF1AD71, 0x68CCF5, 0x6FD5B0, 0xA9B8FF, 0xDCA7EC];
const NOTE_INK: u32 = 0x111113;
/// A note's default size, in points.
pub(super) const NOTE_SIZE: (f32, f32) = (150., 96.);

impl Proto {
    pub(super) fn new(sizes: &[(f32, f32)]) -> Self {
        let pages = sizes.len();
        let mut notes = Vec::new();
        let mut add = |page: Option<usize>,
                       at: (f32, f32),
                       hue: u32,
                       hand: &str,
                       typed: &str,
                       ink: Vec<Vec<(f32, f32)>>,
                       lifted: bool| {
            let id = notes.len();
            notes.push(Note {
                id,
                page,
                at,
                size: NOTE_SIZE,
                hue,
                hand: hand.into(),
                typed: typed.into(),
                ink,
                lifted,
            });
        };
        // The mock's notes, on printed pages 62 and 63 (file 76 and 77) of the test book.
        let sketch = vec![
            (6..=60)
                .map(|n| {
                    let t = n as f32 / 60.;
                    (8. + 130. * t, 70. - 22. * (std::f32::consts::PI * t).sin().powi(2))
                })
                .collect::<Vec<_>>(),
            vec![(73., 48.), (73., 70.)],
        ];
        if pages > 77 {
            add(
                Some(75),
                (190., 300.),
                HUES[4],
                "assumption!  Gaussian, fixed σ",
                "Gaussian noise is the assumption doing the work.",
                vec![],
                false,
            );
            add(
                Some(76),
                (300., 120.),
                HUES[1],
                "noise ~ N(f, σ²)  ⇒  min Σ(y − f)²",
                "Squared error is just MLE with Gaussian noise.",
                sketch,
                false,
            );
            add(
                Some(75),
                (240., 520.),
                HUES[0],
                "check 5.11",
                "sign of log",
                vec![],
                true,
            );
            add(
                None,
                (0., 0.),
                HUES[2],
                "heavy tails?  Laplace: |y − f|",
                "Ask: still MSE?",
                vec![],
                false,
            );
        }
        // Notes over the whole book, in clusters as reading notes come (a chapter read closely, then a gap).
        let mut seed = 0x5eed_u64;
        let mut next = move || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f32 / (1u64 << 31) as f32
        };
        let mut count = 4;
        while count < 60 && pages > 10 {
            let centre = (next() * pages as f32) as usize;
            let hue = HUES[(next() * 5.) as usize % 5];
            for _ in 0..(3 + (next() * 4.) as usize) {
                if count >= 60 {
                    break;
                }
                let page = (centre as f32 + (next() - 0.5) * 12.).clamp(0., pages as f32 - 1.) as usize;
                let (w, h) = sizes[page];
                let at = (w * (0.15 + 0.5 * next()), h * (0.08 + 0.78 * next()));
                add(
                    Some(page),
                    at,
                    hue,
                    "",
                    &format!("Note on page {}", page + 1),
                    vec![],
                    false,
                );
                count += 1;
            }
        }
        if std::env::var("PDF_NOTES_CROWD").is_ok() && pages > 120 {
            for n in 0..10 {
                let (w, h) = sizes[119];
                add(
                    Some(119),
                    (w * 0.2 + 12. * n as f32, h * (0.06 + 0.088 * n as f32)),
                    HUES[n % 5],
                    "",
                    &format!("Crowded {n}"),
                    vec![],
                    false,
                );
            }
        }
        if pages > 77 {
            // The working note is a size up, its sketch under its words.
            notes[1].size = (170., 150.);
            for stroke in &mut notes[1].ink {
                for point in stroke {
                    point.1 += 42.;
                }
            }
        }
        Self {
            notes,
            hovered: None,
            alt: false,
            editing: None,
            peek: Peek::from_env(),
            alpha: env_f32("PDF_PEEK_ALPHA", 0.16),
            tilt: env_f32("PDF_NOTE_TILT", -2.),
            flag_h: env_f32("PDF_FLAG_H", 24.),
            reach: env_f32("PDF_FLAG_REACH", 28.),
            pen: std::env::var("PDF_PEN").is_ok(),
            live: None,
            page_ink: Vec::new(),
            flag_hover: None,
            desk_open: std::env::var("PDF_DESK_OPEN").is_ok(),
            event_at: None,
            timings: Rc::default(),
            cache_ink: std::env::var("PDF_INK_CACHE").is_ok(),
            ink_images: Default::default(),
        }
    }

    fn peeked(&self, id: usize) -> bool {
        self.editing != Some(id) && ((self.peek.hover() && self.hovered == Some(id)) || (self.peek.alt() && self.alt))
    }

    /// Lift note `id` to the desk: it keeps its page and point (its home) and only stops showing there.
    pub(super) fn lift(&mut self, id: usize) {
        if let Some(note) = self.notes.get_mut(id).filter(|n| n.page.is_some()) {
            note.lifted = true;
            self.hovered = None;
            if self.editing == Some(id) {
                self.editing = None;
            }
        }
    }

    pub(super) fn put_back(&mut self, id: usize) {
        if let Some(note) = self.notes.get_mut(id) {
            note.lifted = false;
        }
    }

    /// Start, extend or end the stroke at a point of page `page`, the pointer's time `t` (seconds).
    pub(super) fn ink(&mut self, page: usize, x: f32, y: f32, phase: u8) {
        self.event_at = Some(Instant::now());
        match phase {
            0 => {
                let mut live = Live {
                    page,
                    points: Vec::new(),
                    fx: OneEuro::new(1.0, 0.007),
                    fy: OneEuro::new(1.0, 0.007),
                    started: Instant::now(),
                };
                live.points.push((x, y));
                let _ = (live.fx.filter(f64::from(x), 0.), live.fy.filter(f64::from(y), 0.));
                self.live = Some(live);
            }
            1 => {
                if let Some(live) = self.live.as_mut().filter(|l| l.page == page) {
                    let t = live.started.elapsed().as_secs_f64();
                    let sx = live.fx.filter(f64::from(x), t) as f32;
                    let sy = live.fy.filter(f64::from(y), t) as f32;
                    live.points.push((sx, sy));
                }
            }
            _ => {
                if let Some(live) = self.live.take().filter(|l| l.points.len() > 1) {
                    self.page_ink.push((live.page, live.points));
                }
            }
        }
    }
}

fn hue(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// The cards on the pages shown, the lifted notes' outlines and the page ink: children of the scrolled document, in its
/// coordinates.
pub(super) fn page_layer(canvas: &Canvas, placed: &Layout, cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let proto = &canvas.proto;
    let scale = placed.scale;
    let shown: Vec<usize> = canvas.shown.iter().map(|(page, ..)| *page).collect();
    let mut layer = Vec::new();
    // Cards lie over the page's ink: they go in after it.
    let mut cards = Vec::new();
    for note in proto
        .notes
        .iter()
        .filter(|n| n.page.is_some_and(|p| shown.contains(&p)))
    {
        let page = note.page.unwrap_or(0);
        let (left, top) = placed.place(page, note.at.0, note.at.1);
        let (wide, high) = (note.size.0 * scale, note.size.1 * scale);
        if note.lifted {
            cards.push(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(wide))
                    .h(px(high))
                    .border(px(1.5))
                    .border_dashed()
                    .border_color(hue(note.hue))
                    .rounded(px(3.))
                    .into_any_element(),
            );
            continue;
        }
        cards.push(card(note, (left, top), scale, proto, cx));
    }
    // Ink on the pages shown, and the stroke being drawn: finished strokes as one bitmap a page when cached.
    if proto.cache_ink {
        for &page in &shown {
            let finished: Vec<Vec<(f32, f32)>> = proto
                .page_ink
                .iter()
                .filter(|(p, _)| *p == page)
                .map(|(_, s)| s.clone())
                .collect();
            if finished.is_empty() {
                continue;
            }
            let [left, top, right, bottom] = placed.pages[page];
            let mut images = proto.ink_images.borrow_mut();
            let stale = images
                .get(&page)
                .is_none_or(|(s, n, _)| *s != scale || *n != finished.len());
            if stale {
                let ratio = 2.;
                let size = (((right - left) * ratio) as u16, ((bottom - top) * ratio) as u16);
                let pixmap = super::pdf_notes_measure::raster(&finished, scale * ratio, size);
                let mut pixels = pixmap.data_as_u8_slice().to_vec();
                for pixel in pixels.chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                }
                if let Some(buffer) = ::image::RgbaImage::from_raw(u32::from(size.0), u32::from(size.1), pixels) {
                    images.insert(
                        page,
                        (
                            scale,
                            finished.len(),
                            Arc::new(RenderImage::new(vec![::image::Frame::new(buffer)])),
                        ),
                    );
                }
            }
            if let Some((_, _, image)) = images.get(&page) {
                layer.push(
                    img(ImageSource::Render(image.clone()))
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(right - left))
                        .h(px(bottom - top))
                        .into_any_element(),
                );
            }
        }
    }
    let strokes: Vec<(usize, Vec<(f32, f32)>)> = proto
        .page_ink
        .iter()
        .filter(|(p, _)| shown.contains(p) && !proto.cache_ink)
        .cloned()
        .chain(proto.live.as_ref().map(|l| (l.page, l.points.clone())))
        .collect();
    if !strokes.is_empty() {
        let origins: Vec<[f32; 4]> = placed.pages.clone();
        let timings = proto.timings.clone();
        let event_at = proto.event_at;
        layer.push(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    for (page, points) in &strokes {
                        let [left, top, ..] = origins[*page];
                        let on_screen: Vec<(f32, f32)> = points
                            .iter()
                            .map(|(x, y)| {
                                (
                                    f32::from(bounds.origin.x) + left + x * scale,
                                    f32::from(bounds.origin.y) + top + y * scale,
                                )
                            })
                            .collect();
                        if let Some(path) = super::pdf_notes_measure::stroke_path(&on_screen, (1.6 * scale).max(1.)) {
                            window.paint_path(path, hue(NOTE_INK));
                        }
                    }
                    if let Some(at) = event_at {
                        timings.borrow_mut().push(at.elapsed().as_secs_f64() * 1000.);
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full()
            .into_any_element(),
        );
    }
    layer.extend(cards);
    // With the pen, the page takes the pointer for ink, not for selection.
    if proto.pen {
        layer.push(
            div()
                .id("proto-pen-surface")
                .absolute()
                .inset_0()
                .cursor(CursorStyle::Crosshair)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        proto_ink(this, e.position, 0, cx);
                    }),
                )
                .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                    if e.dragging() {
                        proto_ink(this, e.position, 1, cx);
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, e: &MouseUpEvent, _, cx| {
                        proto_ink(this, e.position, 2, cx);
                    }),
                )
                .into_any_element(),
        );
    }
    layer
}

fn proto_ink(this: &mut FileView, position: Point<Pixels>, phase: u8, cx: &mut Context<FileView>) {
    let Some(canvas) = this.proto_canvas() else {
        return;
    };
    let Some((page, x, y)) = canvas.locate_pointer(position) else {
        return;
    };
    canvas.proto.ink(page, x, y, phase);
    cx.notify();
}

/// A note's card at `(left, top)` (document pixels), `scale` pixels per point: its fill (turned by the tilt while it
/// rests), its handwritten line, its typed line and its ink, fading to the peek's opacity when peeked.
fn card(note: &Note, (left, top): (f32, f32), scale: f32, proto: &Proto, cx: &mut Context<FileView>) -> AnyElement {
    let id = note.id;
    let editing = proto.editing == Some(id);
    let tilt = if editing { 0. } else { proto.tilt };
    let (wide, high) = (note.size.0 * scale, note.size.1 * scale);
    let fill = hue(note.hue);
    let ink: Vec<Vec<(f32, f32)>> = note.ink.clone();
    let text = |size: f32| (size * scale).max(7.);
    let mut body = div()
        .id(("proto-note", id))
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(wide))
        .h(px(high))
        .role(gpui_kit::accesskit::Role::Note)
        .aria_label(format!(
            "Note on page {}: {} {}",
            note.page.map_or(0, |p| p + 1),
            note.hand,
            note.typed
        ))
        .cursor_pointer()
        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
            if let Some(canvas) = this.proto_canvas() {
                if *over {
                    canvas.proto.hovered = Some(id);
                } else if canvas.proto.hovered == Some(id) {
                    canvas.proto.hovered = None;
                }
                cx.notify();
            }
        }))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if let Some(canvas) = this.proto_canvas() {
                    canvas.proto.editing = Some(id);
                    cx.notify();
                }
            }),
        );
    // The fill: level, or turned as a path (GPUI turns no box, only paths and SVGs).
    if tilt == 0. {
        body = body.bg(fill).rounded(px(3.)).shadow(vec![
            BoxShadow {
                color: hsla(0., 0., 0., 0.08),
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
                inset: false,
            },
            BoxShadow {
                color: hsla(0., 0., 0., 0.35),
                offset: point(px(0.), px(8.)),
                blur_radius: px(14.),
                spread_radius: px(-8.),
                inset: false,
            },
        ]);
        if editing {
            body = body.border(px(1.5)).border_color(hsla(0., 0., 0.07, 1.));
        }
    } else {
        body = body.child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let (cx0, cy0) = (f32::from(bounds.origin.x) + w / 2., f32::from(bounds.origin.y) + h / 2.);
                    let turn = |dx: f32, dy: f32, angle: f32| {
                        let (s, c) = angle.to_radians().sin_cos();
                        point(px(cx0 + dx * c - dy * s), px(cy0 + dx * s + dy * c))
                    };
                    let quad = |grow: f32, down: f32| {
                        let mut b = PathBuilder::fill();
                        let corners = [
                            (-w / 2. - grow, -h / 2. - grow + down),
                            (w / 2. + grow, -h / 2. - grow + down),
                            (w / 2. + grow, h / 2. + grow + down),
                            (-w / 2. - grow, h / 2. + grow + down),
                        ];
                        b.add_polygon(&corners.map(|(x, y)| turn(x, y, tilt)), true);
                        b.build().ok()
                    };
                    // Paths take no blur: a soft shadow from six faint layers, each lower and wider than the last.
                    for layer in (1..=6).rev() {
                        let layer = layer as f32;
                        if let Some(path) = quad(layer * 1.2 - 3., 2. + layer * 1.3) {
                            window.paint_path(path, hsla(0., 0., 0., 0.035));
                        }
                    }
                    if let Some(path) = quad(0., 0.) {
                        window.paint_path(path, fill);
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    }
    let words = div()
        .absolute()
        .inset_0()
        .p(px(10. * scale))
        .flex()
        .flex_col()
        .gap(px(4. * scale))
        .text_color(hue(NOTE_INK))
        .when(!note.hand.is_empty(), |d| {
            d.child(div().text_size(px(text(13.))).italic().child(note.hand.clone()))
        })
        .when(!note.typed.is_empty(), |d| {
            d.child(
                div()
                    .text_size(px(text(10.)))
                    .line_height(px(text(13.)))
                    .child(note.typed.clone()),
            )
        })
        .child(div().flex_1())
        .when_some(note.page, |d, page| {
            d.child(
                div()
                    .text_size(px(text(8.)))
                    .opacity(0.7)
                    .child(format!("p. {}", page.saturating_sub(13))),
            )
        });
    body = body.child(words);
    if !ink.is_empty() {
        body = body.child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    for stroke in &ink {
                        let pts: Vec<(f32, f32)> = stroke
                            .iter()
                            .map(|(x, y)| {
                                (
                                    f32::from(bounds.origin.x) + x * scale,
                                    f32::from(bounds.origin.y) + y * scale,
                                )
                            })
                            .collect();
                        if let Some(path) = super::pdf_notes_measure::stroke_path(&pts, (1.6 * scale).max(1.)) {
                            window.paint_path(path, hue(NOTE_INK));
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    }
    let target = if proto.peeked(id) { proto.alpha } else { 1. };
    let faded = crate::motion::fade_to(body, ("proto-note-fade", id), target).into_any_element();
    if !editing {
        return faded;
    }
    // Editing: the colour and pen strip over it.
    let strip = h_flex()
        .absolute()
        .left(px(left - 8.))
        .top(px(top - 42.))
        .h(px(34.))
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .rounded(px(12.))
        .bg(hsla(0., 0., 0.11, 1.))
        .children(HUES.iter().map(|h| {
            div()
                .size(px(14.))
                .rounded(px(7.))
                .bg(hue(*h))
                .when(*h == note.hue, |d| d.border_2().border_color(hsla(0., 0., 0.96, 1.)))
        }));
    div().child(faded).child(strip).into_any_element()
}

/// Flags, the desk and lifted notes: over the view, not scrolled with the pages.
pub(super) fn view_layer(
    pdf: &PdfPages,
    canvas: &Canvas,
    placed: &Layout,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> Vec<AnyElement> {
    let proto = &canvas.proto;
    let (view_w, view_h) = canvas.view_size(placed.width);
    let (sx, sy) = canvas.scrolled();
    let inset = placed.inset;
    let in_view = placed.visible(sy + inset, sy + view_h);
    let (first, last) = (in_view.start, in_view.end.saturating_sub(1));
    let current = canvas.current_page();
    let book = canvas.is_book();
    // The edges flags stick out of: the current page's (a spread's outer edges), in view pixels.
    let (left_page, right_page) = if book {
        let left = if (current + 1) % 2 == 0 {
            current
        } else {
            current.saturating_sub(1)
        };
        let right = if (current + 1) % 2 == 0 {
            (current + 1).min(placed.pages.len() - 1)
        } else {
            current
        };
        (left, right)
    } else {
        (current, current)
    };
    let edge_left = placed.pages[left_page][0] - sx;
    let edge_right = placed.pages[right_page][2] - sx;
    let [_, page_top, _, page_bottom] = placed.pages[current];
    let (page_top, page_bottom) = (page_top - sy, page_bottom - sy);
    // The note's height on its page, as a place on the view: on the page while it shows whole, else on a rail the
    // view's height (Continuous zoomed past the view's height).
    let whole = page_top >= inset - 1. && page_bottom <= view_h + 1.;
    let y_of = |note: &Note| {
        let page = note.page.unwrap_or(0);
        let f = note.at.1 / (placed.pages[page][3] - placed.pages[page][1]).max(1.) * placed.scale;
        if whole {
            page_top + f * (page_bottom - page_top)
        } else {
            inset + 8. + f * (view_h - inset - 16.)
        }
    };
    let (h, reach) = (proto.flag_h, proto.reach);
    let ground_left = edge_left;
    let ground_right = view_w - edge_right;
    let mut layer = Vec::new();
    for ahead in [false, true] {
        let mut flags: Vec<(f32, &Note)> = proto
            .notes
            .iter()
            .filter(|n| !n.lifted)
            .filter_map(|n| {
                let page = n.page?;
                let side = if ahead { page > last } else { page < first };
                side.then(|| (y_of(n), n))
            })
            .collect();
        flags.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ys: Vec<f32> = flags.iter().map(|(y, _)| *y - h / 2.).collect();
        let slots = stack(&ys, h, 2., h, inset + 4., view_h - 4.);
        let ground = if ahead { ground_right } else { ground_left };
        let out = (ground - 2.).clamp(0., reach);
        // A flag that merged lies under the flag above it, as stacked paper flags do: each a step further out and down.
        let mut under: Vec<(f32, u32, usize)> = Vec::new();
        let mut above: Option<f32> = None;
        for ((_, note), slot) in flags.iter().zip(&slots) {
            match slot {
                Slot::At(y) => above = Some(*y),
                Slot::Merged => {
                    if let Some(y) = above {
                        let depth = under.iter().filter(|(at, ..)| *at == y).count();
                        if depth < 2 {
                            under.push((y, note.hue, depth + 1));
                        }
                    }
                }
            }
        }
        for (y, colour, depth) in &under {
            let step = 3. * *depth as f32;
            let x = if ahead {
                edge_right + out - reach + step
            } else {
                edge_left - out - step
            };
            layer.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y + step))
                    .w(px(reach))
                    .h(px(h))
                    .bg(hue(*colour))
                    .border_1()
                    .border_color(hsla(0., 0., 0., 0.18))
                    .rounded(px(3.))
                    .into_any_element(),
            );
        }
        for ((_, note), slot) in flags.iter().zip(slots) {
            let Slot::At(y) = slot else { continue };
            let x = if ahead {
                edge_right + out - reach
            } else {
                edge_left - out
            };
            let label = pdf.page_name(note.page.unwrap_or(0) + 1);
            let id = note.id;
            layer.push(
                div()
                    .id(("proto-flag", id))
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(reach))
                    .h(px(h))
                    .bg(hue(note.hue))
                    .rounded(px(3.))
                    .flex()
                    .items_center()
                    .when(ahead, |d| d.justify_end().pr(px(3.)))
                    .when(!ahead, |d| d.pl(px(3.)))
                    .text_size(px(9.))
                    .text_color(hue(NOTE_INK))
                    .cursor_pointer()
                    .role(gpui_kit::accesskit::Role::Button)
                    .aria_label(format!("Note on page {label}: {}", note.typed))
                    .child(label)
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if let Some(canvas) = this.proto_canvas() {
                            canvas.proto.flag_hover = over.then_some(id);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.proto_jump(id, cx)))
                    .into_any_element(),
            );
        }
    }
    // The flag preview.
    if let Some(note) = proto.flag_hover.and_then(|id| proto.notes.get(id)) {
        let ahead = note.page.unwrap_or(0) > last;
        let y = y_of(note) - 20.;
        let x = if ahead { edge_right - 220. } else { edge_left + 12. };
        layer.push(
            div()
                .absolute()
                .left(px(x.max(4.)))
                .top(px(y.max(inset + 4.)))
                .w(px(200.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(palette.menu)
                .border_1()
                .border_color(palette.border)
                .text_size(px(12.))
                .text_color(palette.foreground)
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(palette.secondary)
                        .child(format!("p. {}", pdf.page_name(note.page.unwrap_or(0) + 1))),
                )
                .child(note.typed.clone())
                .into_any_element(),
        );
    }
    // The desk: lifted notes and loose ones, on the ground right of the pages when it is wide enough, else a pile in
    // the corner that opens into a column over the pages.
    let desk_notes: Vec<&Note> = proto.notes.iter().filter(|n| n.lifted || n.page.is_none()).collect();
    let card_w = NOTE_SIZE.0 * 0.6_f32.max(placed.scale.min(1.));
    let card_h = NOTE_SIZE.1 * 0.6_f32.max(placed.scale.min(1.));
    let room = ground_right - reach - 12.;
    let parked = room >= card_w + 16.;
    if parked || proto.desk_open {
        let x = if parked {
            edge_right + reach + (room - card_w) / 2.
        } else {
            view_w - card_w - 16.
        };
        let mut y = inset + 16.;
        for note in &desk_notes {
            layer.push(desk_card(note, (x, y), (card_w, card_h), cx));
            y += card_h + if note.lifted { 64. } else { 40. };
        }
    } else if !desk_notes.is_empty() {
        let lifted = desk_notes.iter().filter(|n| n.lifted).count();
        layer.push(
            div()
                .id("proto-desk-pile")
                .absolute()
                .right(px(16.))
                .bottom(px(16.))
                .h(px(32.))
                .px(px(12.))
                .rounded(px(16.))
                .bg(palette.menu)
                .border_1()
                .border_color(palette.border)
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(palette.foreground)
                .children(
                    desk_notes
                        .iter()
                        .take(3)
                        .map(|n| div().w(px(10.)).h(px(14.)).rounded(px(2.)).bg(hue(n.hue))),
                )
                .child(format!("Desk · {}", desk_notes.len()))
                .aria_label(format!("Desk: {} notes, {lifted} lifted", desk_notes.len()))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(canvas) = this.proto_canvas() {
                        canvas.proto.desk_open = !canvas.proto.desk_open;
                        cx.notify();
                    }
                }))
                .into_any_element(),
        );
    }
    layer
}

fn desk_card(note: &Note, (x, y): (f32, f32), (w, h): (f32, f32), cx: &mut Context<FileView>) -> AnyElement {
    let id = note.id;
    let card = div()
        .id(("proto-desk", id))
        .w(px(w))
        .min_h(px(h))
        .p(px(8.))
        .bg(hue(note.hue))
        .rounded(px(3.))
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.4),
            offset: point(px(0.), px(10.)),
            blur_radius: px(16.),
            spread_radius: px(-8.),
            inset: false,
        }])
        .text_color(hue(NOTE_INK))
        .text_size(px(11.))
        .role(gpui_kit::accesskit::Role::Note)
        .aria_label(format!(
            "{} note: {} {}",
            if note.lifted { "Lifted" } else { "Desk" },
            note.hand,
            note.typed
        ))
        .child(div().italic().child(note.hand.clone()))
        .child(note.typed.clone());
    let mut wrap = div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .flex()
        .flex_col()
        .items_start()
        .gap(px(8.))
        .child(card);
    if note.lifted {
        wrap = wrap.child(
            div()
                .id(("proto-put-back", id))
                .h(px(28.))
                .px(px(12.))
                .rounded(px(14.))
                .border_1()
                .border_color(hsla(0., 0., 0.5, 1.))
                .bg(hsla(0., 0., 0.12, 1.))
                .text_color(hsla(0., 0., 0.96, 1.))
                .text_size(px(12.))
                .flex()
                .items_center()
                .child("Put back")
                .aria_label("Put back")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(canvas) = this.proto_canvas() {
                        canvas.proto.put_back(id);
                        cx.notify();
                    }
                })),
        );
    }
    wrap.into_any_element()
}

/// Where a flag lands, or that it merged into the bundle above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Slot {
    At(f32),
    Merged,
}

/// Stack flags wanted at tops `ys` (sorted), `h` tall with `gap` between, within `[top, bottom]`: each takes its own
/// height, or is pushed down past the one above by at most `push`; one that would move further merges into the flag
/// above (a bundle with a count).
pub(super) fn stack(ys: &[f32], h: f32, gap: f32, push: f32, top: f32, bottom: f32) -> Vec<Slot> {
    let mut out = Vec::with_capacity(ys.len());
    let mut floor = top;
    for &y in ys {
        let want = y.clamp(top, bottom - h);
        let at = want.max(floor);
        if at - want <= push && at + h <= bottom {
            out.push(Slot::At(at));
            floor = at + h + gap;
        } else {
            out.push(Slot::Merged);
        }
    }
    out
}

/// The bundles `stack` makes: each placed flag followed by merged ones, as (top, how many merged).
pub(super) fn bundle_counts(ys: &[f32], h: f32, gap: f32, push: f32, top: f32, bottom: f32) -> Vec<(f32, usize)> {
    let mut out: Vec<(f32, usize)> = Vec::new();
    let mut last: Option<f32> = None;
    for slot in stack(ys, h, gap, push, top, bottom) {
        match slot {
            Slot::At(y) => last = Some(y),
            Slot::Merged => {
                if let Some(y) = last {
                    match out.last_mut() {
                        Some((at, n)) if *at == y => *n += 1,
                        _ => out.push((y, 1)),
                    }
                }
            }
        }
    }
    out
}

impl FileView {
    pub(super) fn proto_canvas(&mut self) -> Option<&mut Canvas> {
        match &mut self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } if pdf.mode != ReadMode::OnePage => pdf.canvas.as_mut(),
            _ => None,
        }
    }

    /// A flag's click: to its note's spot, which Back returns from.
    fn proto_jump(&mut self, id: usize, cx: &mut Context<Self>) {
        let width = self.width;
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let Some(canvas) = pdf.canvas.as_mut() else {
            return;
        };
        let Some(note) = canvas.proto.notes.get(id).cloned() else {
            return;
        };
        let Some(page) = note.page else {
            return;
        };
        let down = (note.at.1 / canvas.page_height(page)).clamp(0., 1.);
        let from = canvas.spot(width);
        if let Some(from) = from {
            pdf.history.jumped(from);
        }
        if let Some(canvas) = pdf.canvas.as_mut() {
            canvas.proto.flag_hover = None;
            canvas.show(Spot {
                page: page + 1,
                down: (down - 0.05).max(0.),
            });
        }
        cx.notify();
    }

    /// The prototype's keys on the page: L lifts, P toggles the pen, Esc ends editing then the pen; ⌥ held peeks.
    pub(super) fn proto_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(canvas) = self.proto_canvas() else {
            return false;
        };
        let proto = &mut canvas.proto;
        let plain = !event.keystroke.modifiers.modified();
        let took = match event.keystroke.key.as_str() {
            "l" if plain => {
                if let Some(id) = proto.editing.or(proto.hovered) {
                    proto.lift(id);
                }
                true
            }
            "p" if plain => {
                proto.pen = !proto.pen;
                true
            }
            "escape" if proto.editing.is_some() => {
                proto.editing = None;
                true
            }
            "escape" if proto.pen => {
                proto.pen = false;
                true
            }
            _ => false,
        };
        if took {
            cx.notify();
        }
        took
    }

    pub(super) fn proto_modifiers(&mut self, event: &ModifiersChangedEvent, cx: &mut Context<Self>) {
        if let Some(canvas) = self.proto_canvas()
            && canvas.proto.alt != event.modifiers.alt
        {
            canvas.proto.alt = event.modifiers.alt;
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn flags_take_their_own_height_are_pushed_a_little_then_merge() {
        let slots = stack(&[100., 110., 160., 170., 175.], 24., 2., 24., 0., 1000.);
        assert_eq!(slots[0], Slot::At(100.));
        assert_eq!(slots[1], Slot::At(126.));
        assert_eq!(slots[2], Slot::At(160.));
        assert_eq!(slots[3], Slot::At(186.));
        assert_eq!(slots[4], Slot::Merged);
    }
}
