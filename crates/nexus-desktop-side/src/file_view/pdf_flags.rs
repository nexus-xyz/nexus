//! The PDF reader's note flags: a small tab at the edge of the view for each note on a page out of sight, on the left
//! for the notes behind the pages shown and on the right for those ahead, each in its note's colour and labelled with
//! its page's printed label. A flag stands at its note's height: on the page's own height while the page shows whole
//! (Book, or a page zoomed out), else on the view's, below the toolbar, so flags hold still while the pages scroll past
//! (a rail). Flags too close to stand apart push down by at most one flag's height, past that they join the flag above
//! as a stack of paper edges. Resting on a flag previews its notes (the page, its chapter, the words or the quoted
//! passage), and a click jumps to the note and records the jump, so "Back to page N" returns. `]` and `[` step to the
//! next and previous note in page order, as jumps too.
//!
//! The flags read the notes only as the contract keeps them (`pdf_notes.rs`): any note on a page has one, whatever its
//! kind, and a note on the desk has none. They are elements, never painted alone: each has a role and a label.

use super::super::pdf_layout::Spot;
use super::super::pdf_notes::{Kind, Note, NoteId, Notes, PagePoint};
use super::pdf_toolbar::TOOLBAR;
use super::*;

actions!(file_view, [NextNote, PreviousNote]);

/// A flag's reach from the page's edge toward the view's, and its height, in logical pixels: measured as the smallest
/// that costs a reader reaching for it little time (about 5% over a 32 px button).
pub(super) const FLAG_REACH: f32 = 28.;
pub(super) const FLAG_HEIGHT: f32 = 24.;
/// The least reach a flag keeps when the text is close, and the room it leaves the text and the view's edge.
const MIN_REACH: f32 = 20.;
const TEXT_GAP: f32 = 4.;
const EDGE_GAP: f32 = 2.;
/// The gap between flags one above the other, and how far each paper edge of a stack steps out and down; a stack
/// draws up to `STACK_EDGES` of them.
const FLAG_GAP: f32 = 2.;
const STACK_STEP: f32 = 3.;
const STACK_EDGES: usize = 2;
/// PROVISIONAL: flags of one page whose tops are within one flag's height plus 8 px join one stack, so a page's notes
/// that stand close read as one flag.
const JOIN_DISTANCE: f32 = FLAG_HEIGHT + 8.;
/// A text block's margin, in points, until the page's text has been read: the narrowest measured in a book.
const DEFAULT_MARGIN: f32 = 34.7;
/// A jump lands this share of a page above its note, so the note is not at the reading line itself.
const LANDING_ABOVE: f32 = 0.05;
/// How far apart two spots must be, as a share of a page, to be two places.
const SAME_SPOT: f32 = 1e-4;
/// PROVISIONAL: `]` after the last note goes to the first, and `[` before the first goes to the last. Set false to stop
/// at the ends instead.
const WRAP_AT_ENDS: bool = true;
/// The preview's width, and the most characters of a note it shows.
const PREVIEW_WIDTH: f32 = 280.;
const PREVIEW_WORDS: usize = 160;
/// The flag's label: the page's printed label in a small mono face on every hue.
const FLAG_INK: u32 = 0x111113;

/// The flag the pointer rests on, as a note of its group, and whether its preview shows.
struct Hover {
    note: NoteId,
    shown: bool,
    on_flag: bool,
    on_popover: bool,
    _timer: Option<Task<()>>,
}

/// One PDF's flag state: the flag whose preview waits or shows, a number each change to it counts up so a timer set
/// before does nothing, and the note `]` or `[` last stepped to.
#[derive(Default)]
pub(super) struct PdfFlags {
    hover: Option<Hover>,
    turn: u64,
    stepped: Option<NoteId>,
}

/// Which edge a flag stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// The notes on pages behind those shown.
    Behind,
    /// The notes on pages ahead of those shown.
    Ahead,
}

