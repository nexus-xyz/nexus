//! The PDF reader's contents sidebar: the outline (`pdf_outline.rs`) as rows on the left of the pages, indented by
//! depth, each with its printed page on the right, and a triangle that folds an entry's children. The section being
//! read is marked, and kept in view as the pages scroll. A click on a row jumps there as a link does, so Back returns.
//! The filter at its top keeps the entries whose title holds what is typed, and their parents; while it has focus ↑
//! and ↓ move through the rows, Enter jumps and Escape clears it. Only the rows in view are built, so a long outline
//! scrolls as a short one. In a narrow pane the sidebar lies over the pages and closes after a jump. Whether it is
//! open, and its width, are kept with the PDF's reading state (`pdf_reading.rs`). A PDF without an outline has no
//! sidebar.

use std::rc::Rc;

use gpui_kit::base::ResizeHandleState;
use gpui_kit::component::resizable::{HandleEdge, resize_handle};

use super::super::pdf_outline::{Outline, Row};
use super::super::pdf_reading::Sidebar;
use super::pdf_notes_list::{self, NotesList, Tab};
use super::*;

/// Narrower than this, the sidebar lies over the pages instead of pushing them aside.
pub(super) const NARROW: f32 = 560.;
/// A row's height and each level's indent, as the Files tree's.
const ROW: f32 = 26.;
const INDENT: f32 = 14.;
/// What a sidebar over the pages leaves of them, at its widest.
const OVERLAY_ROOM: f32 = 48.;

/// The keys that open and close the contents: ⌥⌘3, macOS Preview's Table of Contents; elsewhere Ctrl+Shift+3, since
/// Ctrl+Alt+3 picks a Workbench tool there.
pub const CONTENTS_KEYS: &str = if cfg!(target_os = "macos") {
    "alt-cmd-3"
} else {
    "ctrl-shift-3"
};

/// The contents of one PDF as the sidebar shows them.
pub(super) struct Contents {
    pub(super) outline: Arc<Outline>,
    pub(super) sidebar: Sidebar,
    /// The tab the sidebar shows, and the Notes tab's list (`pdf_notes_list.rs`).
    pub(super) tab: Tab,
    pub(super) list: NotesList,
    /// Whether each entry shows its children.
    open: Vec<bool>,
    query: String,
    pub(super) filter: Option<(Entity<InputState>, Subscription)>,
    pub(super) rows: Arc<Vec<Row>>,
    /// The row the arrow keys are on.
    pub(super) chosen: Option<usize>,
    scroll: UniformListScrollHandle,
    /// The current entry last brought into view: a new one is brought into view once.
    kept: Option<usize>,
}

impl Default for Contents {
    fn default() -> Self {
        Self {
            outline: Arc::default(),
            sidebar: Sidebar::default(),
            tab: Tab::default(),
            list: NotesList::default(),
            open: Vec::new(),
            query: String::new(),
            filter: None,
            rows: Arc::default(),
            chosen: None,
            scroll: UniformListScrollHandle::new(),
            kept: None,
        }
    }
}

impl Contents {
    pub(super) fn set_outline(&mut self, outline: Outline) {
        self.open = outline.entries().iter().map(|entry| entry.open).collect();
        self.outline = Arc::new(outline);
        self.refresh();
    }

    /// Whether the sidebar shows: open, on a PDF with an outline or on its Notes tab.
    pub(super) fn shows(&self) -> bool {
        self.sidebar.open && (!self.outline.is_empty() || self.tab == Tab::Notes)
    }

    /// Whether it lies over the pages in a pane `pane` wide, instead of beside them.
    pub(super) fn overlays(&self, pane: f32) -> bool {
        pane < NARROW
    }

    /// Its width in a pane `pane` wide: beside the pages at most half the pane, over them all but a strip.
    pub(super) fn width(&self, pane: f32) -> f32 {
        let room = if self.overlays(pane) {
            pane - OVERLAY_ROOM
        } else {
            pane / 2.
        };
        self.sidebar.width.min(room).max(0.)
    }

