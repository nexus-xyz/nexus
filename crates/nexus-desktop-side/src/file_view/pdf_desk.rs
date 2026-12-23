//! Loose notes on the desk: the ground around the PDF's pages is a desk, and a note made there is tied to no page
//! (`Kind::Desk`). With the Note tool in hand, a click on the ground beside the pages sticks one there, open to type in;
//! the card menu's New desk note makes one in the first free place down the column (or in the pile, when the pages leave
//! no ground). A loose note is a card like any other (`pdf_cards.rs` draws it: typed in, recoloured from its strip,
//! resized, deleted), held in the view's own pixels, so scrolling leaves it where it is and a view that narrows keeps it
//! whole on the ground (`Desk::keep` holds it as drawn; what was put is kept, so it returns when the ground widens).
//! Lifted notes wait on the same desk (`pdf_lift.rs`), and both share its pile when the ground is narrow.
//!
//! A note on the desk, loose or lifted, is dragged to move it. Dropped on the ground it stays there. Dropped on a page
//! it lands there: a loose note becomes a note stuck on that page, its top left where it was dropped; a lifted note is
//! put back, and the drop point is its new home. PROVISIONAL: a lifted note takes its new home from the drop
//! (`DROP_REHOMES`); with it off, a drop on a page puts it back at its old home.
//!
//! Esc is the cards' (`pdf_cards.rs`): a drag is cancelled first. Screen readers hear "Desk note: ...". Desk notes are
//! saved with the PDF's notes, per PDF. PROVISIONAL: they could be shared across PDFs instead.

use super::super::pdf_notes::{CARD_SIZE, Card, DeskSpot, Hue, Kind, Note, NoteId, PagePoint};
use super::pdf_cards::{STRIP_GAP, STRIP_HIGH, STRIP_WIDE};
use super::pdf_desk_place::{Desk, card_size};
use super::pdf_lift::{below, desk_of, page_scale, view_bounds};
use super::pdf_marks::{MarkupTool, PagePlace, PdfNotes};
use super::pdf_toolbar::TOOLBAR;
use super::*;

/// Whether a lifted note dragged back onto a page makes the drop point its new home (else it goes back to its old
/// one). PROVISIONAL.
const DROP_REHOMES: bool = true;

/// The page index a loose card is drawn as: no page the canvas or the engine has, so none of a page's own state
/// (its size, its drag bounds) is taken for it.
const DESK_PAGE: usize = usize::MAX - 1;

/// What a screen reader says of a loose note: that it is on the desk, and its words.
pub(super) fn spoken(words: &str) -> String {
    const MOST: usize = 200;
    let words = words.trim();
    if words.is_empty() {
        return "Desk note, empty".to_owned();
    }
    let mut end = words.len().min(MOST);
    while !words.is_char_boundary(end) {
        end -= 1;
    }
    let more = if end < words.len() { "…" } else { "" };
    format!("Desk note: {}{more}", &words[..end])
}

/// Where `note` lies on the desk: a loose note's spot, or a lifted note's. None for a note on its page.
pub(super) fn spot_of(note: &Note) -> Option<DeskSpot> {
    match &note.kind {
        Kind::Desk { at } => Some(*at),
        _ => note.lifted,
    }
}

/// Whether the note `id` is lifted off its page.
pub(super) fn is_lifted(notes: &PdfNotes, id: &NoteId) -> bool {
    notes
        .notes
        .as_ref()
        .and_then(|notes| notes.get(id))
        .is_some_and(|note| note.lifted.is_some())
}

/// A page under a window point: its number (from 1), where its top left is (window pixels), its scale, and its size
/// (points).
struct PageHit {
    page: usize,
    origin: [f32; 2],
    scale: f32,
    size: [f32; 2],
}

