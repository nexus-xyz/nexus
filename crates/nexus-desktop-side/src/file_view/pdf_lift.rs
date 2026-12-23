//! Lifting a note off the PDF's page onto the desk beside it, and putting it back exactly where it was. L lifts the note
//! under the pointer (or the one selected) and L again puts it back; a card dragged off its page and dropped beside the
//! pages lifts there; its right-click menu has Lift off and Put back. A lifted note keeps its home on the page untouched
//! (page and points, `Note::lifted` holds only its place on the desk), so putting it back lands it on the same point at
//! any zoom and in any layout, and its spot stays outlined (dashed, two-toned, tinted in its hue) until it is back. On
//! the desk it lies beside the pages with a Put back pill under it, or, when the pages leave too little room, in the
//! "Desk · N" pile at the view's bottom right, which opens into a column over the pages (`pdf_desk_place.rs` holds the
//! geometry). The lifted state is saved with the notes.
//!
//! Esc: a drag off the page is cancelled first (the card stays home, `pdf_cards.rs`); the open pile closes with the
//! page's popovers. Screen readers hear a lifted note as lifted, and from which page; Put back is a button.

use super::super::pdf_notes::{DeskSpot, Kind, Note, NoteId, Notes};
use super::pdf_cards::{Grip, NOTE_TILT, WORDS_LEAST, WORDS_LINE, WORDS_PAD, WORDS_SIZE, card_ink, paint_turned};
use super::pdf_desk_place::{Desk, PILE_HIGH, PILE_INSET, PILL_GAP, PILL_HIGH, card_size, desk_scale, pile_column};
use super::pdf_marks::PagePlace;
use super::pdf_toolbar::TOOLBAR;
use super::*;

// The lift key on a PDF page (`main.rs`).
actions!(file_view, [LiftPdfNote]);

/// The lift key: lifts the note under the pointer or selected, and puts a lifted one back.
pub const LIFT_KEYS: &str = "l";

/// The dashed outline left at a lifted note's home: its width, and its dashes and gaps (logical pixels).
const HOME_LINE: f32 = 1.5;
const HOME_DASH: [f32; 2] = [4., 3.];
/// The opacity of the hue that tints the spot inside the outline.
const HOME_TINT: f32 = 0.2;
/// The size of a desk card's foot (its page, "lifted"), in points as the card's words.
const FOOT_SIZE: f32 = 10.;