/// Flags stacked: where the group stands (its top, in the view's pixels) and which of the flags given, by index,
/// stand in it, the one in front first.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Group {
    pub(super) y: f32,
    pub(super) members: Vec<usize>,
}

/// Stack flags that want the tops `wanted` (index and top, in any order): in height order each takes its top, or is
/// pushed down to clear the flag above by at most one flag height; one that would move further joins the flag above.
/// No top is past `lowest`; what would be past it joins the group above too.
pub(super) fn stack(wanted: &[(usize, f32)], lowest: f32) -> Vec<Group> {
    let mut order: Vec<(usize, f32)> = wanted.to_vec();
    order.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    let mut groups: Vec<Group> = Vec::new();
    for (n, top) in order {
        let clear = groups.last().map(|above| above.y + FLAG_HEIGHT + FLAG_GAP);
        match clear {
            Some(clear) if top < clear && (clear - top > FLAG_HEIGHT || clear > lowest) => {
                if let Some(above) = groups.last_mut() {
                    above.members.push(n);
                }
            }
            Some(clear) => groups.push(Group {
                y: top.max(clear),
                members: vec![n],
            }),
            None => groups.push(Group {
                y: top,
                members: vec![n],
            }),
        }
    }
    groups
}

/// Group flags of one page that stand near each other: `flags` are each flag's page and top (in any order); answers
/// groups of indexes, each in height order and each from one page, whose tops lie within `JOIN_DISTANCE` of the
/// group's first. The groups come in the order of their first flag's top.
pub(super) fn bunch(flags: &[(usize, f32)]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..flags.len()).collect();
    order.sort_by(|a, b| flags[*a].1.total_cmp(&flags[*b].1).then(a.cmp(b)));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    // The open group of each page, as its index in `groups`.
    let mut open: Vec<(usize, usize)> = Vec::new();
    for n in order {
        let (page, top) = flags[n];
        let near = open
            .iter()
            .find(|(p, _)| *p == page)
            .map(|(_, at)| *at)
            .filter(|at| top - flags[groups[*at][0]].1 <= JOIN_DISTANCE);
        match near {
            Some(at) => groups[at].push(n),
            None => {
                open.retain(|(p, _)| *p != page);
                open.push((page, groups.len()));
                groups.push(vec![n]);
            }
        }
    }
    groups
}

/// Where a note's height share becomes a flag's top: the page's own height while it shows whole, else the view's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rail {
    top: f32,
    span: f32,
    /// The lowest a flag's top may be in the view.
    lowest: f32,
}

impl Rail {
    /// The rail for a view `view` tall whose reference page spans `page` (top and bottom, in the view's pixels): the
    /// page's own height if it shows whole below the toolbar, else the view's below the toolbar.
    pub(super) fn of(page: (f32, f32), view: f32) -> Self {
        let room = (view - TOOLBAR).max(1.);
        let lowest = (view - FLAG_HEIGHT - STACK_EDGES as f32 * STACK_STEP - EDGE_GAP).max(TOOLBAR);
        if page.1 - page.0 <= room + 0.5 {
            Self {
                top: page.0,
                span: (page.1 - page.0).max(1.),
                lowest,
            }
        } else {
            Self {
                top: TOOLBAR,
                span: room,
                lowest,
            }
        }
    }

    /// The top of the flag for a note `share` of the way down its page (0 to 1), centred on that height and kept in
    /// the view below the toolbar.
    pub(super) fn top_of(self, share: f32) -> f32 {
        (self.top + share.clamp(0., 1.) * self.span - FLAG_HEIGHT / 2.).clamp(TOOLBAR + EDGE_GAP, self.lowest)
    }
}

/// How a flag stands at one edge: `edge` is how far the page's edge is from the view's on that side (negative when the
/// page runs past it), `text` how far its text block's edge is. Answers how far the flag's outer end is from the view's
/// edge, and its reach. The flag stands out from the page into the ground by at most the ground less `EDGE_GAP`, and
/// the rest lies on the page's margin; its reach shrinks to keep `TEXT_GAP` off the text, never under `MIN_REACH`.
pub(super) fn side_place(edge: f32, text: f32) -> (f32, f32) {
    let ground = edge.max(0.);
    let room = (ground - EDGE_GAP).max(0.);
    let free = (text - TEXT_GAP - ground).max(0.);
    let reach = FLAG_REACH.min(room + free).max(MIN_REACH);
    let out = reach.min(room);
    (ground - out, reach)
}