/// The page shown under `position` (window pixels), if any: on the canvas, one of its pages; one page at a time, the
/// page or spread drawn.
fn page_at(pdf: &PdfPages, position: Point<Pixels>) -> Option<PageHit> {
    if pdf.mode == ReadMode::OnePage {
        let image = pdf.image_bounds.get()?;
        let (sheets, _) = pdf.drawn.as_ref()?;
        return sheets.iter().find_map(|sheet| {
            let origin = [f32::from(image.origin.x) + sheet.left, f32::from(image.origin.y)];
            let (x, y) = (f32::from(position.x) - origin[0], f32::from(position.y) - origin[1]);
            ((0. ..=sheet.size.0).contains(&x) && (0. ..=sheet.size.1).contains(&y)).then(|| PageHit {
                page: sheet.page,
                origin,
                scale: sheet.scale,
                size: [sheet.size.0 / sheet.scale, sheet.size.1 / sheet.scale],
            })
        });
    }
    let view = view_bounds(pdf)?;
    let canvas = pdf.canvas.as_ref()?;
    let layout = canvas.layout.as_ref()?;
    let (scroll_x, scroll_y) = canvas.scrolled();
    let x = f32::from(position.x - view.origin.x) + scroll_x;
    let y = f32::from(position.y - view.origin.y) + scroll_y;
    layout
        .pages
        .iter()
        .enumerate()
        .find_map(|(n, [left, top, right, bottom])| {
            ((*left..=*right).contains(&x) && (*top..=*bottom).contains(&y)).then(|| PageHit {
                page: n + 1,
                origin: [
                    f32::from(view.origin.x) - scroll_x + left,
                    f32::from(view.origin.y) - scroll_y + top,
                ],
                scale: layout.scale,
                size: [(right - left) / layout.scale, (bottom - top) / layout.scale],
            })
        })
}

impl FileView {
    /// Stick a new loose note on the desk at `at` (kept on the ground) and open it to type in; with `pile`, the desk's
    /// pile opens to show it (the pages leave no ground). The Note tool goes back to the pointer.
    fn add_desk_note(
        &mut self,
        at: DeskSpot,
        pile: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteId> {
        let pdf = self.pdf_mut()?;
        pdf.notes.tool = MarkupTool::None;
        let notes = pdf.notes.notes.as_mut()?;
        let note = Note::new(Kind::Desk { at }, Hue::default(), Some(Card::default()));
        let id = note.id.clone();
        if notes.add(note).is_err() {
            log::warn!("a PDF's notes are full; no note was added");
            cx.notify();
            return None;
        }
        pdf.notes.selected = Some(id.clone());
        if pile {
            pdf.notes.lift.pile_open = true;
        }
        self.notes_changed(cx);
        self.start_editing(&id, window, cx);
        Some(id)
    }

    /// The Note tool's click at `position` (window pixels) on the ground: a note whose top left is there.
    fn place_desk_note(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let (Some(view), Some(desk)) = (view_bounds(pdf), desk_of(pdf)) else {
            return;
        };
        let size = card_size(CARD_SIZE, page_scale(pdf).unwrap_or(1.));
        let at = DeskSpot {
            x: f32::from(position.x - view.origin.x),
            y: f32::from(position.y - view.origin.y),
        };
        self.add_desk_note(desk.keep(at, size, 0.), !desk.has_room(size[0]), window, cx);
    }

    /// The card menu's New desk note: in the first free place down the desk's column.
    pub(super) fn new_desk_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_card_menu(cx);
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let (Some(desk), Some(notes)) = (desk_of(pdf), pdf.notes.notes.as_ref()) else {
            return;
        };
        let scale = page_scale(pdf).unwrap_or(1.);
        let size = card_size(CARD_SIZE, scale);
        let taken: Vec<_> = notes
            .all()
            .iter()
            .filter_map(|note| {
                let size = card_size(note.card.as_ref()?.size, scale);
                Some((spot_of(note)?, [size[0], size[1] + below(note)]))
            })
            .collect();
        let at = desk.next_free(&taken, size, 0.);
        self.add_desk_note(at, !desk.has_room(size[0]), window, cx);
    }

    /// The card of `id`, dragged on the desk, is dropped: at `at` (points) and `size`, at `scale` (logical pixels per
    /// point). Answers whether it is a note on the desk, which this took. On the ground it stays where it was dropped;
    /// with its middle on a page it lands there (see the module's note). A pile that is open takes no move.
    pub(super) fn drop_on_desk(
        &mut self,
        id: &NoteId,
        at: [f32; 2],
        size: [f32; 2],
        scale: f32,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let (Some(view), Some(note)) = (
            view_bounds(pdf),
            pdf.notes.notes.as_ref().and_then(|notes| notes.get(id)).cloned(),
        ) else {
            return false;
        };
        let loose = matches!(note.kind, Kind::Desk { .. });
        if !loose && note.lifted.is_none() {
            return false;
        }
        let top_left = [at[0] * scale, at[1] * scale];
        let size_px = size.map(|side| side * scale);
        let corner = point(view.origin.x + px(top_left[0]), view.origin.y + px(top_left[1]));
        let middle = corner + point(px(size_px[0] / 2.), px(size_px[1] / 2.));
        let page = page_at(pdf, middle);
        let desk = desk_of(pdf);
        // A passage's card is placed from the passage's first line where it is found now, as it is drawn.
        let line = super::pdf_passages::card_at(pdf, &note)
            .zip(note.card.as_ref())
            .map(|(at, card)| PagePoint::new(at.page, at.x - card.offset[0], at.y - card.offset[1]));
        let Some(notes) = pdf.notes.notes.as_mut() else {
            return true;
        };
        let changed = if let Some(hit) = page {
            let home = [0, 1].map(|n| {
                let from_page = (f32::from(if n == 0 { corner.x } else { corner.y }) - hit.origin[n]) / hit.scale;
                from_page.min(hit.size[n] - size[n]).max(0.)
            });
            notes.update(id, |note| land(note, hit.page, home, line))
        } else if let Some(desk) = desk.filter(|desk| desk.has_room(size_px[0])) {
            let spot = desk.keep(
                DeskSpot {
                    x: top_left[0],
                    y: top_left[1],
                },
                size_px,
                below(&note),
            );
            notes.update(id, |note| match &mut note.kind {
                Kind::Desk { at } => *at = spot,
                _ => note.lifted = Some(spot),
            })
        } else {
            Ok(false)
        };
        pdf.notes.lift.forget_hover(id);
        if matches!(changed, Ok(true)) {
            self.notes_changed(cx);
        }
        true
    }
}

