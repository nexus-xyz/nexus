//! The PDF reader's note cards: sticky notes on a page, to type on, move, resize, recolour and delete. The Note tool
//! (the toolbar's markup slot, or N) places one where the page is next clicked, open to type in. A card rests solid in
//! its hue, turned a little, with a soft shadow; a click opens it to type (level, with a ring, and a strip above it with
//! the five hues and the pen and eraser); a drag moves it on its page and a drag from its bottom right corner resizes
//! it; ⌫ or its right-click menu deletes it. Every change saves through the notes (`FileView::notes_changed`).
//!
//! A card is drawn by the canvas, not kept as a bitmap: its fill is a path turned about its middle (GPUI turns no box,
//! only paths), its words stay level, and its shadow is a few faint layers (paths take no blur). It is sized in page
//! points, so it scales with the page as an annotation does. Note colours stay the same on every page theme: a card is
//! paper laid on the page. `card` draws any card, so a passage's card (`Kind::Passage`, at its offset) looks and
//! behaves the same; `spot_cards` draws the cards stuck on a page. Every card drawn here peeks when pointed at
//! (`pdf_peek.rs`), and lifts off its page to the desk (`pdf_lift.rs`).
//!
//! Esc, most local first (`FileView::escape_on_page` holds the whole order): a drag in progress is cancelled, then typing
//! ends (`escape_note_edit`); the card's menu closes with the page's other popovers (`close_note_popovers`); then the
//! markup tool in hand goes back to the pointer, then the note selected is let go (`escape_note_tools`). While any of
//! these holds the page keeps Esc from the window (`PdfNotes::takes_escape`).
//! The note keys (N, Enter, ⌫) work on the page only while no card is typed in (`NOTE_KEYS_CONTEXT`): the card being
//! typed in has its own key context (`NOTE_EDITOR_CONTEXT`), so its words take every key. Screen readers find each card as a note with its page and words.

use super::super::pdf_notes::{CARD_INK, CARD_SIZE, Card, Hue, Kind, Note, NoteId, Notes, PagePoint};
use super::pdf_marks::{MarkupTool, PagePlace, PdfNotes};
use super::*;
use gpui_kit::component::input::{Textarea, TextareaState};

// The note keys on a PDF page (`main.rs`): the Note tool, edit the note selected, delete it.
actions!(file_view, [PdfNoteTool, EditPdfNote, DeletePdfNote]);

/// The key context of a card being typed in, inside the page's.
pub const NOTE_EDITOR_CONTEXT: &str = "PdfNoteEditor";
/// Where a PDF page's plain keys work (the note keys, and any other plain letter or digit bound on the page): a page
/// with the keys, but not a card being typed in, so a card's words take every key.
pub const NOTE_KEYS_CONTEXT: &str = "PdfPage && !PdfNoteEditor";
/// The Note tool's key.
pub const NOTE_TOOL_KEYS: &str = "n";

/// A card at rest is turned this many degrees (its words stay level), and straightens while it is typed in.
/// PROVISIONAL: the mock's look.
pub(super) const NOTE_TILT: f32 = -2.;
/// The soft shadow under a card at rest: paths take no blur, so it is this many faint black layers, each a little wider
/// and lower than the last (logical pixels). PROVISIONAL, with the tilt.
const SHADOW_LAYERS: u8 = 6;
const SHADOW_ALPHA: f32 = 0.035;
const SHADOW_GROW: f32 = 1.2;
const SHADOW_DROP: f32 = 1.3;
/// The ring round a card selected or typed in, in logical pixels.
const RING: f32 = 1.5;
/// A card's words: their size, line height and padding, in points, so they scale with the card. PROVISIONAL.
pub(super) const WORDS_SIZE: f32 = 11.;
pub(super) const WORDS_LINE: f32 = 15.;
pub(super) const WORDS_PAD: f32 = 10.;
/// The smallest words drawn, in logical pixels, however far out the page is zoomed.
pub(super) const WORDS_LEAST: f32 = 6.;
/// The text field's own inset of its words at its extra-small size, either side, in logical pixels: the card's padding
/// gives that much less while the words are typed.
const TEXT_FIELD_INSET: f32 = 4.;
/// The smallest card a resize leaves, in points.
const LEAST_CARD: [f32; 2] = [48., 32.];
/// The strip over a card being typed in: its height and width, the gap under it, and the size of a colour's swatch.
pub(super) const STRIP_HIGH: f32 = 34.;
pub(super) const STRIP_WIDE: f32 = 184.;
pub(super) const STRIP_GAP: f32 = 8.;
const SWATCH: f32 = 14.;
/// The square at a card's bottom right that resizes it, in logical pixels.
const GRIP: f32 = 14.;
/// How far a press moves before it is a drag, in logical pixels.
const DRAG_SLOP: f32 = 3.;

/// How a card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardState {
    /// Solid, turned, with its shadow.
    Resting,
    /// As resting, with a ring: Enter types in it, ⌫ deletes it.
    Selected,
    /// Level, ringed, its words in a text field and the strip above it.
    Editing,
}

/// The cards' own state: the one being typed in, the one being dragged, and the one whose menu is open.
#[derive(Default)]
pub(super) struct Cards {
    editing: Option<Editing>,
    drag: Option<Drag>,
    menu: Option<(NoteId, Point<Pixels>)>,
}

struct Editing {
    id: NoteId,
    input: Entity<TextareaState>,
    _changes: Subscription,
}

/// What a press on a card drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grip {
    Move,
    Resize,
}

/// A press on a card, dragging it: from where, to where now (window pixels), at what scale, and the card's place and
/// size when pressed, and its page's size, in points.
struct Drag {
    id: NoteId,
    grip: Grip,
    from: Point<Pixels>,
    to: Point<Pixels>,
    scale: f32,
    moved: bool,
    at: [f32; 2],
    size: [f32; 2],
    page: Option<[f32; 2]>,
}

impl Drag {
    /// How far the drag has got, in points.
    fn by(&self) -> [f32; 2] {
        [
            f32::from(self.to.x - self.from.x) / self.scale,
            f32::from(self.to.y - self.from.y) / self.scale,
        ]
    }