    /// The width it takes from the pages: none when it is closed or lies over them.
    pub(super) fn pushes(&self, pane: f32) -> f32 {
        if self.shows() && !self.overlays(pane) {
            self.width(pane)
        } else {
            0.
        }
    }

    pub(super) fn filtering(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn refresh(&mut self) {
        self.rows = Arc::new(self.outline.rows(&self.open, &self.query));
        self.chosen = (self.filtering() && !self.rows.is_empty()).then_some(0);
    }

    /// Keep the entries whose title holds `query`: the arrow keys start on the first match.
    pub(super) fn filter_by(&mut self, query: &str) {
        if self.query == query {
            return;
        }
        self.query = query.to_owned();
        self.refresh();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    /// Fold entry `entry`'s children away, or show them. A filter shows every match, folded or not.
    pub(super) fn fold(&mut self, entry: usize) {
        if self.filtering() {
            return;
        }
        if let Some(open) = self.open.get_mut(entry) {
            *open = !*open;
            let chosen = self.chosen.and_then(|row| self.rows.get(row)).map(|row| row.entry);
            self.refresh();
            self.chosen = chosen.and_then(|entry| self.outline.row_of(&self.rows, entry));
        }
    }

    /// Unfold the parents of entry `entry`, so that its own row shows.
    fn reveal(&mut self, entry: usize) {
        let parents = self
            .outline
            .entries()
            .iter()
            .take(entry)
            .map(|parent| parent.end > entry);
        for (open, parent) in self.open.iter_mut().zip(parents) {
            *open |= parent;
        }
        self.refresh();
    }

    /// Move the arrow keys' row by `by`, within the rows, and bring it into view.
    pub(super) fn step(&mut self, by: isize) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        let row = match self.chosen {
            None if by < 0 => last,
            None => 0,
            Some(row) => row.saturating_add_signed(by).min(last),
        };
        self.chosen = Some(row);
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
    }

    /// The entry the arrow keys are on.
    pub(super) fn chosen_entry(&self) -> Option<usize> {
        Some(self.rows.get(self.chosen?)?.entry)
    }

    /// The row marking the section read at `at`: its own, or its folded parent's.
    pub(super) fn current_row(&self, at: super::super::pdf_layout::Spot) -> Option<usize> {
        let entry = self.outline.current(at)?;
        self.outline.row_of(&self.rows, entry)
    }

    /// Bring the section read at `at` into view when it changes; the first one since the sidebar opened, unfolded.
    fn keep_current(&mut self, at: super::super::pdf_layout::Spot) {
        let current = self.outline.current(at);
        if current == self.kept {
            return;
        }
        if let Some(entry) = current.filter(|_| self.kept.is_none() && !self.filtering()) {
            self.reveal(entry);
        }
        self.kept = current;
        if let Some(row) = current.and_then(|entry| self.outline.row_of(&self.rows, entry)) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
    }
}

/// The sidebar's edge being dragged.
#[derive(Clone)]
pub(super) struct ResizeContents;

impl Render for ResizeContents {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl FileView {
    pub(super) fn pdf_mut(&mut self) -> Option<&mut PdfPages> {
        match &mut self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => Some(pdf),
            _ => None,
        }
    }

    /// Open the contents, with the section being read unfolded and focus in their filter, or close them (the
    /// toolbar's button, ⌥⌘3). Nothing on a PDF without an outline.
    pub(super) fn toggle_contents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        if pdf.contents.outline.is_empty() {
            return;
        }
        // With the sidebar open on another tab, the keys show the contents instead of closing it.
        if pdf.contents.sidebar.open && pdf.contents.tab != Tab::Contents {
            pdf.contents.tab = Tab::Contents;
            self.contents_filter(window, cx);
            cx.notify();
            return;
        }
        pdf.contents.tab = Tab::Contents;
        pdf.contents.sidebar.open = !pdf.contents.sidebar.open;
        if pdf.contents.sidebar.open {
            let at = pdf.spot(pane - pdf.contents.pushes(pane));
            if let Some(entry) = pdf.contents.outline.current(at) {
                pdf.contents.reveal(entry);
            }
            pdf.contents.kept = None;
            self.contents_filter(window, cx);
        } else {
            self.leave_contents(window, cx);
        }
        cx.notify();
    }