/// The desk's own state: whether the pile is open, the desk card the pointer is on, and where the view's layer was
/// painted (window pixels), to place the desk and a drop on it.
#[derive(Default)]
pub(super) struct Lift {
    pub(super) pile_open: bool,
    hover: Option<NoteId>,
    view: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Lift {
    /// The pointer is no longer on the desk card `id`: it moved to a page or was deleted.
    pub(super) fn forget_hover(&mut self, id: &NoteId) {
        if self.hover.as_ref() == Some(id) {
            self.hover = None;
        }
    }

    /// Whether Esc is the desk's: its pile is open.
    pub(super) fn takes_escape(&self) -> bool {
        self.pile_open
    }
}

/// Whether `note` lifts off its page: a card on a page (stuck there, or a passage's).
pub(super) fn liftable(note: &Note) -> bool {
    matches!(note.kind, Kind::Spot { .. } | Kind::Passage(_)) && note.card.is_some()
}

/// A card at `at`, `size` big (points), on a page `page` big, dragged `by` points: whether its middle left the page.
pub(super) fn off_page(at: [f32; 2], size: [f32; 2], page: [f32; 2], by: [f32; 2]) -> bool {
    let middle = [at[0] + by[0] + size[0] / 2., at[1] + by[1] + size[1] / 2.];
    middle[0] < 0. || middle[0] > page[0] || middle[1] < 0. || middle[1] > page[1]
}

/// What a screen reader says of a lifted note: that it is lifted, from which page (as printed), and its words.
fn spoken(page: &str, words: &str) -> String {
    const MOST: usize = 200;
    let words = words.trim();
    if words.is_empty() {
        return format!("Lifted note from page {page}, empty");
    }
    let mut end = words.len().min(MOST);
    while !words.is_char_boundary(end) {
        end -= 1;
    }
    let more = if end < words.len() { "…" } else { "" };
    format!("Lifted note from page {page}: {}{more}", &words[..end])
}

/// The scale the pages show at, logical pixels per point.
pub(super) fn page_scale(pdf: &PdfPages) -> Option<f32> {
    if pdf.mode == ReadMode::OnePage {
        pdf.drawn.as_ref()?.0.first().map(|sheet| sheet.scale)
    } else {
        pdf.canvas.as_ref()?.layout.as_ref().map(|layout| layout.scale)
    }
}

/// Where the view's layer was painted (window pixels): the canvas's view until the layer has been.
pub(super) fn view_bounds(pdf: &PdfPages) -> Option<Bounds<Pixels>> {
    pdf.notes.lift.view.get().or_else(|| {
        pdf.canvas
            .as_ref()
            .filter(|_| pdf.mode != ReadMode::OnePage)
            .and_then(|canvas| canvas.view.get())
    })
}

/// The desk of the view as it shows now: the right edge of the pages in view.
pub(super) fn desk_of(pdf: &PdfPages) -> Option<Desk> {
    let view = view_bounds(pdf)?;
    let size = [f32::from(view.size.width), f32::from(view.size.height)];
    let pages_right = if pdf.mode == ReadMode::OnePage {
        f32::from(pdf.image_bounds.get()?.right() - view.origin.x)
    } else {
        let canvas = pdf.canvas.as_ref()?;
        let layout = canvas.layout.as_ref()?;
        let (x, y) = canvas.scrolled();
        layout
            .visible(y + layout.inset, y + size[1])
            .map(|page| layout.pages[page][2])
            .reduce(f32::max)?
            - x
    };
    Some(Desk {
        view: size,
        top: TOOLBAR,
        pages_right,
    })
}

/// Whether the window point `position` lies on a page shown.
fn over_pages(pdf: &PdfPages, position: Point<Pixels>) -> bool {
    if pdf.mode == ReadMode::OnePage {
        return pdf.image_bounds.get().is_some_and(|page| page.contains(&position));
    }
    let (Some(canvas), Some(view)) = (pdf.canvas.as_ref(), view_bounds(pdf)) else {
        return false;
    };
    let Some(layout) = canvas.layout.as_ref() else {
        return false;
    };
    let (scroll_x, scroll_y) = canvas.scrolled();
    let x = f32::from(position.x - view.origin.x) + scroll_x;
    let y = f32::from(position.y - view.origin.y) + scroll_y;
    layout
        .pages
        .iter()
        .any(|[left, top, right, bottom]| (*left..=*right).contains(&x) && (*top..=*bottom).contains(&y))
}

/// What hangs under a lifted card on the desk: its Put back pill.
const BELOW: f32 = PILL_GAP + PILL_HIGH;

/// The notes on the desk, lifted and loose (`pdf_desk.rs`), in the order they lie there (down, then across), each with
/// its size there.
fn lifted(notes: &Notes, scale: f32) -> Vec<(&Note, DeskSpot, [f32; 2])> {
    let mut lifted: Vec<_> = notes
        .all()
        .iter()
        .filter_map(|note| {
            Some((
                note,
                super::pdf_desk::spot_of(note)?,
                card_size(note.card.as_ref()?.size, scale),
            ))
        })
        .collect();
    lifted.sort_by(|a, b| {
        a.1.y
            .total_cmp(&b.1.y)
            .then(a.1.x.total_cmp(&b.1.x))
            .then(a.0.id.cmp(&b.0.id))
    });
    lifted
}

impl FileView {
    /// Lift the note `id` off its page onto the desk: dropped at `drop` (window pixels), else at the first free place
    /// down the desk's column. Its home stays as it was. Answers whether it lifted.
    pub(super) fn lift_note(
        &mut self,
        id: &NoteId,
        drop: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let scale = page_scale(pdf).unwrap_or(1.);
        let desk = desk_of(pdf);
        let view = view_bounds(pdf);
        let Some(notes) = pdf.notes.notes.as_ref() else {
            return false;
        };
        let Some(card) = notes
            .get(id)
            .filter(|note| liftable(note) && note.lifted.is_none())
            .and_then(|note| note.card.as_ref())
        else {
            return false;
        };
        let size = card_size(card.size, scale);
        let spot = match (desk, drop, view) {
            (Some(desk), Some(drop), Some(view)) => desk.keep(
                DeskSpot {
                    x: f32::from(drop.x - view.origin.x) - size[0] / 2.,
                    y: f32::from(drop.y - view.origin.y) - size[1] / 2.,
                },
                size,
                BELOW,
            ),
            (Some(desk), ..) => {
                let taken: Vec<_> = lifted(notes, scale)
                    .into_iter()
                    .map(|(_, at, size)| (at, [size[0], size[1] + BELOW]))
                    .collect();
                desk.next_free(&taken, size, BELOW)
            }
            (None, ..) => DeskSpot { x: 0., y: 0. },
        };
        if pdf.notes.editing() == Some(id) {
            self.stop_editing(true, window, cx);
        }
        self.close_card_menu(cx);
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        pdf.notes.peek.forget(id);
        let Some(notes) = pdf.notes.notes.as_mut() else {
            return false;
        };
        if !matches!(notes.update(id, |note| note.lifted = Some(spot)), Ok(true)) {
            return false;
        }
        self.notes_changed(cx);
        true
    }

