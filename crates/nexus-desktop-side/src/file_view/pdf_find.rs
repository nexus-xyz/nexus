//! The PDF reader's find bar: ⌘F opens a field over the pages, docked under the right of the toolbar, and what is
//! typed is searched for a moment after typing pauses, over the index the render thread makes once the bar first opens
//! (`pdf_find.rs`). The bar counts the matches ("12 of 41", "…" while pages are still to be indexed), every match on
//! the pages in view is tinted and the one shown more strongly; ⌘G and Enter go to the next one, ⇧⌘G and ⇧Enter to the
//! one before, round at the ends, a third of the way down the view below the toolbar unless it shows already there.
//! The first jump of a find is a jump Back returns
//! from; the selection stays as it was. The list button opens the matches under the field, each with its printed page
//! and the words around it: a click or Enter goes there, ↑ and ↓ move through them. Escape, or the close button,
//! closes the bar and clears its tints; the index stays while the PDF is open.

use super::super::pdf::PageGlyph;
use super::super::pdf_find::{Find, Hit};
use super::super::pdf_layout::Spot;
use super::*;

/// How long typing pauses before the search starts.
pub(super) const PAUSE: std::time::Duration = std::time::Duration::from_millis(150);
/// The bar's widest, and the room it keeps from the view's edges.
const WIDEST: f32 = 360.;
const EDGE: f32 = 8.;
/// The bar's row, and the line under it for a PDF without text.
const BAR: f32 = 36.;
const NOTE: f32 = 28.;
/// A match's row in the list, and the most rows the list shows before it scrolls.
const ROW: f32 = 28.;
const ROWS: usize = 8;

/// The bar's width in a view `room` wide.
fn bar_width(room: f32) -> f32 {
    WIDEST.min(room - 2. * EDGE).max(160.)
}

/// The list's padding above and below its rows.
const LIST_PAD: f32 = 8.;
/// The share of the view's height the list may take, and the fewest rows it keeps however short the view.
/// PROVISIONAL: a third; change `LIST_SHARE`.
const LIST_SHARE: f32 = 1. / 3.;
const LEAST_ROWS: usize = 2;

/// How many rows the list shows for `count` matches in a view `high` tall: up to `ROWS`, fewer when the view is short
/// so the list takes at most `LIST_SHARE` of it (never fewer than `LEAST_ROWS`), the rest scrolling inside.
fn list_rows(count: usize, high: f32) -> usize {
    let fit = ((high * LIST_SHARE - LIST_PAD) / ROW).floor().max(0.) as usize;
    count.min(ROWS).min(fit.max(LEAST_ROWS))
}

/// The list's height for `count` matches in a view `high` tall: whole rows, so the row scrolled to is shown in full.
fn list_height(count: usize, high: f32) -> f32 {
    list_rows(count, high) as f32 * ROW + LIST_PAD
}

/// Scroll the list so `row` shows, moving it only when it is out of view.
fn show_row(scroll: &UniformListScrollHandle, row: usize) {
    scroll.scroll_to_item(row, ScrollStrategy::Nearest);
}

/// The bar's top: docked under the right of the toolbar.
const TOP: f32 = super::pdf_toolbar::TOOLBAR + EDGE;

/// The keys that open find and go to the next and previous match, as macOS apps and browsers use them.
const FIND_KEYS: &str = if cfg!(target_os = "macos") { "cmd-f" } else { "ctrl-f" };
const NEXT_KEYS: &str = if cfg!(target_os = "macos") { "cmd-g" } else { "ctrl-g" };
const PREVIOUS_KEYS: &str = if cfg!(target_os = "macos") {
    "cmd-shift-g"
} else {
    "ctrl-shift-g"
};

