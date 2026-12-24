//! The Files tab of an open Code session: the tree of its folder, and one file of it to read, drawn as Desktop's tab
//! draws them. The server lists one folder at a time, so a folder is read when the person opens it.
//!
//! It only reads. Editing, more than one file open, previews of images and documents, and search inside files are not
//! here: README.md lists them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::time::Duration;

use futures::StreamExt;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::buttons::focusable;
use nexus_desktop_ui::format::file_size;
use nexus_desktop_ui::palette::Palette;
use nexus_desktop_ui::pane_parts::{INSET, empty_state, error_note, icon_button};
use nexus_desktop_ui::tokens;
use nexus_desktop_ui::tooltip::Tip;
use nexus_protocol::ops::{ListSessionFiles, ReadSessionFile, SearchSessionFiles};
use nexus_protocol::wire::Bytes;
use nexus_protocol::workspace::{
    Against, ChangeStatus, ChangedFile, Encoding, EntryKind, FileEntry, FileMatch, ListSessionFilesArgs,
    ReadSessionFileArgs, SearchBy, SearchSessionFilesArgs, WatchSessionChangesArgs,
};
use nexus_protocol_client::{CallError, Client, WatchItem};

use crate::notice;

const ROW: f32 = 26.;
const IGNORED_OPACITY: f32 = 0.5;
/// The most entries read of one folder, and the most matches of the filter.
const MOST_ENTRIES: usize = 5_000;
/// The most bytes read of one file. A longer one is cut short, and says so.
const MOST_BYTES: usize = 2 << 20;
/// How often a file that changes while it is read is read from its start again.
const MOST_STARTS: usize = 5;
/// How long the filter waits for the next letter, and the least time between two readings of the tree.
const TYPED: Duration = Duration::from_millis(200);
const SETTLE: Duration = Duration::from_millis(600);

/// What the person opened of the folder.
struct Folder {
    /// None: on their way for the first time.
    entries: Option<Result<Vec<FileEntry>, SharedString>>,
    _read: Task<()>,
}

/// The file that is open.
struct Open {
    path: String,
    body: Body,
    _read: Task<()>,
}

enum Body {
    Reading,
    Text {
        text: SharedString,
        sha256: String,
        cut: bool,
        /// Made as it first draws: it needs the window.
        editor: Option<Entity<EditorState>>,
    },
    Binary {
        size: u64,
    },
    Failed(SharedString),
}

/// A row of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    path: String,
    name: String,
    depth: usize,
    kind: Kind,
    ignored: bool,
    /// The file's git status letter, or a folder's mark for changes inside it.
    status: Option<char>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    File,
    Folder {
        open: bool,
    },
    /// A folder that is on its way, or why it did not come.
    Note,
}

pub struct Files {
    client: Client,
    session: String,
    folders: HashMap<String, Folder>,
    expanded: BTreeSet<String>,
    /// The status letter of each changed file.
    status: BTreeMap<String, char>,
    coming: Vec<ChangedFile>,
    rows: Vec<Row>,
    /// "Filter files", made as the tab first draws, and what it holds.
    filter: Option<(Entity<InputState>, Subscription)>,
    query: String,
    found: Option<Result<Vec<FileMatch>, SharedString>>,
    search: Task<()>,
    open: Option<Open>,
    scroll: UniformListScrollHandle,
    settle: Option<Task<()>>,
    again: bool,
    _watch: Task<()>,
}

impl Files {
    pub fn new(client: Client, session: String, cx: &mut Context<Self>) -> Files {
        let mut this = Files {
            client,
            session,
            folders: HashMap::new(),
            expanded: BTreeSet::new(),
            status: BTreeMap::new(),
            coming: Vec::new(),
            rows: Vec::new(),
            filter: None,
            query: String::new(),
            found: None,
            search: Task::ready(()),
            open: None,
            scroll: UniformListScrollHandle::new(),
            settle: None,
            again: false,
            _watch: Task::ready(()),
        };
        this.list(String::new(), cx);
        this.watch(cx);
        this
    }