    /// The card of `id`, dragged off its page, is dropped at `drop` (window pixels): on the ground beside the pages it
    /// lifts there; on a page it does not (it stays on its own). Answers whether it lifted.
    pub(super) fn lift_dropped(
        &mut self,
        id: &NoteId,
        drop: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.pdf_mut().is_none_or(|pdf| over_pages(pdf, drop)) {
            return false;
        }
        self.lift_note(id, Some(drop), window, cx)
    }

    /// Put the lifted note `id` back on its page, exactly at its home. Answers whether it was lifted.
    pub(super) fn put_back_note(&mut self, id: &NoteId, cx: &mut Context<Self>) -> bool {
        self.close_card_menu(cx);
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        if pdf.notes.lift.hover.as_ref() == Some(id) {
            pdf.notes.lift.hover = None;
        }
        let Some(notes) = pdf.notes.notes.as_mut() else {
            return false;
        };
        if notes.get(id).is_none_or(|note| note.lifted.is_none()) {
            return false;
        }
        if !matches!(notes.update(id, |note| note.lifted = None), Ok(true)) {
            return false;
        }
        self.notes_changed(cx);
        true
    }

    /// L: put back the note under the pointer (on the desk or the page) or selected when it is lifted, else lift it.
    /// Answers whether there was one.
    fn lift_or_put_back(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let notes = &pdf.notes;
        let Some(id) = notes
            .lift
            .hover
            .clone()
            .or_else(|| notes.peek.hovered().cloned())
            .or_else(|| notes.selected.clone())
        else {
            return false;
        };
        let Some(lifted) = notes
            .notes
            .as_ref()
            .and_then(|notes| notes.get(&id))
            .map(|note| note.lifted.is_some())
        else {
            return false;
        };
        if lifted {
            self.put_back_note(&id, cx)
        } else {
            self.lift_note(&id, None, window, cx)
        }
    }

    /// A press away from the desk card `id`, selected: it is let go.
    fn leave_desk_note(&mut self, id: &NoteId, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut()
            && pdf.notes.selected.as_ref() == Some(id)
        {
            pdf.notes.selected = None;
            cx.notify();
        }
    }

    /// The pointer came onto (`over`) or left the desk card of `id`: L puts it back.
    fn hover_desk_note(&mut self, id: &NoteId, over: bool) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let hover = &mut pdf.notes.lift.hover;
        if over {
            *hover = Some(id.clone());
        } else if hover.as_ref() == Some(id) {
            *hover = None;
        }
    }

    fn toggle_pile(&mut self, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            pdf.notes.lift.pile_open = !pdf.notes.lift.pile_open;
            cx.notify();
        }
    }
}

/// The lift key on a PDF page: L lifts the note under the pointer or selected, or puts a lifted one back; with none it
/// goes on.
pub(super) fn with_lift_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element.on_action(cx.listener(|this, _: &LiftPdfNote, window, cx| {
        if !this.lift_or_put_back(window, cx) {
            cx.propagate();
        }
    }))
}