    /// The card's place and size where the drag has got to.
    fn changed(&self) -> ([f32; 2], [f32; 2]) {
        dragged(self.grip, self.at, self.size, self.page, self.by())
    }
}

/// A card at `at`, `size` big (points), on a page `page` big, moved (or its corner moved, resizing) by `by` points: kept
/// whole on its page, and no smaller than `LEAST_CARD`.
fn dragged(grip: Grip, at: [f32; 2], size: [f32; 2], page: Option<[f32; 2]>, by: [f32; 2]) -> ([f32; 2], [f32; 2]) {
    match grip {
        Grip::Move => (on_page([at[0] + by[0], at[1] + by[1]], size, page), size),
        Grip::Resize => {
            let size = [0, 1].map(|n| {
                let room = page.map_or(f32::MAX, |page| page[n] - at[n]);
                (size[n] + by[n]).min(room).max(LEAST_CARD[n])
            });
            (at, size)
        }
    }
}

/// `at`, moved so a card `size` big lies whole on a page `page` big (at its top left when it is bigger than the page).
fn on_page(at: [f32; 2], size: [f32; 2], page: Option<[f32; 2]>) -> [f32; 2] {
    let Some(page) = page else {
        return at;
    };
    [0, 1].map(|n| at[n].min(page[n] - size[n]).max(0.))
}

/// The corners of a `size` box about `middle`, grown by `grow` each side, moved down by `down` and turned `tilt` degrees
/// about the middle: clockwise from the top left.
pub(super) fn turned_corners(middle: [f32; 2], size: [f32; 2], grow: f32, down: f32, tilt: f32) -> [[f32; 2]; 4] {
    let (sin, cos) = tilt.to_radians().sin_cos();
    let (half_w, half_h) = (size[0] / 2. + grow, size[1] / 2. + grow);
    [
        [-half_w, -half_h],
        [half_w, -half_h],
        [half_w, half_h],
        [-half_w, half_h],
    ]
    .map(|[x, y]| {
        let y = y + down;
        [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos]
    })
}

/// What a screen reader says of a card: its page (as printed) and its words.
fn spoken(page: &str, words: &str) -> String {
    const MOST: usize = 200;
    let words = words.trim();
    if words.is_empty() {
        return format!("Note on page {page}, empty");
    }
    let mut end = words.len().min(MOST);
    while !words.is_char_boundary(end) {
        end -= 1;
    }
    let more = if end < words.len() { "…" } else { "" };
    format!("Note on page {page}: {}{more}", &words[..end])
}

impl PdfNotes {
    /// Whether Esc is the notes' now: a drag, typing, a card's menu, a markup tool in hand or a note selected.
    pub(super) fn takes_escape(&self) -> bool {
        self.cards.drag.is_some()
            || self.cards.editing.is_some()
            || self.cards.menu.is_some()
            || self.lift.takes_escape()
            || self.tool != MarkupTool::None
            || self.selected.is_some()
    }

    /// The note `id` is gone without a delete (an import taken back): its typing, drag and menu go with it.
    pub(super) fn forget_card(&mut self, id: &NoteId) {
        if self.editing() == Some(id) {
            self.cards.editing = None;
        }
        if self.cards.drag.as_ref().is_some_and(|drag| &drag.id == id) {
            self.cards.drag = None;
        }
        self.cards.menu = None;
    }

    /// The note being typed in.
    pub(super) fn editing(&self) -> Option<&NoteId> {
        self.cards.editing.as_ref().map(|editing| &editing.id)
    }

    /// Whether the card being typed in holds the keyboard focus: a loose note's card is drawn outside the page's own
    /// element (`pdf_desk.rs`), so its typing is not the page's focus.
    pub(super) fn typing_focused(&self, window: &Window, cx: &App) -> bool {
        self.cards
            .editing
            .as_ref()
            .is_some_and(|editing| editing.input.read(cx).focus_handle(cx).contains_focused(window, cx))
    }

    /// The note being dragged.
    pub(super) fn dragging(&self) -> Option<&NoteId> {
        self.cards.drag.as_ref().map(|drag| &drag.id)
    }

    /// The place (points) and size of the card of `id` while it is dragged, where the drag has got to.
    pub(super) fn drag_of(&self, id: &NoteId) -> Option<([f32; 2], [f32; 2])> {
        self.cards
            .drag
            .as_ref()
            .filter(|drag| &drag.id == id)
            .map(Drag::changed)
    }

    /// Where the menu of the note `id` is open (window pixels).
    pub(super) fn menu_at(&self, id: &NoteId) -> Option<Point<Pixels>> {
        self.cards
            .menu
            .as_ref()
            .filter(|(menu, _)| menu == id)
            .map(|(_, at)| *at)
    }

    /// How the card of `id` shows.
    pub(super) fn card_state(&self, id: &NoteId) -> CardState {
        if self.editing() == Some(id) {
            CardState::Editing
        } else if self.selected.as_ref() == Some(id) {
            CardState::Selected
        } else {
            CardState::Resting
        }
    }
}

/// The note `id`'s card set at `at` with `size` (points): a card stuck on a page moves there; a passage's card moves
/// its offset from the passage by as much.
fn set_card_place(note: &mut Note, from: [f32; 2], at: [f32; 2], size: [f32; 2]) {
    match &mut note.kind {
        Kind::Spot { at: point } => *point = PagePoint::new(point.page, at[0], at[1]),
        Kind::Passage(_) => {
            if let Some(card) = &mut note.card {
                card.offset = [card.offset[0] + at[0] - from[0], card.offset[1] + at[1] - from[1]];
            }
        }
        Kind::Desk { .. } | Kind::Ink { .. } => {}
    }
    if let Some(card) = &mut note.card {
        card.size = size;
    }
}

impl FileView {
    fn notes_mut(&mut self) -> Option<&mut PdfNotes> {
        self.pdf_mut().map(|pdf| &mut pdf.notes)
    }

