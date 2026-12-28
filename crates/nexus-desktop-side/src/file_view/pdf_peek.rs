//! Peeking through the PDF reader's notes: the pointer resting on a card (`PEEK_DWELL`) fades it to `PEEK_ALPHA`, so
//! the text under it reads; holding ⌥ fades every card on the pages shown, and while it is held a press goes through a
//! card to the page (to select, or follow a link). A faded card keeps a thin edge in its hue at full strength, so its
//! place still shows on light paper. The card being typed in never fades, nor one being dragged. The fade in and out is
//! the reader's one hover fade (`motion::fade_to`), which turns around mid-way.
//!
//! Every card on a page draws through `pdf_cards::card`, a passage's too, and takes its peek there (`faded`, `edge`,
//! `hover`). Nothing here is a bitmap: the edge is a path over the card.

use super::super::pdf_notes::NoteId;
use super::pdf_cards::{CardState, NOTE_TILT, turned_corners};
use super::pdf_marks::PdfNotes;
use super::*;

/// How see-through a peeked card is: the most that keeps the page's text under it at 4.5:1, or three quarters of the
/// page's own contrast, on Light, Sepia and Dark pages alike (measured on a textbook's pages). PROVISIONAL.
pub(super) const PEEK_ALPHA: f32 = 0.16;
/// How long the pointer rests on a card before it fades: a pointer passing over one does not blink it. PROVISIONAL.
pub(super) const PEEK_DWELL: std::time::Duration = crate::motion::HOVER;
/// The edge a peeked card keeps, in logical pixels, at full strength in its hue.
const EDGE: f32 = 1.;

/// What peeks: the card the pointer rests on (and whether it has rested `PEEK_DWELL`), and whether ⌥ is held.
#[derive(Default)]
pub(super) struct Peek {
    hover: Option<(NoteId, bool)>,
    all: bool,
    _dwell: Option<Task<()>>,
}

impl Peek {
    /// The card the pointer is on, rested or not.
    pub(super) fn hovered(&self) -> Option<&NoteId> {
        self.hover.as_ref().map(|(id, _)| id)
    }

    /// Forget the card the pointer was on: it left the page (lifted, deleted).
    pub(super) fn forget(&mut self, id: &NoteId) {
        if self.hovered() == Some(id) {
            self.hover = None;
            self._dwell = None;
        }
    }
}

impl PdfNotes {
    /// Whether the card of `id` peeks now: ⌥ is held, or the pointer has rested on it; never while it is typed in or
    /// dragged.
    pub(super) fn peeks(&self, id: &NoteId) -> bool {
        if self.card_state(id) == CardState::Editing || self.dragging() == Some(id) {
            return false;
        }
        self.peek.all || self.peek.hover.as_ref().is_some_and(|(on, rested)| on == id && *rested)
    }
}

impl FileView {
    /// The pointer came onto (`over`) or left the card of `id`: resting on it `PEEK_DWELL` peeks it.
    pub(super) fn hover_note(&mut self, id: &NoteId, over: bool, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let peek = &mut pdf.notes.peek;
        if !over {
            if peek.hovered() == Some(id) {
                let rested = peek.hover.take().is_some_and(|(_, rested)| rested);
                peek._dwell = None;
                if rested {
                    cx.notify();
                }
            }
            return;
        }
        if peek.hovered() == Some(id) {
            return;
        }
        peek.hover = Some((id.clone(), false));
        let rested = id.clone();
        peek._dwell = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PEEK_DWELL).await;
            let _ = this.update(cx, |this, cx| {
                let Some(pdf) = this.pdf_mut() else {
                    return;
                };
                if let Some((on, done)) = pdf.notes.peek.hover.as_mut()
                    && *on == rested
                {
                    *done = true;
                    cx.notify();
                }
            });
        }));
    }

    /// ⌥ went down or up on the page.
    pub(super) fn peek_all(&mut self, held: bool, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut()
            && pdf.notes.peek.all != held
        {
            pdf.notes.peek.all = held;
            cx.notify();
        }
    }
}

/// The page's watch on ⌥: held, every card on the pages shown peeks. A modifier, not a key binding.
pub(super) fn with_peek<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element.on_modifiers_changed(
        cx.listener(|this, event: &ModifiersChangedEvent, _, cx| this.peek_all(event.modifiers.alt, cx)),
    )
}

/// The pointer resting on the card of `id` (`FileView::hover_note`).
pub(super) fn hover(id: &NoteId, cx: &mut Context<FileView>) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    let id = id.clone();
    cx.listener(move |this, over: &bool, _, cx| this.hover_note(&id, *over, cx))
}

/// A card's body, faded to `PEEK_ALPHA` while it peeks and back to solid when it stops, over `motion::HOVER`.
pub(super) fn faded(body: Stateful<Div>, id: &NoteId, peeked: bool) -> impl IntoElement {
    let target = if peeked { PEEK_ALPHA } else { 1. };
    crate::motion::fade_to(body, SharedString::from(format!("pdf-note-peek-{}", id.0)), target)
}

/// The edge a peeked card keeps, `size` big at `top` in its wrapper, in two tones (`pdf_outline.rs`: its hue alone is
/// under 3:1 on a light page): turned as the card's fill rests, at full strength while it peeks and gone otherwise.
pub(super) fn edge(id: &NoteId, peeked: bool, top: f32, size: [f32; 2], state: CardState) -> impl IntoElement {
    let tilt = if state == CardState::Editing { 0. } else { NOTE_TILT };
    let name = format!("pdf-note-edge-{}", id.0);
    let line = div()
        .absolute()
        .left_0()
        .top(px(top))
        .w(px(size[0]))
        .h(px(size[1]))
        .debug_selector(move || name.clone())
        .child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let wide = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
                    let middle = [
                        f32::from(bounds.origin.x) + wide[0] / 2.,
                        f32::from(bounds.origin.y) + wide[1] / 2.,
                    ];
                    // The halo just outside the card's edge, the ink just inside it.
                    for (grow, colour) in [
                        (EDGE / 2., super::pdf_outline::halo()),
                        (-EDGE / 2., super::pdf_outline::ink()),
                    ] {
                        let corners = turned_corners(middle, wide, grow, 0., tilt).map(|[x, y]| point(px(x), px(y)));
                        let mut path = PathBuilder::stroke(px(EDGE));
                        path.add_polygon(&corners, true);
                        if let Ok(path) = path.build() {
                            window.paint_path(path, colour);
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    crate::motion::fade_to(
        line,
        SharedString::from(format!("pdf-note-edge-fade-{}", id.0)),
        if peeked { 1. } else { 0. },
    )
}

#[cfg(test)]
#[path = "pdf_peek_tests.rs"]
mod ui_tests;