/// A lifted card's home on the page `place` paints: its box at `at`, `size` big (points), outlined dashed in two tones
/// over a tint of its hue.
pub(super) fn home(note: &Note, place: PagePlace, at: [f32; 2], size: [f32; 2]) -> AnyElement {
    let [left, top] = place.at(at);
    let (wide, high) = (size[0] * place.scale, size[1] * place.scale);
    let hue: Hsla = rgb(note.hue.rgb()).into();
    let name = format!("pdf-note-home-{}", note.id.0);
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(wide))
        .h(px(high))
        .debug_selector(move || name.clone())
        .child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let inset = px(HOME_LINE / 2.);
                    let (left, top) = (bounds.left() + inset, bounds.top() + inset);
                    let (right, bottom) = (bounds.right() - inset, bounds.bottom() - inset);
                    let corners = [
                        point(left, top),
                        point(right, top),
                        point(right, bottom),
                        point(left, bottom),
                    ];
                    // The hue, faint, tints the spot; the dashes are two-toned, the ink over a halo 1 px wider each
                    // side (`pdf_outline.rs`): a pastel line alone is under 3:1 on a light page.
                    let mut tint = PathBuilder::fill();
                    tint.add_polygon(&corners, true);
                    if let Ok(path) = tint.build() {
                        window.paint_path(path, Hsla { a: HOME_TINT, ..hue });
                    }
                    for (width, colour) in [
                        (HOME_LINE + 2., super::pdf_outline::halo()),
                        (HOME_LINE, super::pdf_outline::ink()),
                    ] {
                        let mut line = PathBuilder::stroke(px(width)).dash_array(&HOME_DASH.map(px));
                        line.add_polygon(&corners, true);
                        if let Ok(path) = line.build() {
                            window.paint_path(path, colour);
                        }
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .into_any_element()
}

/// The menu's Lift off, or Put back for a note on the desk.
pub(super) fn menu_item(id: &NoteId, lifted: bool, palette: Palette, cx: &mut Context<FileView>) -> Stateful<Div> {
    use crate::shortcut_label::label;
    use crate::ui::menu::menu_item_hover;
    let id = id.clone();
    let (name, words) = if lifted {
        ("pdf-note-put-back", "Put back")
    } else {
        ("pdf-note-lift", "Lift off")
    };
    h_flex()
        .id(name)
        .debug_selector(move || name.into())
        .h(px(28.))
        .px(px(8.))
        .gap(px(12.))
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .hover(|style| menu_item_hover(style, palette))
        .child(div().flex_1().child(words))
        .child(
            div()
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(label(LIFT_KEYS)),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            if lifted {
                this.put_back_note(&id, cx);
            } else {
                this.lift_note(&id, None, window, cx);
            }
        }))
}

/// The desk, over the view (logical pixels, `view` big): the lifted notes beside the pages, each with Put back under
/// it, or the pile when the pages leave too little room. Always there, to measure the view.
pub(super) fn desk(pdf: &PdfPages, view: (f32, f32), cx: &mut Context<FileView>) -> AnyElement {
    let measured = pdf.notes.lift.view.clone();
    let mut layer = super::pdf_desk::with_escape(div().absolute().inset_0(), cx).child(
        gpui_kit::canvas(move |painted, _, _| measured.set(Some(painted)), |_, _, _, _| {})
            .absolute()
            .inset_0()
            .size_full(),
    );
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return layer.into_any_element();
    };
    let page_scale = page_scale(pdf).unwrap_or(1.);
    let lifted = lifted(notes, page_scale);
    if lifted.is_empty() {
        return layer.into_any_element();
    }
    let palette = cx.global::<crate::pages::Theme>().0;
    let scale = desk_scale(page_scale);
    let desk = desk_of(pdf).unwrap_or(Desk {
        view: [view.0, view.1],
        top: TOOLBAR,
        pages_right: view.0,
    });
    let widest = lifted.iter().map(|(.., size)| size[0]).fold(0., f32::max);
    if desk.has_room(widest) {
        for (note, at, size) in &lifted {
            let at = desk.keep(*at, *size, below(note));
            layer = layer.children(on_desk(pdf, note, at, *size, scale, &desk, palette, cx));
        }
        return layer.into_any_element();
    }
    layer = layer.child(pile(pdf, &lifted, palette, cx));
    if pdf.notes.lift.pile_open {
        let sizes: Vec<[f32; 2]> = lifted
            .iter()
            .map(|(note, _, size)| [size[0], size[1] + below(note)])
            .collect();
        for ((note, _, size), at) in lifted.iter().zip(pile_column(&desk, &sizes)) {
            layer = layer.children(on_desk(pdf, note, at, *size, scale, &desk, palette, cx));
        }
    }
    layer.into_any_element()
}

/// What hangs under the note on the desk: a lifted one's Put back pill, nothing under a loose one.
pub(super) fn below(note: &Note) -> f32 {
    if note.lifted.is_some() { BELOW } else { 0. }
}