/// The margins of a page's text block, `(left, right)` in points, from its glyphs on a page `width` points wide.
fn margins(glyphs: &[super::super::pdf::PageGlyph], width: f32) -> Option<(f32, f32)> {
    let mut found: Option<(f32, f32)> = None;
    for glyph in glyphs.iter().filter(|glyph| !glyph.text.trim().is_empty()) {
        let (left, right) = (glyph.rect[0], glyph.rect[2]);
        found = Some(found.map_or((left, right), |(least, most)| (least.min(left), most.max(right))));
    }
    found.map(|(left, right)| (left.max(0.), (width - right).max(0.)))
}

/// A flag placed: its edge, its box in the view's pixels, and the notes in it (the one in front first).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placed {
    pub(super) side: Side,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) reach: f32,
    /// Whether the flag shows its page's label: a page's label shows once per edge, the other flags of that page are
    /// plain tabs of their note's colour.
    pub(super) labelled: bool,
    pub(super) notes: Vec<NoteId>,
}

/// What flags stand against: the pages shown (from 0, as a range), the rail their heights map onto, how a flag stands
/// at the left and right edges (`side_place`'s answer), and a note's height on its page as a share of it.
struct Stage<'a> {
    visible: std::ops::Range<usize>,
    rail: Rail,
    left: Option<(f32, f32)>,
    right: Option<(f32, f32)>,
    share: Box<dyn Fn(PagePoint) -> Option<f32> + 'a>,
}

/// The stage of the canvas's layouts (Continuous and Book), once its pages are laid out.
fn canvas_stage(pdf: &PdfPages, view: (f32, f32)) -> Option<Stage<'_>> {
    let canvas = pdf.canvas.as_ref()?;
    let layout = canvas.layout.as_ref().filter(|layout| !layout.pages.is_empty())?;
    let (scroll_x, scroll_y) = canvas.scrolled();
    let visible = layout.visible(scroll_y + layout.inset, scroll_y + view.1);
    if visible.is_empty() {
        return None;
    }
    let reference = layout.most_visible(scroll_y + layout.inset, scroll_y + view.1, visible.start);
    let [_, top, _, bottom] = layout.pages[reference];
    let rail = Rail::of((top - scroll_y, bottom - scroll_y), view.1);
    // The page nearest each edge: its edge and text block say where a flag may stand.
    let edge_page = |left: bool| {
        visible.clone().max_by(|a, b| {
            let reach = |n: usize| {
                if left { -layout.pages[n][0] } else { layout.pages[n][2] }
            };
            reach(*a).total_cmp(&reach(*b))
        })
    };
    let geometry = |left: bool| {
        let page = edge_page(left)?;
        let [page_left, _, page_right, _] = layout.pages[page];
        let width = (page_right - page_left) / layout.scale;
        let (margin_left, margin_right) = canvas
            .texts
            .get(&page)
            .and_then(|text| margins(&text.glyphs, width))
            .map(|(left, right)| (left * layout.scale, right * layout.scale))
            .unwrap_or((DEFAULT_MARGIN * layout.scale, DEFAULT_MARGIN * layout.scale));
        let (edge, margin) = if left {
            (page_left - scroll_x, margin_left)
        } else {
            (view.0 - (page_right - scroll_x), margin_right)
        };
        Some(side_place(edge, edge + margin))
    };
    Some(Stage {
        rail,
        left: geometry(true),
        right: geometry(false),
        share: Box::new(move |at| {
            let box_ = layout.pages.get(at.page.checked_sub(1)?)?;
            Some(at.spot((box_[3] - box_[1]) / layout.scale).down)
        }),
        visible,
    })
}