    /// Choose the markup tool `tool`, or put it down when it is in hand already; the page takes the keys, so Esc puts
    /// it down too.
    pub(super) fn toggle_markup_tool(&mut self, tool: MarkupTool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(notes) = self.notes_mut() else {
            return;
        };
        notes.tool = if notes.tool == tool { MarkupTool::None } else { tool };
        notes.cards.menu = None;
        if tool == MarkupTool::Note {
            self.stop_editing(false, window, cx);
        }
        self.focus_pdf(window, cx);
        cx.notify();
    }

    /// Stick a new card on page `page` (from 1) with its top left at `at` (points), kept on a page `size` big, and open it
    /// to type in. The Note tool goes back to the pointer: it places one note.
    pub(super) fn place_note(
        &mut self,
        page: usize,
        at: [f32; 2],
        size: Option<[f32; 2]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<NoteId> {
        let pdf_notes = self.notes_mut()?;
        pdf_notes.tool = MarkupTool::None;
        let notes = pdf_notes.notes.as_mut()?;
        let [x, y] = on_page(at, CARD_SIZE, size);
        let note = Note::new(
            Kind::Spot {
                at: PagePoint::new(page, x, y),
            },
            Hue::default(),
            Some(Card::default()),
        );
        let id = note.id.clone();
        if notes.add(note).is_err() {
            log::warn!("a PDF's notes are full; no note was added");
            cx.notify();
            return None;
        }
        pdf_notes.selected = Some(id.clone());
        self.notes_changed(cx);
        self.start_editing(&id, window, cx);
        Some(id)
    }

    /// Open the card of `id` to type in, its words in a text field with the keys.
    pub(super) fn start_editing(&mut self, id: &NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        if let Some(editing) = pdf_notes.cards.editing.as_ref().filter(|editing| &editing.id == id) {
            let input = editing.input.clone();
            input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let Some(text) = pdf_notes
            .notes
            .as_ref()
            .and_then(|notes| notes.get(id))
            .and_then(|note| note.card.as_ref())
            .map(|card| card.text.clone())
        else {
            return;
        };
        let input = cx.new(|cx| {
            let mut input = TextareaState::new(window, cx);
            input.set_value(text, window, cx);
            input
        });
        let typed = id.clone();
        let changes = cx.subscribe_in(
            &input,
            window,
            move |this: &mut FileView, input, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        this.type_note(&typed, text, cx);
                    }
                    // ⌘↩ ends typing, as a click outside does.
                    InputEvent::PressEnter { secondary: true, .. } => {
                        this.stop_editing(true, window, cx);
                    }
                    _ => {}
                }
            },
        );
        // The keys in it, the caret after the words to go on writing.
        input.update(cx, |input, cx| {
            let end = input.text().offset_to_position(input.text().len());
            input.set_cursor_position(end, window, cx);
        });
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        pdf_notes.selected = Some(id.clone());
        pdf_notes.cards.menu = None;
        pdf_notes.cards.editing = Some(Editing {
            id: id.clone(),
            input,
            _changes: changes,
        });
        cx.notify();
    }

    /// End typing on a card, keeping its words; with `refocus`, the page takes the keys back. Answers whether a card was
    /// being typed in.
    pub(super) fn stop_editing(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf_notes) = self.notes_mut() else {
            return false;
        };
        let Some(editing) = pdf_notes.cards.editing.take() else {
            return false;
        };
        // A passage's card left empty is a highlight again (`pdf_passages.rs`).
        self.passage_card_left(&editing.id, cx);
        if refocus {
            self.focus_pdf(window, cx);
        }
        cx.notify();
        true
    }

    fn type_note(&mut self, id: &NoteId, text: String, cx: &mut Context<Self>) {
        let Some(notes) = self.notes_mut().and_then(|notes| notes.notes.as_mut()) else {
            return;
        };
        let changed = notes.update(id, |note| {
            if let Some(card) = &mut note.card {
                card.text = text;
            }
        });
        if matches!(changed, Ok(true)) {
            self.notes_changed(cx);
        }
    }

    /// Give the note `id` the colour `hue`.
    pub(super) fn recolour_note(&mut self, id: &NoteId, hue: Hue, cx: &mut Context<Self>) {
        let Some(notes) = self.notes_mut().and_then(|notes| notes.notes.as_mut()) else {
            return;
        };
        if notes.recolour(id, hue) {
            self.notes_changed(cx);
        }
    }

    /// Delete the note `id`: its typing, selection and menu go with it, a passage's popover too, and the page takes the
    /// keys.
    pub(super) fn delete_note(&mut self, id: &NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        let Some(notes) = pdf_notes.notes.as_mut() else {
            return;
        };
        let Some(gone) = notes.delete(id) else {
            return;
        };
        // ⌘Z brings it back as it was.
        pdf_notes.undo.push(super::pdf_undo::Change::Deleted(Box::new(gone)));
        if pdf_notes.editing() == Some(id) {
            pdf_notes.cards.editing = None;
        }
        if pdf_notes.selected.as_ref() == Some(id) {
            pdf_notes.selected = None;
        }
        if pdf_notes.cards.drag.as_ref().is_some_and(|drag| &drag.id == id) {
            pdf_notes.cards.drag = None;
        }
        pdf_notes.cards.menu = None;
        // A passage deleted with its popover open (⌫ while it shows) takes the popover with it (`pdf_passages.rs`).
        pdf_notes.passages.forget(id);
        pdf_notes.peek.forget(id);
        self.focus_pdf(window, cx);
        self.notes_changed(cx);
    }

    /// Enter: type in the note selected, when it has a card. Answers whether it did.
    fn edit_selected_note(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf_notes) = self.notes_mut() else {
            return false;
        };
        let Some(id) = pdf_notes.selected.clone() else {
            return false;
        };
        let carded = pdf_notes
            .notes
            .as_ref()
            .and_then(|notes| notes.get(&id))
            .is_some_and(|note| note.card.is_some());
        if carded {
            self.start_editing(&id, window, cx);
        }
        carded
    }

    /// ⌫ or Delete: delete the note selected. Answers whether there was one.
    fn delete_selected_note(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.notes_mut().and_then(|notes| notes.selected.clone()) else {
            return false;
        };
        self.delete_note(&id, window, cx);
        true
    }

    /// A press on the card `id` (or its corner, `grip`), at `at` and `size` (points) on a page `page` big: it is
    /// selected, the page takes the keys, and the press may drag it. A release without a drag opens it to type in.
    #[allow(clippy::too_many_arguments, reason = "a press carries the card's whole place")]
    pub(super) fn press_card(
        &mut self,
        id: NoteId,
        grip: Grip,
        position: Point<Pixels>,
        (at, size, page, scale): ([f32; 2], [f32; 2], Option<[f32; 2]>, f32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editing = self.notes_mut().is_some_and(|notes| notes.editing() == Some(&id));
        if !editing {
            self.stop_editing(false, window, cx);
            self.focus_pdf(window, cx);
        }
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        pdf_notes.selected = Some(id.clone());
        pdf_notes.cards.menu = None;
        pdf_notes.cards.drag = Some(Drag {
            id,
            grip,
            from: position,
            to: position,
            scale: scale.max(f32::EPSILON),
            moved: false,
            at,
            size,
            page,
        });
        cx.notify();
    }

    /// The pointer moved while a card is pressed. With the button up the release went elsewhere: the drag ends where it
    /// got to.
    fn drag_card(&mut self, position: Point<Pixels>, held: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.notes_mut().and_then(|notes| notes.cards.drag.as_mut()) else {
            return;
        };
        drag.to = position;
        let far = (f32::from(position.x - drag.from.x)).hypot(f32::from(position.y - drag.from.y));
        drag.moved |= far >= DRAG_SLOP;
        if !held {
            self.drop_card(window, cx);
            return;
        }
        cx.notify();
    }

    /// The press on a card is let go: a drag leaves it where it got to (saved), a click opens it to type in.
    fn drop_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        let Some(drag) = pdf_notes.cards.drag.take() else {
            return;
        };
        // A lifted note on the desk takes no typing: its click only selects it.
        let lifted = super::pdf_desk::is_lifted(pdf_notes, &drag.id);
        if !drag.moved {
            if drag.grip == Grip::Move && !lifted {
                self.start_editing(&drag.id, window, cx);
            }
            cx.notify();
            return;
        }
        // Dropped beside the pages, off its own: it lifts to the desk there (`pdf_lift.rs`).
        if drag.grip == Grip::Move
            && let Some(page) = drag.page
            && super::pdf_lift::off_page(drag.at, drag.size, page, drag.by())
            && self.lift_dropped(&drag.id, drag.to, window, cx)
        {
            return;
        }
        // A note on the desk (loose or lifted) moves on the desk, or lands on a page (`pdf_desk.rs`).
        let (at, size) = drag.changed();
        let on_desk = drag.grip == Grip::Move && self.drop_on_desk(&drag.id, at, size, drag.scale, cx);
        if !on_desk {
            let Some(pdf_notes) = self.notes_mut() else {
                return;
            };
            let Some(notes) = pdf_notes.notes.as_mut() else {
                return;
            };
            let changed = notes.update(&drag.id, |note| set_card_place(note, drag.at, at, size));
            if matches!(changed, Ok(true)) {
                self.notes_changed(cx);
            }
        }
        // Typing goes on in a card moved while typed in.
        if let Some(editing) = self.notes_mut().and_then(|notes| notes.cards.editing.as_ref()) {
            let input = editing.input.clone();
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    /// A press outside the card `id`, selected or typed in: typing ends and it is let go.
    fn leave_card(&mut self, id: &NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        let typing = pdf_notes.editing() == Some(id);
        if pdf_notes.selected.as_ref() == Some(id) {
            pdf_notes.selected = None;
        }
        if typing {
            self.stop_editing(false, window, cx);
        }
        cx.notify();
    }

    pub(super) fn open_card_menu(
        &mut self,
        id: NoteId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.notes_mut().is_some_and(|notes| notes.editing() != Some(&id)) {
            self.stop_editing(false, window, cx);
            self.focus_pdf(window, cx);
        }
        let Some(pdf_notes) = self.notes_mut() else {
            return;
        };
        pdf_notes.selected = Some(id.clone());
        pdf_notes.cards.menu = Some((id, position));
        cx.notify();
    }

    pub(super) fn close_card_menu(&mut self, cx: &mut Context<Self>) {
        if self.notes_mut().is_some_and(|notes| notes.cards.menu.take().is_some()) {
            cx.notify();
        }
    }

    /// Esc, first: cancel a drag on a card (it stays where it was), else end typing on one. Answers whether either was
    /// going on.
    pub(super) fn escape_note_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.notes_mut().is_some_and(|notes| notes.cards.drag.take().is_some()) {
            cx.notify();
            return true;
        }
        self.stop_editing(true, window, cx)
    }

    /// Esc, with the page's other popovers (`FileView::escape_on_page`): close a card's menu and the desk's pile. Answers
    /// whether either was open.
    pub(super) fn close_note_popovers(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf_notes) = self.notes_mut() else {
            return false;
        };
        let closed = pdf_notes.cards.menu.take().is_some() | std::mem::take(&mut pdf_notes.lift.pile_open);
        if closed {
            self.focus_pdf(window, cx);
            cx.notify();
        }
        closed
    }

    /// Esc, after the popovers: put down the markup tool in hand, else let go of the note selected. Answers whether there
    /// was one.
    pub(super) fn escape_note_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf_notes) = self.notes_mut() else {
            return false;
        };
        let done = if pdf_notes.tool != MarkupTool::None {
            pdf_notes.tool = MarkupTool::None;
            true
        } else {
            pdf_notes.selected.take().is_some()
        };
        if done {
            self.focus_pdf(window, cx);
            cx.notify();
        }
        done
    }
}