    /// Follows the files that change: they carry a letter in the tree, and what shows is read again.
    fn watch(&mut self, cx: &mut Context<Self>) {
        let mut pushes = self.client.watch_changes(WatchSessionChangesArgs {
            session: self.session.clone(),
            against: Against::Head,
            repo: None,
        });
        self._watch = cx.spawn(async move |this, cx| {
            let mut first = true;
            while let Some(item) = pushes.next().await {
                // A server that does not follow this folder leaves the letters out. Refresh still reads it.
                let WatchItem::Push(push) = item else { continue };
                let heard = this.update(cx, |this, cx| {
                    if push.reset {
                        this.coming.clear();
                    }
                    this.coming.extend(push.files);
                    if push.more {
                        return;
                    }
                    let changed = std::mem::take(&mut this.coming);
                    this.status = changed
                        .into_iter()
                        .map(|file| (file.path, letter(&file.status)))
                        .collect();
                    this.rebuild();
                    // The tree was read a moment ago.
                    if !std::mem::take(&mut first) {
                        this.read_again(cx);
                    }
                    cx.notify();
                });
                if heard.is_err() {
                    return;
                }
            }
        });
    }

    /// Reads the open folders and the open file again, with a pause between two readings.
    pub fn read_again(&mut self, cx: &mut Context<Self>) {
        if self.settle.is_some() {
            self.again = true;
            return;
        }
        self.refresh(cx);
        self.settle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, cx| {
                this.settle = None;
                if std::mem::take(&mut this.again) {
                    this.read_again(cx);
                }
            })
            .ok();
        }));
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        // A closed folder is read when it opens again.
        self.folders
            .retain(|path, _| path.is_empty() || self.expanded.contains(path));
        let shown: Vec<String> = self.folders.keys().cloned().collect();
        for path in shown {
            self.list(path, cx);
        }
        if self.filtering() {
            self.find(Duration::ZERO, cx);
        }
        if let Some(open) = &self.open {
            self.read(open.path.clone(), cx);
        }
    }

    /// Reads a folder. What it showed stays until the answer.
    fn list(&mut self, path: String, cx: &mut Context<Self>) {
        let (client, session, folder) = (self.client.clone(), self.session.clone(), path.clone());
        let read = cx.spawn(async move |this, cx| {
            let entries = entries(&client, &session, &folder).await;
            this.update(cx, |this, cx| {
                let Some(at) = this.folders.get_mut(&folder) else {
                    return;
                };
                at.entries = Some(entries.map_err(|error| notice::refused(&error).into()));
                this.rebuild();
                cx.notify();
            })
            .ok();
        });
        let entries = self.folders.remove(&path).and_then(|folder| folder.entries);
        self.folders.insert(path, Folder { entries, _read: read });
        self.rebuild();
        cx.notify();
    }

    fn filtering(&self) -> bool {
        !self.query.is_empty()
    }

    fn filter_to(&mut self, query: String, cx: &mut Context<Self>) {
        if self.query == query {
            return;
        }
        self.query = query;
        match self.filtering() {
            true => self.find(TYPED, cx),
            false => {
                self.search = Task::ready(());
                self.found = None;
                self.rebuild();
            }
        }
        cx.notify();
    }

    fn find(&mut self, after: Duration, cx: &mut Context<Self>) {
        let (client, session, query) = (self.client.clone(), self.session.clone(), self.query.clone());
        self.search = cx.spawn(async move |this, cx| {
            if !after.is_zero() {
                cx.background_executor().timer(after).await;
            }
            let found = matches(&client, &session, &query).await;
            this.update(cx, |this, cx| {
                this.found = Some(found.map_err(|error| notice::refused(&error).into()));
                this.rebuild();
                cx.notify();
            })
            .ok();
        });
    }

    fn rebuild(&mut self) {
        self.rows = match &self.found {
            Some(Ok(found)) if self.filtering() => found_rows(found, &self.status),
            // The last tree or the last matches stay until the first ones come.
            _ if self.filtering() => return,
            _ => {
                let mut rows = Vec::new();
                self.walk("", 0, &mut rows);
                rows
            }
        };
    }

    /// The rows inside `folder`: its folders first, then its files.
    fn walk(&self, folder: &str, depth: usize, rows: &mut Vec<Row>) {
        let note = |text: String| Row {
            path: folder.to_owned(),
            name: text,
            depth,
            kind: Kind::Note,
            ignored: false,
            status: None,
        };
        let entries = match self.folders.get(folder).map(|folder| &folder.entries) {
            Some(Some(Ok(entries))) => entries,
            Some(Some(Err(why))) if depth > 0 => return rows.push(note(why.to_string())),
            Some(None) if depth > 0 => return rows.push(note("Reading the folder…".into())),
            // The whole tab says it for the session's own folder.
            _ => return,
        };
        let (folders, files): (Vec<_>, Vec<_>) = entries.iter().partition(|entry| entry.kind == EntryKind::Folder);
        for entry in folders {
            let open = self.expanded.contains(&entry.path);
            let inside = format!("{}/", entry.path);
            let changed = self
                .status
                .range(inside.clone()..)
                .next()
                .is_some_and(|(path, _)| path.starts_with(&inside));
            rows.push(Row {
                path: entry.path.clone(),
                name: entry.name.clone(),
                depth,
                kind: Kind::Folder { open },
                ignored: entry.ignored,
                status: changed.then_some('•'),
            });
            if open {
                self.walk(&entry.path, depth + 1, rows);
            }
        }
        rows.extend(files.into_iter().map(|entry| Row {
            path: entry.path.clone(),
            name: entry.name.clone(),
            depth,
            kind: Kind::File,
            ignored: entry.ignored,
            status: self.status.get(&entry.path).copied(),
        }));
    }

    fn press(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(ix).cloned() else { return };
        match row.kind {
            Kind::File => {
                self.open = Some(Open {
                    path: row.path.clone(),
                    body: Body::Reading,
                    _read: Task::ready(()),
                });
                self.read(row.path, cx);
            }
            Kind::Folder { open: true } => {
                self.expanded.remove(&row.path);
                self.rebuild();
            }
            Kind::Folder { open: false } => {
                self.expanded.insert(row.path.clone());
                self.list(row.path, cx);
            }
            Kind::Note => {}
        }
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        cx.notify();
    }

    /// Reads the open file. What it showed stays until the answer, and stays for good when the file is the same.
    fn read(&mut self, path: String, cx: &mut Context<Self>) {
        let (client, session, file) = (self.client.clone(), self.session.clone(), path.clone());
        let read = cx.spawn(async move |this, cx| {
            let body = body(&client, &session, &file).await;
            this.update(cx, |this, cx| {
                let Some(open) = this.open.as_mut().filter(|open| open.path == file) else {
                    return;
                };
                let same = match (&open.body, &body) {
                    (Body::Text { sha256: was, .. }, Body::Text { sha256: now, .. }) => was == now,
                    _ => false,
                };
                if !same {
                    open.body = body;
                }
                cx.notify();
            })
            .ok();
        });
        if let Some(open) = self.open.as_mut().filter(|open| open.path == path) {
            open._read = read;
        }
    }

    fn filter(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some((filter, _)) = &self.filter {
            return filter.clone();
        }
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter files"));
        let typed = cx.subscribe(&filter, |this, filter, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                let query = filter.read(cx).value().trim().to_owned();
                this.filter_to(query, cx);
            }
        });
        self.filter = Some((filter.clone(), typed));
        filter
    }

    fn render_tree(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let root = self.folders.get("").and_then(|folder| folder.entries.as_ref());
        match root {
            Some(Err(why)) => return error_note("files-error", why.clone(), palette).into_any_element(),
            None => return empty_state(None, None, "Reading the folder…", palette).into_any_element(),
            Some(Ok(entries)) if entries.is_empty() && !self.filtering() => {
                return empty_state(None, None, "This folder is empty.", palette)
                    .debug_selector(|| "files-empty".into())
                    .into_any_element();
            }
            Some(Ok(_)) => {}
        }
        let filter = self.filter(window, cx);
        let fill = if palette.dark { palette.selected } else { palette.raised };
        let bar = h_flex()
            .flex_none()
            .mx(px(INSET))
            .mt(px(8.))
            .mb(px(4.))
            .gap(px(4.))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .h(px(30.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(tokens::radius::CONTROL))
                    .bg(fill)
                    .text_size(px(13.))
                    .debug_selector(|| "files-filter".into())
                    .child(Icon::new(Lucide::Search).size(px(14.)).text_color(palette.faint))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(Input::new(&filter).appearance(false)),
                    ),
            )
            .child(
                focusable(icon_button("files-refresh", Lucide::RefreshCw, palette), palette)
                    .tip_icon("Refresh")
                    .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
            );
        let body = match (&self.found, self.filtering()) {
            (Some(Err(why)), true) => error_note("files-error", why.clone(), palette).into_any_element(),
            (Some(Ok(found)), true) if found.is_empty() => {
                empty_state(None, None, "No file has this name.", palette).into_any_element()
            }
            _ => uniform_list(
                "files",
                self.rows.len(),
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|ix| Some(this.render_row(ix, this.rows.get(ix)?, palette, cx)))
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h(px(0.))
            .py(px(4.))
            .into_any_element(),
        };
        v_flex().size_full().child(bar).child(body).into_any_element()
    }

    fn render_row(&self, ix: usize, row: &Row, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let line = h_flex()
            .id(("file-row", ix))
            .debug_selector(|| format!("file-{}", row.path))
            .w_full()
            .h(px(ROW))
            .pl(px(INSET - 4. + 14. * row.depth as f32))
            .pr(px(INSET))
            .gap(px(4.))
            .text_size(px(13.))
            .text_color(palette.foreground)
            .when(row.ignored, |line| line.opacity(IGNORED_OPACITY));
        // A chevron says a folder opens; a file keeps its place so the names line up.
        let slot = div().flex_none().size(px(14.)).flex().items_center().justify_center();
        let name = div().flex_1().min_w(px(0.)).truncate().child(row.name.clone());
        let (slot, icon) = match row.kind {
            Kind::Note => {
                return line
                    .text_color(palette.faint)
                    .child(slot)
                    .child(name)
                    .into_any_element();
            }
            Kind::File => (slot, Lucide::File),
            Kind::Folder { open } => {
                let (chevron, icon) = match open {
                    true => (Lucide::ChevronDown, Lucide::FolderOpen),
                    false => (Lucide::ChevronRight, Lucide::Folder),
                };
                let chevron = Icon::new(chevron).size(px(12.)).text_color(palette.faint);
                (slot.child(chevron), icon)
            }
        };
        focusable(line, palette)
            .cursor_pointer()
            .hover(|style| style.bg(palette.hover))
            .on_click(cx.listener(move |this, _, _, cx| this.press(ix, cx)))
            .child(slot)
            .child(Icon::new(icon).size(px(14.)).mr(px(2.)).text_color(palette.muted))
            .child(name)
            .children(row.status.map(|letter| {
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(status_color(letter, palette))
                    .child(letter.to_string())
            }))
            .into_any_element()
    }

    /// The open file under a bar with its name and the way back to the tree.
    fn render_file(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.open.as_mut()?;
        let name = open.path.rsplit('/').next().unwrap_or(&open.path).to_owned();
        let mut short = false;
        let body = match &mut open.body {
            Body::Reading => div().into_any_element(),
            Body::Failed(why) => error_note("file-error", why.clone(), palette).into_any_element(),
            Body::Binary { size } => {
                empty_state(None, None, format!("{name} · {}", file_size(*size)), palette).into_any_element()
            }
            Body::Text { text, cut, editor, .. } => {
                short = *cut;
                let editor = editor.get_or_insert_with(|| {
                    cx.new(|cx| {
                        EditorState::new(window, cx)
                            .line_number(true)
                            .soft_wrap(false)
                            .searchable(true)
                            .default_value(text.clone())
                    })
                });
                Editor::new(editor)
                    .readonly(true)
                    .size_full()
                    .appearance(false)
                    .font_family(tokens::CODE_FONT)
                    .text_size(px(13.))
                    .line_height(px(18.))
                    .text_color(palette.foreground)
                    .into_any_element()
            }
        };
        let path = open.path.clone();
        let bar = h_flex()
            .flex_none()
            .h(px(40.))
            .pl(px(INSET - 8.))
            .pr(px(INSET))
            .gap(px(4.))
            .text_size(px(12.))
            .child(
                focusable(icon_button("file-back", Lucide::ArrowLeft, palette), palette)
                    .debug_selector(|| "file-back".into())
                    .tip_icon("All files")
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
            .child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_color(palette.foreground)
                    .child(path),
            );
        let page = v_flex()
            .size_full()
            .child(bar)
            .when(short, |page| {
                page.child(
                    div()
                        .debug_selector(|| "file-cut".into())
                        .px(px(INSET))
                        .pb(px(6.))
                        .text_size(px(12.))
                        .text_color(palette.muted)
                        .child("The file is too large to show whole; it is cut short."),
                )
            })
            .child(
                div()
                    .debug_selector(|| "file-code".into())
                    .flex_1()
                    .min_h(px(0.))
                    .child(body),
            );
        Some(page.into_any_element())
    }

    /// The open file's text, for the tests.
    #[cfg(test)]
    pub fn text(&self) -> Option<String> {
        match &self.open.as_ref()?.body {
            Body::Text { text, .. } => Some(text.to_string()),
            _ => None,
        }
    }

    /// The rows as `name status`, each two spaces in for each folder it is in, for the tests.
    #[cfg(test)]
    pub fn tree(&self) -> Vec<String> {
        let line = |row: &Row| {
            let status = row.status.map(|letter| format!(" {letter}")).unwrap_or_default();
            format!("{}{}{status}", "  ".repeat(row.depth), row.name)
        };
        self.rows.iter().map(line).collect()
    }
}