/// The stage of one page at a time: the page drawn, centred in the view's width below the toolbar (as the pane paints
/// it), which shows whole or runs past the view's foot (then the rail is the view's). Other pages' heights are the
/// canvas's when it has opened, else this page's own.
fn one_page_stage(pdf: &PdfPages, view: (f32, f32)) -> Option<Stage<'_>> {
    let (sheets, (width, height)) = pdf.drawn.as_ref().filter(|(sheets, _)| !sheets.is_empty())?;
    let first = sheets.iter().map(|sheet| sheet.page).min()?.saturating_sub(1);
    let last = sheets.iter().map(|sheet| sheet.page).max()?;
    let scale = sheets[0].scale.max(f32::EPSILON);
    let group_left = INSET + ((view.0 - 2. * INSET - width) / 2.).max(0.);
    let (page_left, page_right) = (group_left, group_left + width);
    let top = TOOLBAR + INSET;
    let (margin_left, margin_right) =
        margins(&pdf.glyphs, *width).unwrap_or((DEFAULT_MARGIN * scale, DEFAULT_MARGIN * scale));
    let own = height / scale;
    Some(Stage {
        visible: first..last,
        rail: Rail::of((top, top + height), view.1),
        left: Some(side_place(page_left, page_left + margin_left)),
        right: Some(side_place(view.0 - page_right, view.0 - page_right + margin_right)),
        share: Box::new(move |at| {
            let known = pdf.pages.is_none_or(|pages| at.page >= 1 && at.page <= pages);
            let tall = pdf.canvas.as_ref().and_then(|canvas| canvas.page_height(at.page));
            known.then(|| at.spot(tall.unwrap_or(own)).down)
        }),
    })
}

/// The flags for a view `view` big (the toolbar included), none while the pages are not laid out or drawn.
pub(super) fn plan(pdf: &PdfPages, view: (f32, f32)) -> Vec<Placed> {
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return Vec::new();
    };
    let stage = if pdf.mode == ReadMode::OnePage {
        one_page_stage(pdf, view)
    } else {
        canvas_stage(pdf, view)
    };
    let Some(Stage {
        visible,
        rail,
        left: left_place,
        right: right_place,
        share,
    }) = stage
    else {
        return Vec::new();
    };
    let mut placed = Vec::new();
    for (side, left) in [(Side::Behind, true), (Side::Ahead, false)] {
        let place = if left { left_place } else { right_place };
        let Some((out, reach)) = place else {
            continue;
        };
        let mut flags: Vec<(&Note, f32)> = Vec::new();
        for note in notes.in_page_order() {
            let Some(at) = note.point() else {
                continue;
            };
            let on_side = match side {
                Side::Behind => at.page.saturating_sub(1) < visible.start,
                Side::Ahead => at.page > visible.end,
            };
            if !on_side {
                continue;
            }
            let Some(share) = share(at) else {
                continue;
            };
            flags.push((note, rail.top_of(share)));
        }
        // Notes of one page that stand near each other join before the flags are stacked.
        let tops: Vec<(usize, f32)> = flags
            .iter()
            .map(|(note, top)| (note.page().unwrap_or(0), *top))
            .collect();
        let bunches = bunch(&tops);
        let wanted: Vec<(usize, f32)> = bunches
            .iter()
            .enumerate()
            .map(|(n, members)| (n, tops[members[0]].1))
            .collect();
        let mut named: Vec<usize> = Vec::new();
        for group in stack(&wanted, rail.lowest) {
            let members: Vec<usize> = group.members.iter().flat_map(|n| bunches[*n].iter().copied()).collect();
            let page = tops[members[0]].0;
            // Each page's label shows once per edge, on its highest flag.
            let labelled = !named.contains(&page);
            if labelled {
                named.push(page);
            }
            placed.push(Placed {
                side,
                x: if left { out } else { view.0 - out - reach },
                y: group.y,
                reach,
                labelled,
                notes: members.iter().map(|n| flags[*n].0.id.clone()).collect(),
            });
        }
    }
    placed
}