/// Find in one PDF: the bar, the index and its matches.
pub(super) struct PdfFind {
    pub(super) open: bool,
    pub(super) find: Find,
    /// Each page's printed label (from 0), for the list.
    names: Arc<Vec<String>>,
    pub(super) field: Option<(Entity<InputState>, Subscription)>,
    typed: String,
    /// Whether the list of matches shows, and the row the arrow keys are on in it.
    pub(super) list: bool,
    pub(super) chosen: Option<usize>,
    scroll: UniformListScrollHandle,
    /// Whether this find (from the bar opening to its closing) has jumped: only its first jump is recorded.
    jumped: bool,
    /// The match to bring into view once its page's text comes.
    pub(super) revealing: Option<Hit>,
    _pause: Option<Task<()>>,
    _search: Option<Task<()>>,
}

impl Default for PdfFind {
    fn default() -> Self {
        Self {
            open: false,
            find: Find::default(),
            names: Arc::default(),
            field: None,
            typed: String::new(),
            list: false,
            chosen: None,
            scroll: UniformListScrollHandle::new(),
            jumped: false,
            revealing: None,
            _pause: None,
            _search: None,
        }
    }
}

impl PdfFind {
    /// What the bar's count reads: nothing before a query, the matches' count, or nothing for a PDF without text (a
    /// line under the field says so).
    pub(super) fn label(&self) -> String {
        match self.find.matches() {
            Some(_) if self.find.no_text() => String::new(),
            Some(_) if self.find.pages() == 0 => "…".into(),
            Some(matches) => matches.label(),
            None => String::new(),
        }
    }

    /// What the bar covers of a view of `view` size, `[left, top, right, bottom]` in its pixels.
    pub(super) fn covered(&self, (wide, high): (f32, f32)) -> [f32; 4] {
        let count = self.find.matches().map_or(0, |matches| matches.hits().len());
        let mut tall = BAR;
        if self.find.no_text() {
            tall += NOTE;
        }
        if self.list && count > 0 {
            tall += list_height(count, high) + 1.;
        }
        [wide - EDGE - bar_width(wide), TOP, wide - EDGE, TOP + tall]
    }

    /// The tints of the matches on page `page` (from 0), whose glyphs are `glyphs`, for pages in `theme`: a box per
    /// line of each, the one shown in the stronger colour. None while the bar is closed.
    pub(super) fn tints_on(
        &self,
        page: usize,
        glyphs: &[PageGlyph],
        blocks: Option<&crate::pdf_blocks::Blocks>,
        theme: Theme,
    ) -> Vec<([f32; 4], Hsla)> {
        let Some(matches) = self.find.matches().filter(|_| self.open) else {
            return Vec::new();
        };
        let (all, current) = theme.find();
        let (start, hits) = matches.on_page(page);
        hits.iter()
            .enumerate()
            .filter(|(_, hit)| hit.first < glyphs.len() && hit.last < glyphs.len())
            .flat_map(|(n, hit)| {
                let colour = if matches.current() == Some(start + n) {
                    current
                } else {
                    all
                };
                crate::pdf_find::span_boxes(glyphs, blocks, hit.first, hit.last)
                    .into_iter()
                    .map(move |line| (line, colour))
            })
            .collect()
    }
}