/// The note keys on a PDF page: N takes the Note tool, Enter types in the note selected, ⌫ deletes it. Enter and ⌫ go on
/// when no note is selected.
pub(super) fn with_note_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    // L lifts and puts back (`pdf_lift.rs`); ⌥ held peeks (`pdf_peek.rs`).
    let element = super::pdf_peek::with_peek(super::pdf_lift::with_lift_keys(element, cx), cx);
    element
        .on_action(
            cx.listener(|this, _: &PdfNoteTool, window, cx| this.toggle_markup_tool(MarkupTool::Note, window, cx)),
        )
        .on_action(cx.listener(|this, _: &EditPdfNote, window, cx| {
            if !this.edit_selected_note(window, cx) {
                cx.propagate();
            }
        }))
        .on_action(cx.listener(|this, _: &DeletePdfNote, window, cx| {
            if !this.delete_selected_note(window, cx) {
                cx.propagate();
            }
        }))
}

/// The toolbar's Note tool: the next click on a page sticks a note there.
pub(super) fn note_button(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Stateful<Div> {
    icon_button("pdf-note-tool", Lucide::StickyNote, palette)
        .debug_selector(|| "pdf-note-tool".into())
        .when(pdf.notes.tool == MarkupTool::Note, |button| {
            button.bg(palette.menu_hover)
        })
        .tip_icon_keys("Note", NOTE_TOOL_KEYS)
        .on_click(cx.listener(|this, _, window, cx| this.toggle_markup_tool(MarkupTool::Note, window, cx)))
}

/// The size in points of the page `place` paints, as it is drawn now.
fn page_points(pdf: &PdfPages, place: PagePlace) -> Option<[f32; 2]> {
    let shown = if pdf.mode == ReadMode::OnePage {
        let (sheets, _) = pdf.drawn.as_ref()?;
        sheets
            .iter()
            .find(|sheet| sheet.page == place.file_page())
            .map(|sheet| [sheet.size.0, sheet.size.1])
    } else {
        pdf.canvas
            .as_ref()?
            .shown
            .iter()
            .find(|(page, ..)| *page == place.page)
            .map(|(_, [left, top, right, bottom], _)| [right - left, bottom - top])
    }?;
    (place.scale > 0.).then(|| shown.map(|side| side / place.scale))
}

/// The cards stuck on the page `place` paints, in page order; with the Note tool in hand, under them the page takes the
/// click that places a new one. A lifted card leaves only its outline on its page (`card`).
pub(super) fn spot_cards(
    pdf: &PdfPages,
    notes: &Notes,
    place: PagePlace,
    cx: &mut Context<FileView>,
) -> Vec<AnyElement> {
    let page = page_points(pdf, place);
    let mut cards = Vec::new();
    if pdf.notes.tool == MarkupTool::Note
        && let Some(page) = page
    {
        cards.push(catcher(place, page, cx));
    }
    for note in notes.on_page(place.file_page()) {
        if let Kind::Spot { at } = note.kind {
            cards.extend(card(pdf, note, place, [at.x, at.y], cx));
        }
    }
    cards
}

/// The page `place` paints, `page` points big, taking the Note tool's click: a new card's top left goes where it lands.
fn catcher(place: PagePlace, page: [f32; 2], cx: &mut Context<FileView>) -> AnyElement {
    let bounds: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
    let painted = bounds.clone();
    let [left, top] = place.at([0., 0.]);
    let [right, bottom] = place.at(page);
    let file_page = place.file_page();
    let scale = place.scale;
    div()
        .id(("pdf-note-catcher", place.page))
        .debug_selector(move || format!("pdf-note-catcher-{file_page}"))
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(right - left))
        .h(px(bottom - top))
        .cursor(CursorStyle::Crosshair)
        .child(
            gpui_kit::canvas(move |seen, _, _| painted.set(Some(seen)), |_, _, _, _| {})
                .absolute()
                .inset_0()
                .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let Some(seen) = bounds.get() else {
                    return;
                };
                let at = [
                    f32::from(event.position.x - seen.origin.x) / scale,
                    f32::from(event.position.y - seen.origin.y) / scale,
                ];
                this.place_note(file_page, at, Some(page), window, cx);
            }),
        )
        .into_any_element()
}