/// A note's words for a flag and its preview: what it says, and the passage it quotes if it has one. A note of ink
/// alone says "Drawing".
pub(super) fn words(note: &Note) -> (String, Option<String>) {
    let tidy = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = note
        .card
        .as_ref()
        .map(|card| tidy(&card.text))
        .filter(|text| !text.is_empty());
    let quote = match &note.kind {
        Kind::Passage(passage) => Some(tidy(&passage.text)).filter(|text| !text.is_empty()),
        _ => None,
    };
    match (said, quote) {
        (Some(said), quote) => (said, quote),
        (None, Some(quote)) => (quote, None),
        (None, None) => {
            let strokes = match &note.kind {
                Kind::Ink { ink, .. } => ink.strokes.len(),
                _ => note.card.as_ref().map_or(0, |card| card.ink.strokes.len()),
            };
            match strokes {
                0 => ("Empty note".to_owned(), None),
                1 => ("Drawing".to_owned(), None),
                n => (format!("Drawing, {n} strokes"), None),
            }
        }
    }
}

/// `text` cut to `most` characters, with an ellipsis if it was longer.
fn short(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// What a screen reader says of a flag: the first note's page and words, and how many notes the flag holds.
fn flag_label(page: &str, said: &str, count: usize) -> String {
    if count == 1 {
        format!("Note on page {page}: {said}")
    } else {
        format!("{count} notes, the first on page {page}: {said}")
    }
}

/// Where a jump to `note` lands: its page and, `LANDING_ABOVE` above its height on the page when the page's height is
/// known (else the page's top).
fn landing(note: &Note, height: impl Fn(usize) -> Option<f32>) -> Option<Spot> {
    let at = note.point()?;
    let share = at.spot(height(at.page).unwrap_or(0.)).down;
    Some(Spot {
        page: at.page,
        down: (share - LANDING_ABOVE).max(0.),
    })
}

fn before(a: Spot, b: Spot) -> bool {
    a.page < b.page || (a.page == b.page && a.down < b.down - SAME_SPOT)
}

/// The note `]` (`forward`) or `[` goes to, of notes whose landings are `spots` in page order, from `here`; when the
/// last step stopped on `stepped` (an index) and the view is still there, the note after or before that one. Answers
/// its index. At an end it wraps, or stops (`WRAP_AT_ENDS`).
pub(super) fn pick(spots: &[Spot], here: Spot, stepped: Option<usize>, forward: bool, wrap: bool) -> Option<usize> {
    let last = spots.len().checked_sub(1)?;
    let found = match (stepped, forward) {
        (Some(at), true) => (at < last).then_some(at + 1),
        (Some(at), false) => at.checked_sub(1),
        (None, true) => spots.iter().position(|spot| before(here, *spot)),
        (None, false) => spots.iter().rposition(|spot| before(*spot, here)),
    };
    found.or_else(|| wrap.then_some(if forward { 0 } else { last }))
}

/// The flags over the view, for the canvas's hook (`pdf_marks::paint_view`): each flag and the preview of the one the
/// pointer rests on.
pub(super) fn flags(pdf: &PdfPages, view: (f32, f32), cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return Vec::new();
    };
    let placed = plan(pdf, view);
    let mut out: Vec<AnyElement> = Vec::new();
    for (n, flag) in placed.iter().enumerate() {
        let members: Vec<&Note> = flag.notes.iter().filter_map(|id| notes.get(id)).collect();
        let Some(front) = members.first() else {
            continue;
        };
        let page = front.page().unwrap_or(1);
        let name = pdf.page_name(page);
        let said = short(&words(front).0, PREVIEW_WORDS);
        let label = flag_label(&name, &said, members.len());
        let outward = if flag.side == Side::Behind { -1. } else { 1. };
        // The paper edges of a stack, behind the front, each stepping out and down.
        for (step, under) in members.iter().skip(1).take(STACK_EDGES).enumerate().rev() {
            let step = (step + 1) as f32 * STACK_STEP;
            out.push(
                div()
                    .absolute()
                    .left(px(flag.x + outward * step))
                    .top(px(flag.y + step))
                    .w(px(flag.reach))
                    .h(px(FLAG_HEIGHT))
                    .rounded(px(3.))
                    .bg(rgb(under.hue.rgb()))
                    .border_1()
                    .border_color(rgba(FLAG_INK << 8 | 0x40))
                    .into_any_element(),
            );
        }
        let id = front.id.clone();
        let hovered = id.clone();
        out.push(
            div()
                .id(("pdf-note-flag", n))
                .debug_selector(move || format!("pdf-note-flag-{n}"))
                .absolute()
                .left(px(flag.x))
                .top(px(flag.y))
                .w(px(flag.reach))
                .h(px(FLAG_HEIGHT))
                .rounded(px(3.))
                .bg(rgb(front.hue.rgb()))
                .border_1()
                .border_color(rgba(FLAG_INK << 8 | 0x40))
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .font_family(crate::pages::ui::MONO)
                .text_size(px(11.))
                .text_color(rgb(FLAG_INK))
                .whitespace_nowrap()
                .occlude()
                .cursor_pointer()
                .role(accesskit::Role::Button)
                .aria_label(label)
                .children(flag.labelled.then_some(name))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| this.hover_flag(hovered.clone(), *over, cx)))
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_note(&id, cx)))
                .into_any_element(),
        );
    }
    out.extend(preview(pdf, notes, &placed, view, cx));
    out
}