impl Render for Files {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::shell::palette(window, cx);
        let page = match self.render_file(palette, window, cx) {
            Some(file) => file,
            None => self.render_tree(palette, window, cx),
        };
        div().size_full().debug_selector(|| "files".into()).child(page)
    }
}

/// The rows of a filter's matches: each file by its whole path.
fn found_rows(found: &[FileMatch], status: &BTreeMap<String, char>) -> Vec<Row> {
    let row = |file: &FileMatch| Row {
        path: file.path.clone(),
        name: file.path.clone(),
        depth: 0,
        kind: Kind::File,
        ignored: file.ignored,
        status: status.get(&file.path).copied(),
    };
    found.iter().map(row).collect()
}

/// Desktop's letters and colours.
fn letter(status: &ChangeStatus) -> char {
    match status {
        ChangeStatus::Added => 'A',
        ChangeStatus::Deleted => 'D',
        ChangeStatus::Renamed => 'R',
        _ => 'M',
    }
}

fn status_color(letter: char, palette: Palette) -> Hsla {
    match letter {
        'A' => Palette::added(),
        'D' => palette.destructive,
        'M' | 'R' => rgb(0xb07d10).into(),
        _ => palette.faint,
    }
}

/// Every entry of a folder, page after page.
async fn entries(client: &Client, session: &str, path: &str) -> Result<Vec<FileEntry>, CallError> {
    let mut all = Vec::new();
    let mut cursor = None;
    loop {
        let args = ListSessionFilesArgs {
            session: session.to_owned(),
            path: path.to_owned(),
            cursor,
            limit: None,
            recursive: false,
        };
        let page = client.call::<ListSessionFiles>(&args).await?;
        all.extend(page.entries);
        cursor = page.next;
        if cursor.is_none() || all.len() >= MOST_ENTRIES {
            return Ok(all);
        }
    }
}

