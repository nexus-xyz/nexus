//! The PDF reader's Notes list: a second tab of the contents sidebar (`pdf_contents.rs`), beside Contents, with every
//! highlight and note of the PDF in page order under its chapter's heading, loose notes on the desk last. Each row has
//! the colour of its note, its words (or the passage it marks, in quotes), and its printed page. A click, or Enter on a
//! row, jumps to the note as a link does, so Back returns (`PdfPages::history`). The row of the note nearest the view is
//! marked, and kept in view as the pages scroll. The five colour swatches under the filter keep the notes of the
//! colours turned on, and the filter keeps those whose words or passage hold what is typed. Export, in the tab's header,
//! copies the list as Markdown or saves it (`pdf_notes_export.rs`).
//!
//! The rows and the filter are those of the contents: ↑ and ↓ move through the rows from the filter, Enter jumps, Escape
//! clears the filter. Each row also takes focus itself, a list item for a screen reader, so ↑, ↓ and Enter work from it
//! too. Only the rows in view are built.

use std::collections::HashMap;

use super::super::pdf_layout::Spot;
use super::super::pdf_notes::{Hue, Kind, Note, NoteId, Notes, PagePoint};
use super::super::pdf_notes_export::{self as export, Chapter, Source};
use super::*;
use crate::ui::menu::{MenuTrigger as _, menu_box, menu_item_hover};

/// The keys that open the Notes tab: ⌥⌘4, beside the contents' ⌥⌘3; elsewhere Ctrl+Shift+4.
pub const NOTES_KEYS: &str = if cfg!(target_os = "macos") {
    "alt-cmd-4"
} else {
    "ctrl-shift-4"
};

/// A row's height, a group heading's too: the list's rows are all one height.
const ROW: f32 = 30.;
/// PROVISIONAL: whether an export holds only the notes the list shows with its filters on, rather than every note.
const EXPORT_LISTED: bool = true;

/// What the sidebar shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Contents,
    Notes,
}

/// A note's row: its colour, its words on one line, and where it is.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub(super) id: NoteId,
    pub(super) hue: Hue,
    pub(super) text: String,
    /// The text is the passage a highlight marks: it shows in quotes.
    pub(super) quoted: bool,
    /// Its place on its page; none for a note on the desk.
    pub(super) point: Option<PagePoint>,
    /// Its page as printed ("56"), when it has a page.
    pub(super) name: Option<String>,
    /// What a screen reader says of the row.
    pub(super) label: String,
}

/// One line of the list: a group's heading, or a note.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Item {
    Heading { title: String, count: usize },
    Note(Row),
}

/// What the list keeps: the notes of the colours turned on (all, with none on), whose words or passage hold the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Filter {
    pub(super) text: String,
    pub(super) hues: Vec<Hue>,
}

impl Filter {
    pub(super) fn keeps(&self, note: &Note) -> bool {
        if !self.hues.is_empty() && !self.hues.contains(&note.hue) {
            return false;
        }
        let wanted = self.text.trim().to_lowercase();
        if wanted.is_empty() {
            return true;
        }
        let said = export::words(note);
        [said.quote, said.words]
            .into_iter()
            .flatten()
            .any(|text| text.to_lowercase().contains(&wanted))
    }

    pub(super) fn toggle(&mut self, hue: Hue) {
        match self.hues.iter().position(|on| *on == hue) {
            Some(at) => {
                self.hues.remove(at);
            }
            None => self.hues.push(hue),
        }
    }
}

/// The notes the filter keeps, in page order, the desk's last.
pub(super) fn listed<'a>(notes: &'a Notes, filter: &Filter) -> Vec<&'a Note> {
    notes
        .in_page_order()
        .into_iter()
        .filter(|note| filter.keeps(note))
        .collect()
}