/// The popover of the flag the pointer rested on, beside it and inside the view: its page, its chapter, and the words
/// of each note in it, each row a jump.
fn preview(
    pdf: &PdfPages,
    notes: &Notes,
    placed: &[Placed],
    view: (f32, f32),
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    let hover = pdf.flags.hover.as_ref().filter(|hover| hover.shown)?;
    // A link's preview and a flag's never show together: the newer closes the older.
    if pdf.canvas.as_ref().is_some_and(|canvas| canvas.previewed().is_some()) {
        return None;
    }
    let at = placed.iter().position(|flag| flag.notes.contains(&hover.note))?;
    let flag = &placed[at];
    let palette = cx.global::<crate::pages::Theme>().0;
    let width = PREVIEW_WIDTH.min(view.0 - 16.).max(120.);
    let rows: Vec<&Note> = flag.notes.iter().filter_map(|id| notes.get(id)).collect();
    let height = 16. + rows.len().min(6) as f32 * if rows.len() == 1 { 92. } else { 62. };
    let x = match flag.side {
        Side::Behind => (flag.x + flag.reach + 6.).min(view.0 - width - 8.),
        Side::Ahead => flag.x - 6. - width,
    }
    .max(8.);
    let y = flag.y.min(view.1 - height - 8.).max(TOOLBAR + 4.);
    let column = rows.iter().take(6).enumerate().map(|(n, note)| {
        let page = note.page().unwrap_or(1);
        let down = note.point().map_or(0., |at| {
            let height = page_height(pdf, at.page).unwrap_or(0.);
            at.spot(height).down
        });
        let chapter = chapter_at(pdf, Spot { page, down });
        let (said, quote) = words(note);
        let id = note.id.clone();
        let name = pdf.page_name(page);
        v_flex()
            .id(("pdf-note-flag-row", n))
            .px(px(10.))
            .py(px(6.))
            .gap(px(2.))
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .role(accesskit::Role::Button)
            .aria_label(format!(
                "Go to the note on page {name}: {}",
                short(&said, PREVIEW_WORDS)
            ))
            .child(
                h_flex()
                    .gap(px(6.))
                    .text_size(px(11.))
                    .child(
                        div()
                            .w(px(8.))
                            .h(px(8.))
                            .mt(px(2.))
                            .flex_none()
                            .rounded(px(2.))
                            .bg(rgb(note.hue.rgb())),
                    )
                    .child(div().text_color(palette.foreground).child(format!("Page {name}")))
                    .children(chapter.map(|chapter| {
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_color(palette.faint)
                            .child(chapter)
                    })),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(palette.foreground)
                    .child(short(&said, PREVIEW_WORDS)),
            )
            .children(quote.map(|quote| {
                div()
                    .text_size(px(11.))
                    .text_color(palette.secondary)
                    .child(format!("“{}”", short(&quote, PREVIEW_WORDS / 2)))
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.go_to_note(&id, cx)))
    });
    let popover = v_flex()
        .id("pdf-note-flag-preview")
        .debug_selector(|| "pdf-note-flag-preview".into())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .py(px(4.))
        .occlude()
        .rounded(px(crate::tokens::radius::CARD))
        .floating_ground(crate::tokens::radius::CARD, palette.menu, false, &palette)
        .border_1()
        .border_color(palette.border)
        .shadow(palette.pop_shadow(palette.pop_ring()))
        .on_hover(cx.listener(|this, over: &bool, _, cx| this.hover_flag_preview(*over, cx)))
        .children(column);
    Some(crate::motion::fade_in(popover, ("pdf-note-flag-in", at)).into_any_element())
}

/// The height in points of page `page` (from 1), as the Notes list reads it (`Canvas::page_height`).
/// One page at a time, before the canvas has opened, the page shown stands for every page.
fn page_height(pdf: &PdfPages, page: usize) -> Option<f32> {
    pdf.canvas
        .as_ref()
        .and_then(|canvas| canvas.page_height(page))
        .or_else(|| {
            let (sheets, (_, height)) = pdf.drawn.as_ref().filter(|_| pdf.mode == ReadMode::OnePage)?;
            Some(height / sheets.first()?.scale.max(f32::EPSILON))
        })
}

/// The title of the chapter of the outline being read at `at`, if the PDF has an outline.
fn chapter_at(pdf: &PdfPages, at: Spot) -> Option<String> {
    let outline = &pdf.contents.outline;
    let entry = outline.current(at)?;
    Some(outline.entries().get(entry)?.title.clone())
}

/// After `delay`, show the preview or close it (`FileView::flag_due`), unless the hover changed since `turn`.
fn flag_after(delay: std::time::Duration, turn: u64, cx: &mut Context<FileView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(delay).await;
        let _ = this.update(cx, |this, cx| this.flag_due(turn, cx));
    })
}