/// The card of `note` with its top left at `at` (points on the page `place` paints): resting, selected or typed in, as
/// the notes say, and pressed, dragged, resized, recoloured and deleted from here; it peeks (`pdf_peek.rs`), and while it
/// is lifted only its home's outline shows (`pdf_lift.rs`). Any card on a page draws through this, a passage's too. None
/// for a note without a card.
pub(super) fn card(
    pdf: &PdfPages,
    note: &Note,
    place: PagePlace,
    at: [f32; 2],
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    let card = note.card.as_ref()?;
    if note.lifted.is_some() {
        return Some(super::pdf_lift::home(note, place, at, card.size));
    }
    let palette = cx.global::<crate::pages::Theme>().0;
    let id = note.id.clone();
    let state = pdf.notes.card_state(&id);
    // A note on the desk lies over no text: it does not peek (`pdf_desk.rs`).
    let loose = matches!(note.kind, Kind::Desk { .. });
    let peeked = !loose && pdf.notes.peeks(&id);
    let page = page_points(pdf, place);
    let scale = place.scale;
    let drag = pdf.notes.cards.drag.as_ref().filter(|drag| drag.id == id);
    let (at, size) = drag.map_or((at, card.size), Drag::changed);
    let [left, top] = place.at(at);
    let (wide, high) = (size[0] * scale, size[1] * scale);
    let fill: Hsla = rgb(note.hue.rgb()).into();
    let ink: Hsla = rgb(CARD_INK).into();
    let words_px = (WORDS_SIZE * scale).max(WORDS_LEAST);
    let line_px = words_px * WORDS_LINE / WORDS_SIZE;
    let pad = WORDS_PAD * scale;
    let name = format!("pdf-note-{}", id.0);
    let pressed = (at, size, page, scale);
    let mut body = div()
        .id(SharedString::from(name.clone()))
        .debug_selector(move || name.clone())
        .absolute()
        .left_0()
        .top(px(if state == CardState::Editing {
            STRIP_HIGH + STRIP_GAP
        } else {
            0.
        }))
        .w(px(wide))
        .h(px(high))
        .role(accesskit::Role::Note)
        .aria_label(if loose {
            super::pdf_desk::spoken(&card.text)
        } else {
            spoken(&pdf.page_name(place.file_page()), &card.text)
        })
        .cursor(CursorStyle::Arrow)
        .on_hover(super::pdf_peek::hover(&id, cx))
        .on_mouse_down(MouseButton::Left, press(&id, Grip::Move, pressed, cx))
        .on_mouse_down(MouseButton::Right, {
            let id = id.clone();
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.open_card_menu(id.clone(), event.position, window, cx);
            })
        });
    // The fill: level while typed in, else turned as a path behind level words.
    if state == CardState::Editing {
        // Its own key context: the page's plain keys stay out of the words typed (`NOTE_KEYS_CONTEXT`).
        body = body.key_context(NOTE_EDITOR_CONTEXT);
        // The ring in two tones, so it shows on any page theme (`pdf_outline.rs`).
        let mut shadows = super::pdf_outline::ring_shadows(RING);
        shadows.push(BoxShadow {
            color: hsla(0., 0., 0., 0.35),
            offset: point(px(0.), px(8.)),
            blur_radius: px(14.),
            spread_radius: px(-8.),
            inset: false,
        });
        body = body.bg(fill).rounded(px(3.)).shadow(shadows);
    } else {
        let ring = (state == CardState::Selected).then(super::pdf_outline::ink);
        body = body.child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| paint_turned(bounds, NOTE_TILT, fill, ring, window),
            )
            .absolute()
            .inset_0()
            .size_full(),
        );
    }
    let words = div()
        .absolute()
        .inset_0()
        .p(px(pad))
        .overflow_hidden()
        .text_color(ink)
        .text_size(px(words_px))
        .line_height(px(line_px));
    let words = match pdf.notes.cards.editing.as_ref().filter(|editing| editing.id == id) {
        // A press on the words places the caret; around them it drags the card. The text field insets its words by
        // its own padding (`TEXT_FIELD_INSET` at its smallest size): the card's padding gives that much less, so the
        // words wrap where they did at rest and do not jump when typing starts.
        Some(editing) => words
            .px(px((pad - TEXT_FIELD_INSET).max(0.)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Textarea::new(&editing.input)
                    .appearance(false)
                    .xsmall()
                    .aria_label("Note words")
                    .text_color(ink)
                    .text_size(px(words_px))
                    .line_height(px(line_px))
                    .size_full(),
            ),
        None => words.child(card.text.clone()),
    };
    body = body
        .child(words)
        .children(card_ink(card, scale, ink))
        // The Pen or the Eraser in hand over a card typed in draws on it, or rubs its ink out (`pdf_ink.rs`).
        .children(super::pdf_ink::card_surface(pdf, note, scale, cx));
    if state != CardState::Resting {
        body = body.child(
            div()
                .id(SharedString::from(format!("pdf-note-resize-{}", id.0)))
                .debug_selector(|| "pdf-note-resize".into())
                .absolute()
                .right_0()
                .bottom_0()
                .size(px(GRIP))
                .cursor(CursorStyle::ResizeUpLeftDownRight)
                .on_mouse_down(MouseButton::Left, press(&id, Grip::Resize, pressed, cx))
                .child(
                    gpui_kit::canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| paint_grip(bounds, ink, window),
                    )
                    .absolute()
                    .inset_0()
                    .size_full(),
                ),
        );
    }
    let strip_room = if state == CardState::Editing {
        STRIP_HIGH + STRIP_GAP
    } else {
        0.
    };
    let mut wrapper = div()
        .absolute()
        .left(px(left))
        .top(px(top - strip_room))
        .w(px(if state == CardState::Editing {
            wide.max(STRIP_WIDE)
        } else {
            wide
        }))
        .h(px(high + strip_room));
    if state != CardState::Resting {
        // A press anywhere else lets go of a card selected or typed in.
        let id = id.clone();
        wrapper = wrapper.on_mouse_down_out(cx.listener(move |this, _, window, cx| this.leave_card(&id, window, cx)));
    }
    if state == CardState::Editing {
        wrapper = wrapper.child(strip(note, pdf.notes.tool, palette, cx));
    }
    // Faded while it peeks, with its edge kept (`pdf_peek.rs`).
    wrapper = wrapper
        .child(super::pdf_peek::faded(body, &id, peeked))
        .child(super::pdf_peek::edge(&id, peeked, strip_room, [wide, high], state));
    if drag.is_some() {
        wrapper = wrapper.child(drag_listener(cx));
    }
    if let Some(position) = pdf.notes.menu_at(&id) {
        let lift = super::pdf_lift::liftable(note).then_some(false);
        wrapper = wrapper.child(card_menu(&id, lift, position, palette, cx));
    }
    Some(wrapper.into_any_element())
}