fn row_of(note: &Note, name: &dyn Fn(usize) -> String) -> Row {
    let said = export::words(note);
    let (text, quoted) = match (said.words, said.quote) {
        (Some(words), _) => (words, false),
        (None, Some(quote)) => (quote, true),
        _ if said.drawing => ("(drawing)", false),
        _ => ("(empty note)", false),
    };
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let page = note.page().filter(|_| !matches!(note.kind, Kind::Desk { .. }));
    let name = page.map(name);
    let what = match &note.kind {
        Kind::Desk { .. } => "Note on the desk",
        Kind::Ink { .. } => "Drawing",
        _ if note.is_highlight() => "Highlight",
        _ => "Note",
    };
    let label = match &name {
        Some(name) => format!("{what}, page {name}: {text}"),
        None => format!("{what}: {text}"),
    };
    Row {
        id: note.id.clone(),
        hue: note.hue,
        text,
        quoted,
        point: note.point().filter(|_| page.is_some()),
        name,
        label,
    }
}

/// The list: each chapter's heading and its notes, the desk's last. `name` gives a page's printed label.
pub(super) fn items(notes: &Notes, chapters: &[Chapter], filter: &Filter, name: &dyn Fn(usize) -> String) -> Vec<Item> {
    let listed = listed(notes, filter);
    let mut items = Vec::new();
    for group in export::group(&listed, chapters) {
        items.push(Item::Heading {
            title: group.title,
            count: group.notes.len(),
        });
        items.extend(group.notes.into_iter().map(|note| Item::Note(row_of(note, name))));
    }
    items
}

/// The note row nearest `at` on the pages, by how many pages away its place is; the first of two as near. `height`
/// gives a page's height in points, for a note's place on it (without it a note is at its page's top). None without a
/// note on a page.
pub(super) fn nearest(items: &[Item], at: Spot, height: &dyn Fn(usize) -> Option<f32>) -> Option<usize> {
    let read = at.page as f32 + at.down;
    items
        .iter()
        .enumerate()
        .filter_map(|(ix, item)| match item {
            Item::Note(row) => Some((ix, row.point?)),
            Item::Heading { .. } => None,
        })
        .map(|(ix, point)| {
            let down = height(point.page)
                .filter(|height| *height > 0.)
                .map_or(0., |height| (point.y / height).clamp(0., 1.));
            (ix, (point.page as f32 + down - read).abs())
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(ix, _)| ix)
}

/// What a list was built from, so it is built again only when one of these changes: the notes' revision, the outline's
/// entries, the page count (the printed labels come with the document) and the filter.
type Stamp = (u64, usize, Option<usize>, Filter);

/// The Notes tab's state for one PDF.
pub(super) struct NotesList {
    pub(super) filter: Option<(Entity<InputState>, Subscription)>,
    pub(super) by: Filter,
    pub(super) items: Arc<Vec<Item>>,
    /// The row the arrow keys are on.
    pub(super) chosen: Option<usize>,
    /// The row of the note nearest the view.
    pub(super) current: Option<usize>,
    /// Whether the Export menu is open.
    pub(super) menu: bool,
    scroll: UniformListScrollHandle,
    /// Each row's focus, made as the row first shows.
    focus: HashMap<NoteId, FocusHandle>,
    stamp: Option<Stamp>,
    /// The current note last brought into view: a new one is brought into view once.
    kept: Option<NoteId>,
}

impl Default for NotesList {
    fn default() -> Self {
        Self {
            filter: None,
            by: Filter::default(),
            items: Arc::default(),
            chosen: None,
            current: None,
            menu: false,
            scroll: UniformListScrollHandle::new(),
            focus: HashMap::new(),
            stamp: None,
            kept: None,
        }
    }
}

impl NotesList {
    pub(super) fn filtering(&self) -> bool {
        !self.by.text.trim().is_empty()
    }

    /// Keep the notes holding `text`: the arrow keys start on the first row.
    pub(super) fn filter_by(&mut self, text: &str) {
        if self.by.text != text {
            self.by.text = text.to_owned();
        }
    }

    fn note_rows(&self) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches!(item, Item::Note(_)))
            .map(|(ix, _)| ix)
            .collect()
    }

    pub(super) fn id_at(&self, ix: usize) -> Option<NoteId> {
        match self.items.get(ix)? {
            Item::Note(row) => Some(row.id.clone()),
            Item::Heading { .. } => None,
        }
    }

    pub(super) fn chosen_id(&self) -> Option<NoteId> {
        self.id_at(self.chosen?)
    }

    /// Move the arrow keys' row by `by` notes, headings passed over, and bring it into view.
    pub(super) fn step(&mut self, by: isize) -> Option<usize> {
        let rows = self.note_rows();
        let last = rows.len().checked_sub(1)?;
        let at = self
            .chosen
            .and_then(|chosen| rows.iter().position(|row| *row == chosen));
        let to = match at {
            None if by < 0 => last,
            None => 0,
            Some(at) => at.saturating_add_signed(by).min(last),
        };
        self.chosen = Some(rows[to]);
        self.scroll.scroll_to_item(rows[to], ScrollStrategy::Nearest);
        self.chosen
    }

    /// Whether a row has focus.
    fn row_focused(&self, window: &Window) -> bool {
        self.focus.values().any(|focus| focus.is_focused(window))
    }

    /// The count of notes listed, headings left out.
    pub(super) fn count(&self) -> usize {
        self.items.iter().filter(|item| matches!(item, Item::Note(_))).count()
    }
}