impl FileView {
    /// ⌘F: open the bar with focus in its field, its text selected so typing replaces it. The first time, the render
    /// thread starts indexing (`keep_find_indexing`); the last query, kept in the field, is searched again.
    pub(super) fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let opening = !pdf.find.open;
        pdf.find.open = true;
        let (input, made) = match &pdf.find.field {
            Some((input, _)) => (input.clone(), false),
            None => {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in PDF"));
                let changes = cx.subscribe(&input, |this: &mut FileView, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let typed = input.read(cx).value().to_string();
                        this.find_typed(typed, cx);
                    }
                });
                pdf.find.field = Some((input.clone(), changes));
                (input, true)
            }
        };
        input.update(cx, |input, cx| input.focus(window, cx));
        if !made {
            window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx);
        }
        if opening && !pdf.find.typed.trim().is_empty() {
            self.search_now(cx);
        }
        self.keep_find_indexing(cx);
        cx.notify();
    }

    /// Escape: close the bar, clear its tints and stop searching, with focus back on the page. The text stays in the
    /// field for the next ⌘F, and the index for the next search.
    pub(super) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let find = &mut pdf.find;
        let inside = find
            .field
            .as_ref()
            .is_some_and(|(input, _)| input.read(cx).focus_handle(cx).contains_focused(window, cx));
        find.open = false;
        find.list = false;
        find.chosen = None;
        find.jumped = false;
        find.revealing = None;
        find._pause = None;
        find._search = None;
        find.find.clear();
        if let Some(focus) = pdf.focus.clone().filter(|_| inside) {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// Before painting, while the bar is open: the index covers every page of the PDF (`index_pdf`).
    pub(super) fn keep_find_indexing(&mut self, cx: &mut Context<Self>) {
        if self.pdf_mut().is_some_and(|pdf| pdf.find.open) {
            self.index_pdf(cx);
        }
    }

    /// The index covers every page of the PDF, and the render thread makes it from the page being read (One page opens
    /// the render thread for it): for find, and for notes' passages to find their words again (`pdf_passages.rs`).
    pub(super) fn index_pdf(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let from = pdf.page.saturating_sub(1);
        let Some(canvas) = pdf.canvas.as_mut() else {
            self.open_canvas(cx);
            return;
        };
        let pages = canvas.page_count();
        canvas.engine.index(from);
        if pdf.find.find.pages() == pages {
            return;
        }
        pdf.find.find = Find::new(pages);
        pdf.find.names = Arc::new((1..=pages).map(|page| pdf.page_name(page)).collect());
        // What was typed while the document opened is searched now.
        if pdf.find.open && !pdf.find.typed.trim().is_empty() {
            self.search_now(cx);
        }
    }

    /// The field's text changed: search it once typing pauses for `PAUSE`.
    pub(super) fn find_typed(&mut self, typed: String, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        if pdf.find.typed == typed {
            return;
        }
        pdf.find.typed = typed;
        pdf.find._pause = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| this.search_now(cx));
        }));
    }

    /// Search for what is typed, from the match shown, else the page being read: the pages indexed so far are searched
    /// off the UI thread, and those indexed later as they come. A search still on its way for the last query is
    /// dropped.
    pub(super) fn search_now(&mut self, cx: &mut Context<Self>) {
        let permit = self.lifetime.capture();
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let find = &mut pdf.find;
        let from = find
            .find
            .matches()
            .and_then(|matches| matches.current_hit())
            .map_or(pdf.page.saturating_sub(1), |hit| hit.page);
        find.chosen = None;
        find.revealing = None;
        find._pause = None;
        find._search = None;
        let batch = find.find.start(&find.typed, from).filter(|batch| !batch.is_empty());
        if let Some(batch) = batch {
            let search = cx.background_executor().spawn(async move { batch.run() });
            find._search = Some(cx.spawn(async move |this, cx| {
                let (generation, found) = search.await;
                let _ = this.update(cx, |this, cx| {
                    if !permit.current() {
                        return;
                    }
                    let settled = this.pdf_mut().and_then(|pdf| pdf.find.find.searched(generation, found));
                    if settled == Some(true) {
                        this.reveal_found(cx);
                    }
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// ⌘G, Enter and the bar's down arrow (`by` 1), ⇧⌘G, ⇧Enter and its up arrow (-1): the next or previous match,
    /// round at the ends.
    pub(super) fn step_find(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut().filter(|pdf| pdf.find.open) else {
            return;
        };
        pdf.find.chosen = None;
        let stepped = pdf
            .find
            .find
            .matches_mut()
            .and_then(|matches| matches.step(by))
            .is_some();
        if stepped {
            self.reveal_found(cx);
        }
        cx.notify();
    }

    /// Go to match `at` (a row of the list).
    pub(super) fn go_to_found(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        pdf.find.chosen = None;
        if pdf
            .find
            .find
            .matches_mut()
            .and_then(|matches| matches.select(at))
            .is_some()
        {
            self.reveal_found(cx);
        }
        cx.notify();
    }

    /// Bring the match shown into view: on the canvas a third of the way down the view unless it shows already (once
    /// its page's text has come, for where on the page it is), one page at a time its page. The find's first jump is
    /// recorded, so Back returns to where the reader was.
    pub(super) fn reveal_found(&mut self, cx: &mut Context<Self>) {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let Some((at, hit)) = pdf
            .find
            .find
            .matches()
            .and_then(|matches| Some((matches.current()?, matches.current_hit()?.clone())))
        else {
            return;
        };
        show_row(&pdf.find.scroll, at);
        let room = pane - pdf.contents.pushes(pane);
        let from = pdf.spot(room);
        let moved = match pdf.canvas.as_mut().filter(|_| pdf.mode != ReadMode::OnePage) {
            Some(canvas) => match canvas.texts.get(&hit.page) {
                Some(text) => {
                    let lines = crate::pdf_find::span_boxes(&text.glyphs, Some(&text.blocks), hit.first, hit.last);
                    let boxed = lines
                        .into_iter()
                        .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
                    let covered = pdf.find.covered(canvas.view_size(room));
                    pdf.find.revealing = None;
                    boxed.is_some_and(|rect| canvas.reveal(hit.page, rect, covered, room))
                }
                None => {
                    canvas.engine.text(hit.page);
                    pdf.find.revealing = Some(hit);
                    false
                }
            },
            None => {
                let to = hit.page + 1;
                let moved = to != pdf.page;
                if moved {
                    pdf.show(Spot::top(to));
                }
                moved
            }
        };
        if moved && !pdf.find.jumped {
            pdf.find.jumped = true;
            pdf.history.jumped(from);
        }
        cx.notify();
    }

    /// A key in the field: Enter and ⇧Enter step (Enter on a row the arrow keys chose goes there), ↑ and ↓ move through
    /// the open list, Escape closes. Answers whether it took the key.
    pub(super) fn find_key(&mut self, key: &str, shift: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let find = &mut pdf.find;
        let count = find.find.matches().map_or(0, |matches| matches.hits().len());
        match key {
            "escape" => self.close_find(window, cx),
            "enter" => match find.chosen {
                Some(row) if !shift => self.go_to_found(row, cx),
                _ => self.step_find(if shift { -1 } else { 1 }, cx),
            },
            "up" | "down" if find.list && count > 0 => {
                let start = find
                    .chosen
                    .or(find.find.matches().and_then(|matches| matches.current()));
                let row = match (start, key) {
                    (None, "up") => count - 1,
                    (None, _) => 0,
                    (Some(row), "up") => row.saturating_sub(1),
                    (Some(row), _) => (row + 1).min(count - 1),
                };
                find.chosen = Some(row);
                show_row(&find.scroll, row);
                cx.notify();
            }
            _ => return false,
        }
        true
    }

    /// Show or hide the list of matches. Shown, it may cover the match shown: that comes out from under it.
    pub(super) fn toggle_find_list(&mut self, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        pdf.find.list = !pdf.find.list;
        pdf.find.chosen = None;
        if pdf.find.list {
            self.reveal_found(cx);
        }
        cx.notify();
    }
}

/// ⌘F, ⌘G and ⇧⌘G on the page and in the bar.
pub(super) fn with_find_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element
        .on_action(cx.listener(|this, _: &FindInPdf, window, cx| this.open_find(window, cx)))
        .on_action(cx.listener(|this, _: &FindNextInPdf, _, cx| this.step_find(1, cx)))
        .on_action(cx.listener(|this, _: &FindPreviousInPdf, _, cx| this.step_find(-1, cx)))
}

/// The toolbar's Find button.
pub(super) fn find_button(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Stateful<Div> {
    icon_button("pdf-find-toggle", Lucide::Search, palette)
        .when(pdf.find.open, |button| button.bg(palette.menu_hover))
        .tip_icon_keys("Find", FIND_KEYS)
        .on_click(cx.listener(|this, _, window, cx| {
            if this.pdf_mut().is_some_and(|pdf| pdf.find.open) {
                this.close_find(window, cx);
            } else {
                this.open_find(window, cx);
            }
        }))
}

/// The bar under the toolbar's right of a view `room` wide and `high` tall, while it is open: the field, the count, previous,
/// next, the list button and close; under them a line for a PDF without text, and the list when it shows.
pub(super) fn find_bar(
    pdf: &PdfPages,
    (room, high): (f32, f32),
    palette: Palette,
    cx: &mut Context<FileView>,
) -> Option<AnyElement> {
    let find = &pdf.find;
    if !find.open {
        return None;
    }
    let (input, _) = find.field.as_ref()?;
    let wide = bar_width(room);
    let matches = find.find.matches();
    let count = matches.map_or(0, |matches| matches.hits().len());
    let step = |id: &'static str, icon: Lucide, label: &'static str, keys: &'static str, by: isize| {
        crate::icon_button_when(id, icon, count > 0, palette)
            .tip_icon_keys(label, keys)
            .when(count > 0, |button| {
                button.on_click(cx.listener(move |this, _, _, cx| this.step_find(by, cx)))
            })
    };
    let label = find.label();
    let row = h_flex()
        .h(px(BAR))
        .pl(px(10.))
        .pr(px(4.))
        .gap(px(4.))
        .child(
            gpui_kit::component::Icon::new(Lucide::Search)
                .size(px(14.))
                .text_color(palette.faint),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(13.))
                .child(Input::new(input).appearance(false))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    let modifiers = event.keystroke.modifiers;
                    let plain = !modifiers.platform && !modifiers.control && !modifiers.alt;
                    if plain && this.find_key(&event.keystroke.key, modifiers.shift, window, cx) {
                        cx.stop_propagation();
                    }
                })),
        )
        .when(!label.is_empty(), |row| {
            row.child(
                div()
                    .id("pdf-find-count")
                    .flex_none()
                    .px(px(2.))
                    .text_size(px(12.))
                    .font_family("Geist Mono")
                    .text_color(palette.faint)
                    .child(label),
            )
        })
        .child(step(
            "pdf-find-previous",
            Lucide::ChevronUp,
            "Previous match",
            PREVIOUS_KEYS,
            -1,
        ))
        .child(step("pdf-find-next", Lucide::ChevronDown, "Next match", NEXT_KEYS, 1))
        .child(
            crate::icon_button_when("pdf-find-list", Lucide::List, count > 0, palette)
                .when(find.list && count > 0, |button| button.bg(palette.menu_hover))
                .tip_icon("All matches")
                .when(count > 0, |button| {
                    button.on_click(cx.listener(|this, _, _, cx| this.toggle_find_list(cx)))
                }),
        )
        .child(
            icon_button("pdf-find-close", Lucide::X, palette)
                .tip_icon_keys("Close", "escape")
                .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
        );
    let note = find.find.no_text().then(|| {
        div()
            .h(px(NOTE))
            .flex()
            .items_center()
            .px(px(12.))
            .text_size(px(12.))
            .text_color(palette.faint)
            .child("This PDF has no searchable text")
    });
    let list = (find.list && count > 0).then(|| results(pdf, wide, high, palette, cx));
    Some(
        v_flex()
            .id("pdf-find")
            .debug_selector(|| "pdf-find".into())
            .key_context("PdfFind")
            .absolute()
            .top(px(TOP))
            .right(px(EDGE))
            .w(px(wide))
            .occlude()
            .rounded(px(10.))
            .floating_ground(10., palette.menu, true, &palette)
            .border_1()
            .border_color(palette.border)
            .overflow_hidden()
            .child(row)
            .children(note)
            .children(list)
            .into_any_element(),
    )
}

/// The list of matches, `wide` wide in a view `high` tall: each match's printed page and a line of the words around
/// it, the match in bold; the one shown marked, the one the arrow keys chose lit. Only the rows in view are built.
fn results(pdf: &PdfPages, wide: f32, high: f32, palette: Palette, cx: &mut Context<FileView>) -> AnyElement {
    let find = &pdf.find;
    let Some(matches) = find.find.matches() else {
        return Empty.into_any_element();
    };
    let (hits, names) = (matches.shared(), find.names.clone());
    let (current, chosen) = (matches.current(), find.chosen);
    // About 6.5 px a character at 12 px: the words before the match take a third of what is left of the row.
    let room = ((wide - 64.) / 6.5).max(12.) as usize;
    let strong = HighlightStyle {
        color: Some(palette.foreground),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let tall = list_height(hits.len(), high);
    let list = uniform_list(
        "pdf-find-results",
        hits.len(),
        cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
            range
                .filter_map(|ix| Some((ix, hits.get(ix)?)))
                .map(|(ix, hit)| {
                    let before = room.saturating_sub(hit.found.chars().count()) / 3;
                    let (line, at) = hit.snippet(before.clamp(6, super::super::pdf_find::CONTEXT));
                    let marked = current == Some(ix);
                    h_flex()
                        .id(("pdf-find-row", ix))
                        .w_full()
                        .h(px(ROW))
                        .px(px(10.))
                        .gap(px(8.))
                        .text_size(px(12.))
                        .text_color(palette.secondary)
                        .cursor_pointer()
                        .when(marked, |row| row.bg(palette.selected))
                        .when(!marked && chosen == Some(ix), |row| row.bg(palette.hover))
                        .when(!marked, |row| row.hover(|style| style.bg(palette.hover)))
                        .on_click(cx.listener(move |this, _, _, cx| this.go_to_found(ix, cx)))
                        .child(
                            div()
                                .flex_none()
                                .min_w(px(24.))
                                .text_size(px(11.))
                                .text_color(palette.faint)
                                .child(names.get(hit.page).cloned().unwrap_or_default()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .truncate()
                                .child(StyledText::new(line).with_highlights([(at, strong)])),
                        )
                })
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(&find.scroll)
    .py(px(4.))
    .h(px(tall));
    div()
        .border_t_1()
        .border_color(palette.border)
        .child(list)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn at_380_by_600_the_list_is_at_most_a_third_of_the_view() {
        let tall = list_height(40, 600.);
        assert!(tall <= 600. / 3., "{tall}");
        assert!(list_rows(40, 600.) < ROWS);
    }

    #[test]
    fn a_tall_pane_keeps_eight_rows() {
        assert_eq!(list_rows(40, 1000.), ROWS);
        assert_eq!(list_height(40, 1000.), ROWS as f32 * ROW + LIST_PAD);
        assert!(list_height(40, 1000.) <= 1000. / 3.);
    }

    #[test]
    fn a_short_pane_keeps_two_rows_and_few_matches_take_only_their_rows() {
        assert_eq!(list_rows(40, 200.), LEAST_ROWS);
        assert_eq!(list_rows(1, 1000.), 1);
        assert_eq!(list_rows(0, 1000.), 0);
    }

    #[test]
    fn the_list_height_is_whole_rows_so_a_scrolled_to_row_shows_in_full() {
        for high in [300., 450., 600., 777., 1200.] {
            let rows = (list_height(40, high) - LIST_PAD) / ROW;
            assert_eq!(rows, rows.floor());
        }
    }

    #[test]
    fn the_current_result_is_scrolled_to_while_stepping_through_the_list() {
        let scroll = UniformListScrollHandle::new();
        for row in [0, 1, 5, 6, 39, 0] {
            show_row(&scroll, row);
            let wanted = scroll.0.borrow().deferred_scroll_to_item.as_ref().map(|r| r.item_index);
            assert_eq!(wanted, Some(row));
        }
    }
}