/// A press on the card `id`, by `grip`, at its place `pressed` (`FileView::press_card`).
fn press(
    id: &NoteId,
    grip: Grip,
    pressed: ([f32; 2], [f32; 2], Option<[f32; 2]>, f32),
    cx: &mut Context<FileView>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    let id = id.clone();
    cx.listener(move |this: &mut FileView, event: &MouseDownEvent, window, cx| {
        // With ⌥ held the cards peek, and a press goes through to the page under them (`pdf_peek.rs`).
        if event.modifiers.alt && this.notes_mut().is_some_and(|notes| notes.editing() != Some(&id)) {
            return;
        }
        cx.stop_propagation();
        this.press_card(id.clone(), grip, event.position, pressed, window, cx);
    })
}

/// While a card is pressed, the window's moves and its release are the drag's wherever the pointer goes; capture runs
/// them before any element's own listener.
pub(super) fn drag_listener(cx: &mut Context<FileView>) -> impl IntoElement {
    let this = cx.entity().downgrade();
    gpui_kit::canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let moving = this.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let held = event.pressed_button == Some(MouseButton::Left);
                let _ = moving.update(cx, |this, cx| this.drag_card(event.position, held, window, cx));
            });
            let dropping = this.clone();
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                    return;
                }
                let _ = dropping.update(cx, |this, cx| {
                    if let Some(drag) = this.notes_mut().and_then(|notes| notes.cards.drag.as_mut()) {
                        drag.to = event.position;
                    }
                    this.drop_card(window, cx)
                });
            });
        },
    )
    .absolute()
    .size_0()
}