/// Before painting, with the notes loaded: build the list again if what it holds changed, and mark and bring into view
/// the note nearest the view `at`.
pub(super) fn keep(pdf: &mut PdfPages, at: Spot) {
    let Some(notes) = pdf.notes.notes.as_ref() else {
        return;
    };
    let by = pdf.contents.list.by.clone();
    let stamp: Stamp = (notes.revision(), pdf.contents.outline.entries().len(), pdf.pages, by);
    if pdf.contents.list.stamp.as_ref() != Some(&stamp) {
        let chapters = export::chapters(pdf.contents.outline.entries());
        let items = items(notes, &chapters, &stamp.3, &|page| pdf.page_name(page));
        let list = &mut pdf.contents.list;
        let filter_changed = list.stamp.as_ref().is_none_or(|before| before.3 != stamp.3);
        let chosen = list.chosen_id();
        list.items = Arc::new(items);
        list.chosen = if list.filtering() {
            list.note_rows().first().copied()
        } else {
            chosen.and_then(|id| {
                list.items
                    .iter()
                    .position(|item| matches!(item, Item::Note(row) if row.id == id))
            })
        };
        let present: Vec<NoteId> = list
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Note(row) => Some(row.id.clone()),
                Item::Heading { .. } => None,
            })
            .collect();
        list.focus.retain(|id, _| present.contains(id));
        list.stamp = Some(stamp);
        if filter_changed {
            list.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }
    let current = nearest(&pdf.contents.list.items, at, &|page| {
        pdf.canvas.as_ref().and_then(|canvas| canvas.page_height(page))
    });
    let list = &mut pdf.contents.list;
    list.current = current;
    let id = current.and_then(|ix| list.id_at(ix));
    if id != list.kept {
        if let Some(ix) = current {
            list.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        list.kept = id;
    }
}

/// The Markdown of the notes the list holds (or all of them, `EXPORT_LISTED`), or none when there are none.
pub(super) fn export_text(pdf: &PdfPages) -> Option<String> {
    let notes = pdf.notes.notes.as_ref()?;
    let all = Filter::default();
    let by = if EXPORT_LISTED { &pdf.contents.list.by } else { &all };
    let listed = listed(notes, by);
    if listed.is_empty() {
        return None;
    }
    let chapters = export::chapters(pdf.contents.outline.entries());
    let groups = export::group(&listed, &chapters);
    let printed = |page: usize| pdf.labels.printed(page).map(str::to_owned);
    let source = Source {
        info: &pdf.info,
        path: &pdf.path,
        printed: &printed,
    };
    Some(export::markdown(&groups, &source))
}