/// A note on the desk at `at`: a lifted one's card with Put back, a loose one's (`pdf_desk.rs`).
#[allow(clippy::too_many_arguments, reason = "a desk card carries its whole place")]
fn on_desk(
    pdf: &PdfPages,
    note: &Note,
    at: DeskSpot,
    size: [f32; 2],
    scale: f32,
    desk: &Desk,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    if note.lifted.is_some() {
        desk_card(pdf, note, at, size, scale, palette, cx)
    } else {
        super::pdf_desk::loose_card(pdf, note, at, scale, desk, cx)
    }
}

/// The "Desk · N" pile at the view's bottom right: a chip of each of its first notes' colours; a press opens it.
fn pile(
    pdf: &PdfPages,
    lifted: &[(&Note, DeskSpot, [f32; 2])],
    palette: Palette,
    cx: &mut Context<FileView>,
) -> Stateful<Div> {
    let count = lifted.len();
    let open = pdf.notes.lift.pile_open;
    h_flex()
        .id("pdf-desk-pile")
        .debug_selector(|| "pdf-desk-pile".into())
        .absolute()
        .right(px(PILE_INSET))
        .bottom(px(PILE_INSET))
        .h(px(PILE_HIGH))
        .px(px(12.))
        .gap(px(6.))
        .items_center()
        .rounded(px(PILE_HIGH / 2.))
        .floating_ground(PILE_HIGH / 2., palette.menu, true, &palette)
        .border_1()
        .border_color(palette.border)
        .occlude()
        .text_size(px(12.))
        .text_color(palette.foreground)
        .cursor_pointer()
        .when(open, |pile| pile.bg(palette.menu_hover))
        .children(lifted.iter().take(3).map(|(note, ..)| {
            div()
                .flex_none()
                .w(px(10.))
                .h(px(14.))
                .rounded(px(2.))
                .bg(rgb(note.hue.rgb()))
        }))
        .child(format!("Desk · {count}"))
        .role(accesskit::Role::Button)
        .aria_label(match (count, lifted.iter().all(|(note, ..)| note.lifted.is_some())) {
            (1, true) => "Desk, 1 lifted note".to_owned(),
            (count, true) => format!("Desk, {count} lifted notes"),
            (1, false) => "Desk, 1 note".to_owned(),
            (count, false) => format!("Desk, {count} notes"),
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(|this, _, _, cx| this.toggle_pile(cx)))
}

/// A lifted note on the desk at `at` (the view's pixels), `size` big at `scale`: its card, turned and in its hue as on
/// the page, its words and ink, the page it came from, and Put back under it.
#[allow(clippy::too_many_arguments, reason = "a desk card carries its whole place")]
fn desk_card(
    pdf: &PdfPages,
    note: &Note,
    at: DeskSpot,
    size: [f32; 2],
    scale: f32,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    let card = note.card.as_ref()?;
    let id = note.id.clone();
    let fill: Hsla = rgb(note.hue.rgb()).into();
    let ink: Hsla = rgb(super::super::pdf_notes::CARD_INK).into();
    let selected = pdf.notes.selected.as_ref() == Some(&id);
    // Dragged, it follows the pointer (`pdf_desk.rs` drops it).
    let dragged = pdf.notes.drag_of(&id);
    let at = dragged.map_or(at, |(at, _)| DeskSpot {
        x: at[0] * scale,
        y: at[1] * scale,
    });
    let points = card.size;
    let ring = selected.then(super::pdf_outline::ink);
    let page = note.page().map(|page| pdf.page_name(page)).unwrap_or_default();
    let name = format!("pdf-desk-note-{}", id.0);
    let words_px = (WORDS_SIZE * scale).max(WORDS_LEAST);
    let words = div()
        .absolute()
        .inset_0()
        .p(px(WORDS_PAD * scale))
        .overflow_hidden()
        .text_size(px(words_px))
        .line_height(px(words_px * WORDS_LINE / WORDS_SIZE));
    let foot_px = (FOOT_SIZE * scale).max(WORDS_LEAST);
    let body = div()
        .id(SharedString::from(name.clone()))
        .debug_selector(move || name.clone())
        .relative()
        .flex_none()
        .w(px(size[0]))
        .h(px(size[1]))
        .occlude()
        .role(accesskit::Role::Note)
        .aria_label(spoken(&page, &card.text))
        .cursor(CursorStyle::Arrow)
        .on_hover({
            let id = id.clone();
            cx.listener(move |this, over: &bool, _, _| this.hover_desk_note(&id, *over))
        })
        .on_mouse_down(MouseButton::Left, {
            let id = id.clone();
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                // Selected, and dragged on the desk or back onto a page (`pdf_desk.rs`).
                let pressed = ([at.x / scale, at.y / scale], points, None, scale);
                this.press_card(id.clone(), Grip::Move, event.position, pressed, window, cx);
            })
        })
        .on_mouse_down(MouseButton::Right, {
            let id = id.clone();
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_card_menu(id.clone(), event.position, window, cx);
            })
        })
        .child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| paint_turned(bounds, NOTE_TILT, fill, ring, window),
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(words.text_color(ink).child(card.text.clone()))
        .children(card_ink(card, scale, ink))
        .child(
            h_flex()
                .absolute()
                .left(px(10. * scale))
                .right(px(10. * scale))
                .bottom(px(8. * scale))
                .justify_between()
                .font_family(crate::tokens::CODE_FONT)
                .text_size(px(foot_px))
                .text_color(ink.opacity(0.7))
                .child(format!("p. {page}"))
                .child("lifted"),
        );
    let put_back = {
        let id = id.clone();
        h_flex()
            .id(SharedString::from(format!("pdf-put-back-{}", id.0)))
            .debug_selector(|| "pdf-put-back".into())
            .flex_none()
            .h(px(PILL_HIGH))
            .px(px(12.))
            .gap(px(6.))
            .items_center()
            .rounded(px(PILL_HIGH / 2.))
            .floating_ground(PILL_HIGH / 2., palette.menu, true, &palette)
            .border_1()
            .border_color(palette.border)
            .occlude()
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|pill| pill.bg(palette.menu_hover))
            .child(
                gpui_kit::component::Icon::new(Lucide::Undo2)
                    .size(px(14.))
                    .text_color(palette.icon),
            )
            .child("Put back")
            .role(accesskit::Role::Button)
            // A text control: its accessible name is its words.
            .aria_label("Put back")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.put_back_note(&id, cx);
            }))
    };
    let mut wrapper = v_flex()
        .absolute()
        .left(px(at.x))
        .top(px(at.y))
        .gap(px(PILL_GAP))
        .items_start()
        .child(body)
        .child(put_back);
    if selected {
        let id = id.clone();
        wrapper = wrapper.on_mouse_down_out(cx.listener(move |this, _, _, cx| this.leave_desk_note(&id, cx)));
    }
    if dragged.is_some() {
        wrapper = wrapper.child(super::pdf_cards::drag_listener(cx));
    }
    if let Some(position) = pdf.notes.menu_at(&id) {
        wrapper = wrapper.child(super::pdf_cards::card_menu(&id, Some(true), position, palette, cx));
    }
    Some(wrapper.into_any_element())
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_card_dragged_off_its_page_is_one_whose_middle_left_it() {
        let page = [612., 792.];
        assert!(!off_page([100., 100.], [150., 96.], page, [300., 0.]));
        assert!(
            off_page([100., 100.], [150., 96.], page, [450., 0.]),
            "past the right edge"
        );
        assert!(
            off_page([100., 100.], [150., 96.], page, [-200., 0.]),
            "past the left edge"
        );
        assert!(off_page([100., 700.], [150., 96.], page, [0., 60.]), "below the page");
        assert!(
            !off_page([500., 100.], [150., 96.], page, [0., 0.]),
            "hanging over the edge, its middle on"
        );
    }

    #[test]
    fn a_screen_reader_hears_a_lifted_note_as_lifted_and_from_which_page() {
        assert_eq!(
            spoken("62", " Gaussian, fixed σ"),
            "Lifted note from page 62: Gaussian, fixed σ"
        );
        assert_eq!(spoken("iv", ""), "Lifted note from page iv, empty");
    }

    #[test]
    fn only_a_card_on_a_page_lifts() {
        use crate::pdf_notes::{Card, DeskSpot, Hue, Ink, PagePoint};
        let spot = Note::new(
            Kind::Spot {
                at: PagePoint::new(1, 10., 10.),
            },
            Hue::Mint,
            None,
        );
        assert!(liftable(&spot));
        let desk = Note::new(
            Kind::Desk {
                at: DeskSpot { x: 1., y: 1. },
            },
            Hue::Mint,
            Some(Card::default()),
        );
        assert!(!liftable(&desk));
        let ink = Note::new(
            Kind::Ink {
                page: 1,
                ink: Ink::default(),
            },
            Hue::Mint,
            None,
        );
        assert!(!liftable(&ink));
    }
}