/// A card's fill in `bounds`, turned `tilt` degrees about its middle, over its soft shadow, and with `ring` round it.
pub(super) fn paint_turned(bounds: Bounds<Pixels>, tilt: f32, fill: Hsla, ring: Option<Hsla>, window: &mut Window) {
    let size = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
    let middle = [
        f32::from(bounds.origin.x) + size[0] / 2.,
        f32::from(bounds.origin.y) + size[1] / 2.,
    ];
    let quad = |grow: f32, down: f32| turned_corners(middle, size, grow, down, tilt).map(|[x, y]| point(px(x), px(y)));
    for layer in (1..=SHADOW_LAYERS).rev() {
        let layer = f32::from(layer);
        let mut shadow = PathBuilder::fill();
        shadow.add_polygon(&quad(layer * SHADOW_GROW - 3., 2. + layer * SHADOW_DROP), true);
        if let Ok(path) = shadow.build() {
            window.paint_path(path, hsla(0., 0., 0., SHADOW_ALPHA));
        }
    }
    let mut paper = PathBuilder::fill();
    paper.add_polygon(&quad(0., 0.), true);
    if let Ok(path) = paper.build() {
        window.paint_path(path, fill);
    }
    if let Some(ring) = ring {
        // The halo, 1 px outside the ring (`pdf_outline.rs`).
        let mut halo = PathBuilder::stroke(px(1.));
        halo.add_polygon(&quad(RING + 0.5, 0.), true);
        if let Ok(path) = halo.build() {
            window.paint_path(path, super::pdf_outline::halo());
        }
        let mut edge = PathBuilder::stroke(px(RING));
        edge.add_polygon(&quad(RING / 2., 0.), true);
        if let Ok(path) = edge.build() {
            window.paint_path(path, ring);
        }
    }
}

/// The resize corner's two short diagonal strokes, faint in the card's ink.
fn paint_grip(bounds: Bounds<Pixels>, ink: Hsla, window: &mut Window) {
    let (right, bottom) = (bounds.right() - px(3.), bounds.bottom() - px(3.));
    for reach in [8., 4.] {
        let mut line = PathBuilder::stroke(px(1.));
        line.move_to(point(right - px(reach), bottom));
        line.line_to(point(right, bottom - px(reach)));
        if let Ok(path) = line.build() {
            window.paint_path(path, ink.opacity(0.45));
        }
    }
}

/// A card's ink, each stroke a curve through its points (card points, at `scale`), as the pen draws it on a page. A card
/// holds a few strokes: paths, no bitmap.
pub(super) fn card_ink(card: &Card, scale: f32, ink: Hsla) -> Option<AnyElement> {
    if card.ink.strokes.is_empty() {
        return None;
    }
    let strokes = card.ink.strokes.clone();
    let width = (card.ink.width * scale).max(0.75);
    Some(
        gpui_kit::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let at = |[x, y]: [f32; 2]| point(bounds.origin.x + px(x * scale), bounds.origin.y + px(y * scale));
                for stroke in &strokes {
                    if let Some(path) = super::pdf_ink::stroke_path(stroke, at, width) {
                        window.paint_path(path, ink);
                    }
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
        .into_any_element(),
    )
}

/// The strip over a card typed in: its five colours (its own ringed), then the pen and the eraser, which choose the
/// markup tool.
fn strip(note: &Note, tool: MarkupTool, palette: Palette, cx: &mut Context<FileView>) -> Stateful<Div> {
    let swatches: Vec<_> = Hue::ALL
        .into_iter()
        .map(|hue| {
            let id = note.id.clone();
            let name = hue.name();
            let chosen = hue == note.hue;
            div()
                .id(SharedString::from(format!("pdf-note-hue-{}", name.to_lowercase())))
                .debug_selector(move || format!("pdf-note-hue-{}", name.to_lowercase()))
                .flex_none()
                .size(px(SWATCH))
                .rounded(px(SWATCH / 2.))
                .bg(rgb(hue.rgb()))
                .cursor_pointer()
                .when(chosen, |swatch| {
                    swatch.shadow(vec![
                        BoxShadow {
                            color: palette.foreground,
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(0.),
                            spread_radius: px(3.),
                            inset: false,
                        },
                        BoxShadow {
                            color: palette.menu,
                            offset: point(px(0.), px(0.)),
                            blur_radius: px(0.),
                            spread_radius: px(2.),
                            inset: false,
                        },
                    ])
                })
                .role(accesskit::Role::Button)
                .tip_icon(name)
                .on_click(cx.listener(move |this, _, _, cx| this.recolour_note(&id, hue, cx)))
        })
        .collect();
    let tool_button = |id: &'static str, icon: Lucide, label: &'static str, keys: &'static str, chosen: MarkupTool| {
        icon_button(id, icon, palette)
            .debug_selector(move || id.into())
            .when(tool == chosen, |button| button.bg(palette.menu_hover))
            .tip_icon_keys(label, keys)
            .on_click(cx.listener(move |this, _, window, cx| this.toggle_markup_tool(chosen, window, cx)))
    };
    h_flex()
        .id("pdf-note-strip")
        .debug_selector(|| "pdf-note-strip".into())
        .absolute()
        .left_0()
        .top_0()
        .w(px(STRIP_WIDE))
        .h(px(STRIP_HIGH))
        .px(px(8.))
        .gap(px(6.))
        .items_center()
        .rounded(px(8.))
        .floating_ground(8., palette.menu, false, &palette)
        .shadow(palette.pop_shadow(palette.pop_ring()))
        .occlude()
        .cursor(CursorStyle::Arrow)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(swatches)
        .child(div().flex_none().w(px(1.)).h(px(16.)).bg(palette.border))
        .child(tool_button(
            "pdf-note-pen",
            Lucide::PenLine,
            "Pen",
            "p",
            MarkupTool::Pen,
        ))
        .child(tool_button(
            "pdf-note-eraser",
            Lucide::Eraser,
            "Eraser",
            "e",
            MarkupTool::Eraser,
        ))
}