    /// Focus the contents' filter, made the first time.
    fn contents_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let input = match &pdf.contents.filter {
            Some((input, _)) => input.clone(),
            None => {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter contents"));
                let changes = cx.subscribe(&input, |this: &mut FileView, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let query = input.read(cx).value().to_string();
                        if let Some(pdf) = this.pdf_mut() {
                            pdf.contents.filter_by(&query);
                            cx.notify();
                        }
                    }
                });
                pdf.contents.filter = Some((input.clone(), changes));
                input
            }
        };
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Focus leaves the contents for the page, if it was in them.
    fn leave_contents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let inside = pdf
            .contents
            .filter
            .as_ref()
            .is_some_and(|(input, _)| input.read(cx).focus_handle(cx).contains_focused(window, cx));
        if let Some(focus) = pdf.focus.clone().filter(|_| inside) {
            window.focus(&focus, cx);
        }
    }

    pub(super) fn fold_contents(&mut self, entry: usize, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            pdf.contents.fold(entry);
            cx.notify();
        }
    }

    /// Show where entry `entry` goes: a jump, which Back returns from. A sidebar over the pages closes.
    pub(super) fn jump_to_entry(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let Some(to) = pdf.contents.outline.entries().get(entry).and_then(|entry| entry.to) else {
            return;
        };
        let from = pdf.spot(pane - pdf.contents.pushes(pane));
        if from != to {
            pdf.history.jumped(from);
        }
        pdf.show(to);
        if pdf.contents.overlays(pane) {
            pdf.contents.sidebar.open = false;
            self.leave_contents(window, cx);
        }
        cx.notify();
    }

    /// A key in the contents' filter: ↑ and ↓ move through the rows, Enter jumps to the one chosen, Escape clears the
    /// filter (and with none, closes a sidebar over the pages). Answers whether it took the key.
    pub(super) fn contents_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let contents = &mut pdf.contents;
        match key {
            "up" | "down" => contents.step(if key == "up" { -1 } else { 1 }),
            "enter" => {
                if let Some(entry) = contents.chosen_entry() {
                    self.jump_to_entry(entry, window, cx);
                }
            }
            "escape" if contents.filtering() => {
                contents.filter_by("");
                if let Some((input, _)) = &contents.filter {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
            }
            "escape" if contents.overlays(pane) => {
                contents.sidebar.open = false;
                self.leave_contents(window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Before painting: bring the section read into view when it changes, or on the Notes tab keep its list up to date
    /// and bring the note nearest the view into view.
    pub(super) fn keep_contents_current(&mut self) {
        let pane = self.width;
        if let Some(pdf) = self.pdf_mut()
            && pdf.contents.shows()
        {
            let at = pdf.spot(pane - pdf.contents.pushes(pane));
            match pdf.contents.tab {
                Tab::Contents => pdf.contents.keep_current(at),
                Tab::Notes => pdf_notes_list::keep(pdf, at),
            }
        }
    }

    pub(super) fn resize_contents(
        &mut self,
        event: &DragMoveEvent<ResizeContents>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = f32::from(event.bounds.size.width);
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let wanted = f32::from(event.event.position.x - event.bounds.left()).round();
        let width = wanted.clamp(
            Sidebar::NARROWEST,
            Sidebar::WIDEST.min(pane / 2.).max(Sidebar::NARROWEST),
        );
        if pdf.contents.sidebar.width != width {
            pdf.contents.sidebar.width = width;
            cx.notify();
        }
    }
}

/// The pages, with the contents beside them, or over them in a narrow pane, and the toolbar across the top of both,
/// over everything (`pdf_toolbar.rs`). `measure` takes the pane's width.
pub(super) fn beside_pages(
    pdf: &PdfPages,
    measure: impl IntoElement,
    pages: AnyElement,
    toolbar: AnyElement,
    pane: f32,
    palette: Palette,
    cx: &mut Context<FileView>,
) -> AnyElement {
    let side = sidebar(pdf, pane, palette, cx);
    let (beside, over) = if pdf.contents.overlays(pane) {
        (None, side)
    } else {
        (side, None)
    };
    div()
        .relative()
        .flex()
        .flex_row()
        .flex_1()
        .min_h(px(0.))
        .on_action(cx.listener(|this, _: &TogglePdfContents, window, cx| this.toggle_contents(window, cx)))
        .on_action(cx.listener(|this, _: &TogglePdfNotes, window, cx| this.toggle_notes(window, cx)))
        .on_drag_move(cx.listener(FileView::resize_contents))
        .child(measure)
        .children(beside)
        .child(pages)
        .children(over)
        .child(toolbar)
        .into_any_element()
}

/// The toolbar's Contents button, on a PDF with an outline.
pub(super) fn contents_button(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Option<Stateful<Div>> {
    (!pdf.contents.outline.is_empty()).then(|| {
        icon_button("pdf-contents-toggle", Lucide::PanelLeft, palette)
            .when(pdf.contents.shows(), |button| button.bg(palette.menu_hover))
            .tip_icon_keys("Contents", CONTENTS_KEYS)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_contents(window, cx)))
    })
}

/// The sidebar in a pane `pane` wide, when it shows: beside the pages, or over them in a narrow pane.
pub(super) fn sidebar(pdf: &PdfPages, pane: f32, palette: Palette, cx: &mut Context<FileView>) -> Option<AnyElement> {
    let contents = &pdf.contents;
    if !contents.shows() {
        return None;
    }
    let overlay = contents.overlays(pane);
    let tabs = pdf_notes_list::tab_strip(pdf, palette, cx);
    let body = match contents.tab {
        Tab::Contents => contents_body(pdf, pane, palette, cx),
        Tab::Notes => pdf_notes_list::body(pdf, pane, palette, cx),
    };
    Some(
        v_flex()
            .id("pdf-contents")
            .debug_selector(|| "pdf-contents".into())
            .key_context("PdfContents")
            .relative()
            .flex_none()
            .w(px(contents.width(pane)))
            .h_full()
            .min_h(px(0.))
            // The toolbar lies across its top.
            .pt(px(super::pdf_toolbar::TOOLBAR))
            .border_r_1()
            .border_color(palette.border)
            // Beside the pages it covers the pane as a strip does; over them it floats, as a menu does, so the page
            // under it blurs instead of reading through.
            .when(!overlay, |side| side.bg(crate::frost::cover(&palette)))
            .when(overlay, |side| {
                side.absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .occlude()
                    .floating_ground(0., palette.menu, true, &palette)
            })
            .child(tabs)
            .children(body)
            .when(!overlay, |side| {
                side.child(
                    resize_handle("pdf-contents-resize", Axis::Horizontal)
                        .inside(HandleEdge::Trailing)
                        .with_appearance(Rc::new(|handle, _, _| {
                            (handle.state() == ResizeHandleState::Idle).then(|| Empty.into_any_element())
                        }))
                        .on_drag(ResizeContents, |_, _, _, cx| cx.new(|_| ResizeContents)),
                )
            })
            .into_any_element(),
    )
}

/// The Contents tab: the filter, then the outline's rows or a note that none match.
fn contents_body(pdf: &PdfPages, pane: f32, palette: Palette, cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let contents = &pdf.contents;
    let current = contents.current_row(pdf.spot(pane - contents.pushes(pane)));
    let (outline, rows, chosen, filtering) = (
        contents.outline.clone(),
        contents.rows.clone(),
        contents.chosen,
        contents.filtering(),
    );
    let names: Vec<Option<String>> = rows
        .iter()
        .map(|row| {
            let to = outline.entries()[row.entry].to?;
            Some(pdf.page_name(to.page))
        })
        .collect();
    let strong = HighlightStyle {
        color: Some(palette.foreground),
        font_weight: Some(FontWeight::SEMIBOLD),
        ..Default::default()
    };
    let list = uniform_list(
        "pdf-contents-rows",
        rows.len(),
        cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
            range
                .filter_map(|ix| Some((ix, rows.get(ix)?.clone())))
                .map(|(ix, row)| {
                    let entry = &outline.entries()[row.entry];
                    let at = row.entry;
                    let marked = current == Some(ix);
                    let title =
                        StyledText::new(entry.title.clone()).with_highlights(row.hit.clone().map(|hit| (hit, strong)));
                    let fold = div()
                        .id(("pdf-contents-fold", ix))
                        .flex_none()
                        .size(px(14.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when_some(row.open, |slot, open| {
                            slot.child(
                                gpui_kit::component::Icon::new(if open {
                                    Lucide::ChevronDown
                                } else {
                                    Lucide::ChevronRight
                                })
                                .size(px(12.))
                                .text_color(palette.faint),
                            )
                            .when(!filtering, |slot| {
                                slot.cursor_pointer()
                                    .aria_label(if open { "Fold" } else { "Unfold" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.fold_contents(at, cx);
                                    }))
                            })
                        });
                    h_flex()
                        .id(("pdf-contents-row", ix))
                        .w_full()
                        .h(px(ROW))
                        .pl(px(8. + INDENT * entry.depth as f32))
                        .pr(px(10.))
                        .gap(px(4.))
                        .text_size(px(13.))
                        .text_color(palette.foreground)
                        .when(marked, |row| row.bg(palette.selected))
                        .when(!marked && chosen == Some(ix), |row| row.bg(palette.hover))
                        .when(!marked, |row| row.hover(|style| style.bg(palette.hover)))
                        .when(entry.to.is_some(), |row| {
                            row.cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| this.jump_to_entry(at, window, cx)))
                        })
                        .child(fold)
                        .child(div().flex_1().min_w(px(0.)).truncate().child(title))
                        .when_some(names.get(ix).cloned().flatten(), |row, name| {
                            row.child(
                                div()
                                    .flex_none()
                                    .text_size(px(11.))
                                    .text_color(palette.faint)
                                    .child(name),
                            )
                        })
                })
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(&contents.scroll)
    .flex_1()
    .min_h(px(0.))
    .py(px(4.));
    let field = contents.filter.as_ref().map(|(input, _)| {
        h_flex()
            .flex_none()
            .mx(px(8.))
            .mt(px(8.))
            .mb(px(4.))
            .h(px(30.))
            .px(px(8.))
            .gap(px(6.))
            .rounded(px(crate::tokens::radius::CONTROL))
            .bg(super::super::field_fill(palette))
            .text_size(px(13.))
            .child(
                gpui_kit::component::Icon::new(Lucide::Search)
                    .size(px(14.))
                    .text_color(palette.faint),
            )
            .child(div().flex_1().min_w(px(0.)).child(Input::new(input).appearance(false)))
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let plain = !event.keystroke.modifiers.modified();
                if plain && this.contents_key(&event.keystroke.key, window, cx) {
                    cx.stop_propagation();
                }
            }))
    });
    let empty = filtering && contents.rows.is_empty();
    let rows = if empty {
        div()
            .px(px(12.))
            .py(px(8.))
            .text_size(px(12.))
            .text_color(palette.faint)
            .child("No matching sections")
            .into_any_element()
    } else {
        list.into_any_element()
    };
    field
        .into_iter()
        .map(IntoElement::into_any_element)
        .chain([rows])
        .collect()
}