impl FileView {
    /// Open the Notes tab, with focus in its filter, or close the sidebar when it shows the notes already (⌥⌘4).
    pub(super) fn toggle_notes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let contents = &mut pdf.contents;
        if contents.sidebar.open && contents.tab == Tab::Notes {
            contents.sidebar.open = false;
            self.leave_notes_list(window, cx);
        } else {
            contents.sidebar.open = true;
            contents.tab = Tab::Notes;
            self.notes_filter(window, cx);
        }
        cx.notify();
    }

    /// A tab of the strip pressed.
    fn show_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        if pdf.contents.sidebar.open && pdf.contents.tab == tab {
            return;
        }
        match tab {
            Tab::Contents => self.toggle_contents(window, cx),
            Tab::Notes => self.toggle_notes(window, cx),
        }
    }

    /// Focus the Notes tab's filter, made the first time.
    fn notes_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let input = match &pdf.contents.list.filter {
            Some((input, _)) => input.clone(),
            None => {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter notes"));
                let changes = cx.subscribe(&input, |this: &mut FileView, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        let text = input.read(cx).value().to_string();
                        if let Some(pdf) = this.pdf_mut() {
                            pdf.contents.list.filter_by(&text);
                            cx.notify();
                        }
                    }
                });
                pdf.contents.list.filter = Some((input.clone(), changes));
                input
            }
        };
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Focus leaves the Notes tab for the page, if it was in it.
    fn leave_notes_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        let list = &pdf.contents.list;
        let inside = list
            .filter
            .as_ref()
            .is_some_and(|(input, _)| input.read(cx).focus_handle(cx).contains_focused(window, cx))
            || list.row_focused(window);
        if let Some(focus) = pdf.focus.clone().filter(|_| inside) {
            window.focus(&focus, cx);
        }
    }

    /// Show where note `id` is: a jump, which Back returns from. A sidebar over the pages closes. A note on the desk
    /// has no page to go to.
    pub(super) fn jump_to_note(&mut self, id: &NoteId, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        if let Some(ix) = pdf
            .contents
            .list
            .items
            .iter()
            .position(|item| matches!(item, Item::Note(row) if &row.id == id))
        {
            pdf.contents.list.chosen = Some(ix);
        }
        let Some(point) = pdf
            .notes
            .notes
            .as_ref()
            .and_then(|notes| notes.get(id))
            .filter(|note| !matches!(note.kind, Kind::Desk { .. }))
            .and_then(Note::point)
        else {
            cx.notify();
            return;
        };
        let height = pdf
            .canvas
            .as_ref()
            .and_then(|canvas| canvas.page_height(point.page))
            .unwrap_or(0.);
        let to = point.spot(height);
        let from = pdf.spot(pane - pdf.contents.pushes(pane));
        if from != to {
            pdf.history.jumped(from);
        }
        pdf.show(to);
        if pdf.contents.overlays(pane) {
            pdf.contents.sidebar.open = false;
            self.leave_notes_list(window, cx);
        }
        cx.notify();
    }

    /// A key in the Notes tab's filter or on one of its rows: ↑ and ↓ move through the rows, Enter (and Space, on a row)
    /// jumps to the one chosen, Escape closes the Export menu, else clears the filter, else closes a sidebar over the
    /// pages. Answers whether it took the key.
    pub(super) fn notes_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let overlays = pdf.contents.overlays(pane);
        let list = &mut pdf.contents.list;
        let on_row = list.row_focused(window);
        match key {
            "up" | "down" => {
                let to = list.step(if key == "up" { -1 } else { 1 });
                // From a row the focus follows the arrow; from the filter it stays there.
                if on_row && let Some(handle) = to.and_then(|ix| list.id_at(ix)).and_then(|id| list.focus.get(&id)) {
                    window.focus(handle, cx);
                }
            }
            "enter" => {
                if let Some(id) = list.chosen_id() {
                    self.jump_to_note(&id, window, cx);
                }
            }
            " " | "space" if on_row => {
                if let Some(id) = list.chosen_id() {
                    self.jump_to_note(&id, window, cx);
                }
            }
            "escape" if list.menu => list.menu = false,
            "escape" if list.filtering() => {
                list.filter_by("");
                if let Some((input, _)) = &list.filter {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
            }
            "escape" if overlays => {
                pdf.contents.sidebar.open = false;
                self.leave_notes_list(window, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    fn toggle_hue_filter(&mut self, hue: Hue, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut() {
            pdf.contents.list.by.toggle(hue);
            cx.notify();
        }
    }

    fn notes_menu_open(&self) -> bool {
        matches!(&self.state, State::Ready { body: Body::Pdf(pdf), .. } if pdf.contents.list.menu)
    }

    fn set_notes_menu(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Some(pdf) = self.pdf_mut().filter(|pdf| pdf.contents.list.menu != open) {
            pdf.contents.list.menu = open;
            cx.notify();
        }
    }

    /// The row's focus, made the first time it shows.
    fn note_focus(&mut self, id: &NoteId, cx: &mut Context<Self>) -> Option<FocusHandle> {
        let list = &mut self.pdf_mut()?.contents.list;
        Some(
            list.focus
                .entry(id.clone())
                .or_insert_with(|| cx.focus_handle())
                .clone(),
        )
    }

    /// Put the notes on the clipboard as Markdown (Export's Copy as Markdown).
    pub(super) fn copy_notes_markdown(&mut self, cx: &mut Context<Self>) {
        self.set_notes_menu(false, cx);
        let text = match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => export_text(pdf),
            _ => None,
        };
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Ask where to save the notes as Markdown, and write the file there off the UI thread (Export's Save as
    /// Markdown…).
    pub(super) fn save_notes_markdown(&mut self, cx: &mut Context<Self>) {
        self.set_notes_menu(false, cx);
        let (text, folder, name) = match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => {
                let Some(text) = export_text(pdf) else {
                    return;
                };
                let path = std::path::Path::new(&pdf.path);
                let folder = path
                    .parent()
                    .filter(|folder| folder.has_root())
                    .map(std::path::Path::to_path_buf)
                    .or_else(dirs::home_dir)
                    .unwrap_or_default();
                let title = super::super::pdf_citation::title(&pdf.info, &pdf.path);
                let name = format!("{title} notes.md").replace(['/', '\\', ':'], "-");
                (text, folder, name)
            }
            _ => return,
        };
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let write = cx
                .background_executor()
                .spawn(async move { std::fs::write(&path, text) });
            if let Err(error) = write.await {
                log::warn!("the PDF's notes could not be saved: {error}");
            }
        })
        .detach();
    }
}

/// Whether Escape is the Notes tab's now: from its filter, the Export menu to close, text to clear or a sidebar over the
/// pages to close; from a row, the Export menu or a sidebar over the pages to close (`notes_key` takes them in that
/// order).
pub(super) fn takes_escape(pdf: &PdfPages, pane: f32, window: &Window, cx: &App) -> bool {
    let contents = &pdf.contents;
    if contents.tab != Tab::Notes || !contents.shows() {
        return false;
    }
    let list = &contents.list;
    let in_filter = list
        .filter
        .as_ref()
        .is_some_and(|(input, _)| input.read(cx).focus_handle(cx).contains_focused(window, cx));
    (in_filter && (list.menu || list.filtering() || contents.overlays(pane)))
        || (list.row_focused(window) && (list.menu || contents.overlays(pane)))
}

/// The strip across the sidebar's top: the Contents tab (on a PDF with an outline) and the Notes tab, and on the Notes
/// tab the Export menu's button.
pub(super) fn tab_strip(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> AnyElement {
    let contents = &pdf.contents;
    let tab = |id: &'static str, name: &'static str, which: Tab| {
        let on = contents.tab == which;
        div()
            .id(id)
            .debug_selector(move || id.into())
            .h(px(24.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .text_size(px(12.))
            .text_color(if on { palette.foreground } else { palette.faint })
            .when(on, |tab| tab.bg(palette.selected))
            .when(!on, |tab| tab.cursor_pointer().hover(|style| style.bg(palette.hover)))
            .role(accesskit::Role::Tab)
            .aria_selected(on)
            .aria_label(name)
            .child(name)
            .on_click(cx.listener(move |this, _, window, cx| this.show_tab(which, window, cx)))
    };
    let contents_tab = (!contents.outline.is_empty()).then(|| tab("pdf-tab-contents", "Contents", Tab::Contents));
    let notes_tab = tab("pdf-tab-notes", "Notes", Tab::Notes);
    let notes = contents.tab == Tab::Notes;
    let has_notes = contents.list.count() > 0;
    let open = contents.list.menu;
    let export = notes.then(|| {
        div()
            .relative()
            .flex_none()
            .child(
                div()
                    .id("pdf-notes-export")
                    .debug_selector(|| "pdf-notes-export".into())
                    .h(px(24.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .text_size(px(12.))
                    .text_color(palette.foreground)
                    .when(open, |button| button.bg(palette.menu_hover))
                    .when(has_notes, |button| {
                        button.cursor_pointer().hover(|style| style.bg(palette.hover))
                    })
                    .when(!has_notes, |button| button.opacity(crate::ui::menu::UNAVAILABLE))
                    .role(accesskit::Role::Button)
                    .aria_label("Export notes")
                    .child("Export")
                    .when(has_notes, |button| {
                        button.menu_trigger(open, cx, FileView::notes_menu_open, |this, _, cx| {
                            let open = !this.notes_menu_open();
                            this.set_notes_menu(open, cx)
                        })
                    }),
            )
            .children(crate::motion::presence("pdf-notes-menu", open, cx).map(|phase| export_menu(phase, palette, cx)))
    });
    h_flex()
        .id("pdf-sidebar-tabs")
        .role(accesskit::Role::TabList)
        .aria_label("Sidebar")
        .flex_none()
        .h(px(34.))
        .px(px(8.))
        .pt(px(6.))
        .gap(px(2.))
        .children(contents_tab)
        .child(notes_tab)
        .child(div().flex_1())
        .children(export)
        .into_any_element()
}

/// What a row of the Export menu does.
#[derive(Clone, Copy)]
enum Export {
    CopyMarkdown,
    SaveMarkdown,
    SavePdfCopy,
}

/// The Export menu under its button: copy the notes as Markdown, save them as a file, or save a copy of the PDF with
/// them in it.
fn export_menu(phase: crate::motion::Phase, palette: Palette, cx: &mut Context<FileView>) -> AnyElement {
    let row = |id: &'static str, words: &'static str, export: Export| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .h(px(28.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|style| menu_item_hover(style, palette))
            .role(accesskit::Role::MenuItem)
            .aria_label(words)
            .child(words)
            .on_click(cx.listener(move |this, _, _, cx| match export {
                Export::CopyMarkdown => this.copy_notes_markdown(cx),
                Export::SaveMarkdown => this.save_notes_markdown(cx),
                Export::SavePdfCopy => {
                    this.set_notes_menu(false, cx);
                    this.save_pdf_copy_with_notes(cx);
                }
            }))
    };
    let menu = menu_box("pdf-notes-menu", 190., palette)
        .debug_selector(|| "pdf-notes-menu".into())
        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| this.set_notes_menu(false, cx)))
        .child(row("pdf-notes-copy", "Copy as Markdown", Export::CopyMarkdown))
        .child(row("pdf-notes-save", "Save as Markdown…", Export::SaveMarkdown))
        .child(row(
            "pdf-notes-save-pdf",
            "Save a copy with notes…",
            Export::SavePdfCopy,
        ));
    div()
        .absolute()
        .right_0()
        .top(px(28.))
        .child(
            deferred(
                anchored()
                    .anchor(Anchor::TopRight)
                    .snap_to_window_with_margin(px(8.))
                    .child(phase.menu("pdf-notes-menu", -4., menu)),
            )
            .with_priority(1),
        )
        .into_any_element()
}

/// The Notes tab: the filter, the five colour swatches, then the rows, or a line saying why there are none.
pub(super) fn body(pdf: &PdfPages, _pane: f32, palette: Palette, cx: &mut Context<FileView>) -> Vec<AnyElement> {
    let list = &pdf.contents.list;
    let items = list.items.clone();
    let (current, chosen) = (list.current, list.chosen);
    let field = list.filter.as_ref().map(|(input, _)| {
        h_flex()
            .flex_none()
            .mx(px(8.))
            .mt(px(6.))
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
                if plain && this.notes_key(&event.keystroke.key, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .into_any_element()
    });
    let swatches = h_flex()
        .flex_none()
        .px(px(12.))
        .pb(px(6.))
        .gap(px(6.))
        .children(Hue::ALL.into_iter().enumerate().map(|(n, hue)| {
            let on = list.by.hues.contains(&hue);
            div()
                .id(("pdf-notes-hue", n))
                .debug_selector(move || format!("pdf-notes-hue-{n}"))
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|style| style.bg(palette.hover))
                .when(on, |swatch| swatch.border_1().border_color(palette.foreground))
                .child(
                    div()
                        .size(px(12.))
                        .rounded_full()
                        .bg(super::pdf_passages::hue_colour(hue)),
                )
                .tip_icon(hue.name())
                .role(accesskit::Role::Button)
                .aria_toggled(if on {
                    accesskit::Toggled::True
                } else {
                    accesskit::Toggled::False
                })
                .aria_label(format!("{} notes", hue.name()))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_hue_filter(hue, cx)))
        }))
        .into_any_element();
    let words = if items.is_empty() {
        let filtered = list.by.hues.len() + usize::from(list.filtering()) > 0;
        let said = if pdf.notes.notes.is_none() {
            ""
        } else if filtered {
            "No matching notes"
        } else {
            "No notes yet. Select text and press 1 to 5 to highlight it."
        };
        Some(
            div()
                .px(px(12.))
                .py(px(8.))
                .text_size(px(12.))
                .text_color(palette.faint)
                .child(said)
                .into_any_element(),
        )
    } else {
        None
    };
    let rows = uniform_list(
        "pdf-notes-rows",
        items.len(),
        cx.processor(move |this: &mut FileView, range: std::ops::Range<usize>, _, cx| {
            range
                .filter_map(|ix| Some((ix, items.get(ix)?.clone())))
                .map(|(ix, item)| match item {
                    Item::Heading { title, count } => h_flex()
                        .id(("pdf-notes-heading", ix))
                        .w_full()
                        .h(px(ROW))
                        .px(px(12.))
                        .pt(px(8.))
                        .items_center()
                        .gap(px(6.))
                        .font_family(crate::tokens::CODE_FONT)
                        .text_size(px(10.5))
                        .text_color(palette.faint)
                        .child(div().flex_1().min_w(px(0.)).truncate().child(export::heading(&title)))
                        .child(div().flex_none().child(count.to_string()))
                        .into_any_element(),
                    Item::Note(row) => {
                        let marked = current == Some(ix);
                        let focus = this.note_focus(&row.id, cx);
                        let id = row.id.clone();
                        let text = if row.quoted {
                            format!("“{}”", row.text)
                        } else {
                            row.text.clone()
                        };
                        h_flex()
                            .id(("pdf-notes-row", ix))
                            .debug_selector(move || format!("pdf-notes-row-{ix}"))
                            .when_some(focus, |row, focus| row.track_focus(&focus))
                            .w_full()
                            .h(px(ROW))
                            .px(px(12.))
                            .gap(px(8.))
                            .items_center()
                            .text_size(px(13.))
                            .text_color(palette.foreground)
                            .when(marked, |row| row.bg(palette.selected))
                            .when(!marked && chosen == Some(ix), |row| row.bg(palette.hover))
                            .when(!marked, |row| row.hover(|style| style.bg(palette.hover)))
                            .cursor_pointer()
                            .role(accesskit::Role::ListItem)
                            .aria_label(row.label.clone())
                            .aria_selected(marked)
                            .child(
                                div()
                                    .flex_none()
                                    .size(px(10.))
                                    .rounded_full()
                                    .bg(super::pdf_passages::hue_colour(row.hue)),
                            )
                            .child(div().flex_1().min_w(px(0.)).truncate().child(text))
                            .when_some(row.name.clone(), |line, name| {
                                line.child(
                                    div()
                                        .flex_none()
                                        .text_size(px(11.))
                                        .text_color(palette.faint)
                                        .child(name),
                                )
                            })
                            .on_click(cx.listener(move |this, _, window, cx| this.jump_to_note(&id, window, cx)))
                            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                                let plain = !event.keystroke.modifiers.modified();
                                if plain && this.notes_key(&event.keystroke.key, window, cx) {
                                    cx.stop_propagation();
                                }
                            }))
                            .into_any_element()
                    }
                })
                .collect::<Vec<_>>()
        }),
    )
    .track_scroll(&list.scroll)
    .flex_1()
    .min_h(px(0.))
    .py(px(4.));
    field
        .into_iter()
        .chain([swatches])
        .chain(words)
        .chain((!list.items.is_empty()).then(|| rows.into_any_element()))
        .collect()
}

#[cfg(test)]
#[path = "pdf_notes_list_tests.rs"]
mod tests;