/// The right-click menu of the card `id`, at `at` (window pixels); with `lift`, Lift off (or Put back when it is lifted,
/// `pdf_lift.rs`) before Delete.
pub(super) fn card_menu(
    id: &NoteId,
    lift: Option<bool>,
    at: Point<Pixels>,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    use crate::shortcut_label::label;
    use crate::ui::menu::menu_item_hover;
    let lift = lift.map(|lifted| super::pdf_lift::menu_item(id, lifted, palette, cx));
    let id = id.clone();
    deferred(
        anchored().position(at).snap_to_window_with_margin(px(8.)).child(
            v_flex()
                .id("pdf-note-menu")
                .debug_selector(|| "pdf-note-menu".into())
                .w(px(180.))
                .p(px(4.))
                .rounded(px(10.))
                .floating_ground(10.0, palette.menu, false, &palette)
                .shadow(palette.pop_shadow(palette.pop_ring()))
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_card_menu(cx)))
                .children(lift)
                .child(super::pdf_desk::menu_item(palette, cx))
                .child(
                    h_flex()
                        .id("pdf-note-delete")
                        .debug_selector(|| "pdf-note-delete".into())
                        .h(px(28.))
                        .px(px(8.))
                        .gap(px(12.))
                        .rounded(px(6.))
                        .text_size(px(13.))
                        .text_color(palette.foreground)
                        .cursor_pointer()
                        .hover(|style| menu_item_hover(style, palette))
                        .child(div().flex_1().child("Delete note"))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(palette.faint)
                                .child(label("backspace")),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| this.delete_note(&id, window, cx))),
                ),
        ),
    )
    .with_priority(2)
    .into_any_element()
}

#[cfg(test)]
#[path = "pdf_cards_tests.rs"]
mod ui_tests;

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_card_at_rest_turns_its_fill_about_its_middle_and_level_it_is_its_box() {
        let level = turned_corners([100., 50.], [150., 96.], 0., 0., 0.);
        assert_eq!(level, [[25., 2.], [175., 2.], [175., 98.], [25., 98.]]);
        let turned = turned_corners([100., 50.], [150., 96.], 0., 0., NOTE_TILT);
        // Turned the other way to the clock: the top left drops, the top right rises, the middle stays.
        assert!(turned[0][1] > level[0][1] && turned[1][1] < level[1][1]);
        let middle = turned
            .iter()
            .fold([0., 0.], |sum, [x, y]| [sum[0] + x / 4., sum[1] + y / 4.]);
        assert!((middle[0] - 100.).abs() < 1e-3 && (middle[1] - 50.).abs() < 1e-3);
        // A 150 pt card's corner moves a few points at -2°.
        let shift = (turned[0][0] - level[0][0]).hypot(turned[0][1] - level[0][1]);
        assert!((2.0..4.0).contains(&shift), "{shift}");
        // The shadow's layers grow and drop.
        let layer = turned_corners([100., 50.], [150., 96.], 2., 3., 0.);
        assert_eq!(layer[0], [23., 3.]);
    }

    #[test]
    fn a_card_dragged_stays_whole_on_its_page_and_resizes_no_smaller_than_the_least() {
        let page = Some([612., 792.]);
        let (at, size) = dragged(Grip::Move, [100., 100.], [150., 96.], page, [40., -20.]);
        assert_eq!((at, size), ([140., 80.], [150., 96.]));
        let (at, _) = dragged(Grip::Move, [100., 100.], [150., 96.], page, [1000., -1000.]);
        assert_eq!(at, [612. - 150., 0.], "kept on the page");
        let (at, size) = dragged(Grip::Resize, [100., 100.], [150., 96.], page, [50., 24.]);
        assert_eq!((at, size), ([100., 100.], [200., 120.]));
        let (_, size) = dragged(Grip::Resize, [100., 100.], [150., 96.], page, [-500., -500.]);
        assert_eq!(size, LEAST_CARD);
        let (_, size) = dragged(Grip::Resize, [500., 700.], [100., 80.], page, [500., 500.]);
        assert_eq!(size, [112., 92.], "no further than the page's edge");
        // A card on a page not drawn yet moves freely.
        assert_eq!(dragged(Grip::Move, [0., 0.], [10., 10.], None, [-5., 5.]).0, [-5., 5.]);
    }

    #[test]
    fn a_screen_reader_hears_a_cards_page_and_words_cut_short() {
        assert_eq!(
            spoken("62", "  Gaussian, fixed σ "),
            "Note on page 62: Gaussian, fixed σ"
        );
        assert_eq!(spoken("iv", ""), "Note on page iv, empty");
        let long = "σ".repeat(150);
        let said = spoken("1", &long);
        assert!(said.ends_with('…') && said.len() < 230, "{said}");
    }

    #[test]
    fn moving_a_passages_card_moves_its_offset_and_a_stuck_card_its_spot() {
        let mut stuck = Note::new(
            Kind::Spot {
                at: PagePoint::new(3, 10., 20.),
            },
            Hue::Mint,
            None,
        );
        set_card_place(&mut stuck, [10., 20.], [30., 25.], [160., 100.]);
        assert_eq!(
            stuck.kind,
            Kind::Spot {
                at: PagePoint::new(3, 30., 25.)
            }
        );
        assert_eq!(stuck.card.as_ref().map(|card| card.size), Some([160., 100.]));
        let anchor = crate::pdf_anchor::TextAnchor {
            quote: crate::pdf_anchor::TextQuote {
                exact: "the words".into(),
                prefix: String::new(),
                suffix: String::new(),
            },
            position: crate::pdf_anchor::TextPosition { page: 3, start: 0 },
        };
        let passage = crate::pdf_notes::Passage {
            anchor,
            at: PagePoint::new(3, 50., 60.),
            text: "the words".into(),
        };
        let mut noted = Note::new(
            Kind::Passage(passage.clone()),
            Hue::Ice,
            Some(Card {
                offset: [0., -100.],
                ..Card::default()
            }),
        );
        set_card_place(&mut noted, [50., -40.], [70., -30.], CARD_SIZE);
        assert_eq!(noted.kind, Kind::Passage(passage), "the passage stays");
        assert_eq!(noted.card.as_ref().map(|card| card.offset), Some([20., -90.]));
    }
}