/// `]` and `[` over the notes in page order; with no note the keys go on.
pub(super) fn with_note_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element
        .on_action(cx.listener(|this, _: &NextNote, _, cx| {
            if !this.step_note(true, cx) {
                cx.propagate();
            }
        }))
        .on_action(cx.listener(|this, _: &PreviousNote, _, cx| {
            if !this.step_note(false, cx) {
                cx.propagate();
            }
        }))
}

impl FileView {
    /// The pointer came onto (`over`) or left the flag of note `note`. Resting on it `PREVIEW_DELAY` shows its
    /// preview; leaving it sooner shows nothing; leaving a shown preview's flag closes it `PREVIEW_GRACE` later, unless
    /// the pointer is on the popover by then.
    pub(super) fn hover_flag(&mut self, note: NoteId, over: bool, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let flags = &mut pdf.flags;
        let same = flags.hover.as_ref().is_some_and(|hover| hover.note == note);
        if over && !same {
            flags.turn += 1;
            let timer = flag_after(super::pdf_canvas::PREVIEW_DELAY, flags.turn, cx);
            let left = flags.hover.replace(Hover {
                note,
                shown: false,
                on_flag: true,
                on_popover: false,
                _timer: Some(timer),
            });
            if left.is_some_and(|hover| hover.shown) {
                cx.notify();
            }
            return;
        }
        let Some(hover) = flags.hover.as_mut().filter(|_| same) else {
            return;
        };
        hover.on_flag = over;
        if !hover.shown {
            if !over {
                flags.hover = None;
            }
            return;
        }
        flags.turn += 1;
        hover._timer =
            (!over && !hover.on_popover).then(|| flag_after(super::pdf_canvas::PREVIEW_GRACE, flags.turn, cx));
    }