async fn matches(client: &Client, session: &str, query: &str) -> Result<Vec<FileMatch>, CallError> {
    let mut all = Vec::new();
    let mut cursor = None;
    loop {
        let args = SearchSessionFilesArgs {
            session: session.to_owned(),
            query: query.to_owned(),
            by: SearchBy::Name,
            path: String::new(),
            cursor,
            limit: None,
            case_sensitive: false,
        };
        let page = client.call::<SearchSessionFiles>(&args).await?;
        all.extend(page.matches);
        cursor = page.next;
        if cursor.is_none() || all.len() >= MOST_ENTRIES {
            return Ok(all);
        }
    }
}

/// A file as the tab shows it, range after range.
async fn body(client: &Client, session: &str, path: &str) -> Body {
    let mut text = String::new();
    let mut offset: Option<Bytes> = None;
    let mut hash: Option<String> = None;
    let mut starts = 0;
    loop {
        let args = ReadSessionFileArgs {
            session: session.to_owned(),
            path: path.to_owned(),
            offset,
            length: None,
        };
        let page = match client.call::<ReadSessionFile>(&args).await {
            Ok(page) => page,
            Err(error) => return Body::Failed(notice::refused(&error).into()),
        };
        if page.encoding != Encoding::Utf8 {
            return Body::Binary { size: page.size.0 };
        }
        // It changed between two ranges: from its start again.
        if hash.as_ref().is_some_and(|hash| *hash != page.sha256) {
            starts += 1;
            if starts == MOST_STARTS {
                return Body::Failed("This file changes too fast to read. Refresh in a moment.".into());
            }
            (text, offset, hash) = (String::new(), None, None);
            continue;
        }
        text.push_str(&page.content);
        let cut = page.next_offset.is_some() && text.len() >= MOST_BYTES;
        if page.next_offset.is_none() || cut {
            return Body::Text {
                text: text.into(),
                sha256: page.sha256,
                cut,
                editor: None,
            };
        }
        (offset, hash) = (page.next_offset, Some(page.sha256));
    }
}