/// `note`, dropped on the page `page` with its top left at `home` (points): a loose note is stuck there; a lifted one is
/// put back, at the drop point when it is a card stuck on a page (`DROP_REHOMES`), or moved by as much from its
/// passage when it is on the passage's own page, else at its old home. A passage is where `line` says it is found now
/// (its first line's top left), else where it was marked.
fn land(note: &mut Note, page: usize, home: [f32; 2], line: Option<PagePoint>) {
    match &mut note.kind {
        Kind::Desk { .. } => {
            note.kind = Kind::Spot {
                at: PagePoint::new(page, home[0], home[1]),
            };
        }
        Kind::Spot { at } if DROP_REHOMES => *at = PagePoint::new(page, home[0], home[1]),
        Kind::Passage(passage) if DROP_REHOMES && line.unwrap_or(passage.at).page == page => {
            let line = line.unwrap_or(passage.at);
            if let Some(card) = &mut note.card {
                card.offset = [home[0] - line.x, home[1] - line.y];
            }
        }
        _ => {}
    }
    note.lifted = None;
}

/// The Note tool's catcher on the ground right of the pages: a click there sticks a loose note, when the ground has room
/// for a card. None otherwise (a pile takes notes from the card menu).
pub(super) fn ground(pdf: &PdfPages, view: (f32, f32), cx: &mut Context<FileView>) -> Option<AnyElement> {
    if pdf.notes.tool != MarkupTool::Note || pdf.notes.notes.is_none() {
        return None;
    }
    let desk = desk_of(pdf)?;
    let wide = card_size(CARD_SIZE, page_scale(pdf).unwrap_or(1.))[0];
    if !desk.has_room(wide) {
        return None;
    }
    Some(
        div()
            .id("pdf-desk-catcher")
            .debug_selector(|| "pdf-desk-catcher".into())
            .absolute()
            .left(px(desk.pages_right.max(0.)))
            .top(px(TOOLBAR))
            .w(px(desk.ground()))
            .h(px((view.1 - TOOLBAR).max(0.)))
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.place_desk_note(event.position, window, cx);
                }),
            )
            .into_any_element(),
    )
}

/// A loose note on the desk at `at` (the view's pixels, kept on the ground), at the desk card's `scale`: the card as on
/// a page (`pdf_cards::card`), with room kept over it for its strip while it is typed in.
pub(super) fn loose_card(
    pdf: &PdfPages,
    note: &Note,
    at: DeskSpot,
    scale: f32,
    desk: &Desk,
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    let card = note.card.as_ref()?;
    let scale = scale.max(f32::EPSILON);
    let at = if pdf.notes.editing() == Some(&note.id) {
        let size = card.size.map(|side| side * scale);
        let kept = desk.keep(at, [size[0].max(STRIP_WIDE), size[1]], 0.);
        DeskSpot {
            x: kept.x,
            y: kept.y.max(desk.top + STRIP_HIGH + STRIP_GAP),
        }
    } else {
        at
    };
    let place = PagePlace {
        page: DESK_PAGE,
        origin: [0., 0.],
        scale,
    };
    super::pdf_cards::card(pdf, note, place, [at.x / scale, at.y / scale], cx)
}