    /// The pointer came onto (`over`) or left a shown flag preview's popover.
    pub(super) fn hover_flag_preview(&mut self, over: bool, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let flags = &mut pdf.flags;
        flags.turn += 1;
        let turn = flags.turn;
        let Some(hover) = flags.hover.as_mut().filter(|hover| hover.shown) else {
            return;
        };
        hover.on_popover = over;
        hover._timer = (!over && !hover.on_flag).then(|| flag_after(super::pdf_canvas::PREVIEW_GRACE, turn, cx));
    }

    /// A hover timer set at `turn` is due: show the preview the pointer rested for, or close the one it left.
    fn flag_due(&mut self, turn: u64, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        if pdf.flags.turn != turn {
            return;
        }
        let Some(hover) = pdf.flags.hover.as_mut() else {
            return;
        };
        let opened = !hover.shown;
        if opened {
            hover.shown = true;
        } else if !hover.on_flag && !hover.on_popover {
            pdf.flags.hover = None;
        }
        if opened {
            // A link's preview and a flag's never show together.
            self.close_preview(cx);
        }
        cx.notify();
    }

    /// Whether a flag's preview shows, which Escape closes.
    pub(super) fn flag_preview_shown(&self) -> bool {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &self.state
        else {
            return false;
        };
        pdf.flags.hover.as_ref().is_some_and(|hover| hover.shown) && !self.preview_shown()
    }

    /// Close the flag preview, shown or waiting to show (Escape). Answers whether one showed.
    pub(super) fn close_flag_preview(&mut self, cx: &mut Context<Self>) -> bool {
        let shown = self.flag_preview_shown();
        if let Some(pdf) = self.pdf_mut() {
            pdf.flags.hover = None;
        }
        if shown {
            cx.notify();
        }
        shown
    }

    /// Jump to note `id`: its page, a little above its height. A jump, which Back returns from.
    pub(super) fn go_to_note(&mut self, id: &NoteId, cx: &mut Context<Self>) {
        let width = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let Some(note) = pdf.notes.notes.as_ref().and_then(|notes| notes.get(id)) else {
            return;
        };
        let Some(to) = landing(note, |page| page_height(pdf, page)) else {
            return;
        };
        pdf.flags.hover = None;
        pdf.flags.stepped = Some(id.clone());
        let to = Spot {
            page: to.page.clamp(1, pdf.pages.unwrap_or(to.page).max(1)),
            ..to
        };
        let from = pdf.spot(width);
        if from != to {
            pdf.history.jumped(from);
        }
        pdf.show(to);
        cx.notify();
    }

    /// `]` (`forward`) or `[`: go to the next or previous note in page order from where the view is, a jump. Answers
    /// whether the PDF has a note to go to.
    pub(super) fn step_note(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let width = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let Some(notes) = pdf.notes.notes.as_ref() else {
            return false;
        };
        let here = pdf.spot(width);
        let found: Vec<(NoteId, Spot)> = notes
            .in_page_order()
            .into_iter()
            .filter_map(|note| Some((note.id.clone(), landing(note, |page| page_height(pdf, page))?)))
            .collect();
        let spots: Vec<Spot> = found.iter().map(|(_, spot)| *spot).collect();
        // Still where the last step landed: go on from that note, though other notes land on the same line.
        let stepped = pdf.flags.stepped.as_ref().and_then(|last| {
            let at = found.iter().position(|(id, _)| id == last)?;
            (!before(here, spots[at]) && !before(spots[at], here)).then_some(at)
        });
        let Some(to) = pick(&spots, here, stepped, forward, WRAP_AT_ENDS) else {
            return false;
        };
        let id = found[to].0.clone();
        self.go_to_note(&id, cx);
        true
    }
}

#[cfg(test)]
#[path = "pdf_flags_tests.rs"]
mod tests;