/// Esc in a loose note being typed in: the desk's layer is not inside the page's element, so the page's own Esc does not
/// see it. The same order as the page's (`pdf_cards.rs`): typing ends, then a menu closes, then the tool in hand or the
/// note selected goes.
pub(super) fn with_escape<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element.on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape"
            && (this.escape_note_edit(window, cx) || this.close_pdf_menus(cx) || this.escape_note_tools(window, cx))
        {
            cx.stop_propagation();
        }
    }))
}

/// The card menu's New desk note.
pub(super) fn menu_item(palette: Palette, cx: &mut Context<FileView>) -> Stateful<Div> {
    use crate::ui::menu::menu_item_hover;
    h_flex()
        .id("pdf-new-desk-note")
        .debug_selector(|| "pdf-new-desk-note".into())
        .h(px(28.))
        .px(px(8.))
        .gap(px(12.))
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| menu_item_hover(style, palette))
        .child(div().flex_1().child("New desk note"))
        .on_click(cx.listener(|this, _, window, cx| this.new_desk_note(window, cx)))
}

#[cfg(test)]
#[path = "pdf_desk_tests.rs"]
mod ui_tests;

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_screen_reader_hears_a_loose_note_as_on_the_desk() {
        assert_eq!(spoken(" Ask about the prior "), "Desk note: Ask about the prior");
        assert_eq!(spoken(""), "Desk note, empty");
        assert!(spoken(&"σ".repeat(150)).ends_with('…'));
    }

    #[test]
    fn a_loose_note_dropped_on_a_page_is_stuck_there_and_a_lifted_one_is_put_back_at_the_drop() {
        let mut loose = Note::new(
            Kind::Desk {
                at: DeskSpot { x: 900., y: 100. },
            },
            Hue::Mint,
            None,
        );
        land(&mut loose, 3, [20., 30.], None);
        assert_eq!(
            loose.kind,
            Kind::Spot {
                at: PagePoint::new(3, 20., 30.)
            }
        );
        assert_eq!(loose.lifted, None);

        let mut lifted = Note::new(
            Kind::Spot {
                at: PagePoint::new(1, 10., 10.),
            },
            Hue::Ice,
            None,
        );
        lifted.lifted = Some(DeskSpot { x: 900., y: 100. });
        land(&mut lifted, 2, [50., 60.], None);
        assert_eq!(
            lifted.kind,
            Kind::Spot {
                at: PagePoint::new(2, 50., 60.)
            }
        );
        assert_eq!(lifted.lifted, None, "put back");
    }

    #[test]
    fn a_lifted_passage_card_dropped_on_a_page_keeps_its_place_from_where_the_passage_is_found_now() {
        use crate::pdf_anchor::{TextAnchor, TextPosition, TextQuote};
        use crate::pdf_notes::Passage;
        // Marked on page 2; found now on page 3, its first line at (72, 300).
        let mut passage = Note::new(
            Kind::Passage(Passage {
                anchor: TextAnchor {
                    quote: TextQuote {
                        exact: "deep networks".into(),
                        prefix: String::new(),
                        suffix: String::new(),
                    },
                    position: TextPosition { page: 2, start: 0 },
                },
                at: PagePoint::new(2, 72., 100.),
                text: "deep networks".into(),
            }),
            Hue::Iris,
            Some(Card::default()),
        );
        passage.lifted = Some(DeskSpot { x: 900., y: 100. });
        let line = Some(PagePoint::new(3, 72., 300.));
        // Dropped on page 3, where it is found: its card sits where it was dropped, measured from that line.
        let mut dropped = passage.clone();
        land(&mut dropped, 3, [100., 340.], line);
        assert_eq!(dropped.card.as_ref().unwrap().offset, [28., 40.]);
        assert_eq!(dropped.lifted, None);
        // Dropped on the page it was first marked on, no longer its own: it goes back as it was.
        let mut elsewhere = passage.clone();
        land(&mut elsewhere, 2, [100., 140.], line);
        assert_eq!(elsewhere.card, passage.card);
        assert_eq!(elsewhere.lifted, None);
    }

    #[test]
    fn a_note_is_on_the_desk_when_it_is_loose_or_lifted() {
        let spot = DeskSpot { x: 5., y: 6. };
        let loose = Note::new(Kind::Desk { at: spot }, Hue::Mint, None);
        assert_eq!(spot_of(&loose), Some(spot));
        let mut stuck = Note::new(
            Kind::Spot {
                at: PagePoint::new(1, 1., 1.),
            },
            Hue::Mint,
            None,
        );
        assert_eq!(spot_of(&stuck), None);
        stuck.lifted = Some(spot);
        assert_eq!(spot_of(&stuck), Some(spot));
    }
}
