//! The Files tool's viewer, as the Nexus app's (`file-view.tsx`): a file opens as a preview read
//! through `nexus_workbench::output_files` (`wb_file_preview` on a server). An image shows fitted to the pane, with
//! Actual size; Markdown shows rendered, with Preview and Source; HTML shows as a read-only document, with Preview and
//! Source; PDF shows a page at a time (`pdf.rs`); other text shows highlighted. The project's code, read whole, can be
//! edited and saved: `output_files::write` here, `wb_file_write` on a server or cloud machine whose host takes it. A
//! video plays in the engine's player, read as an answer's video is (`wb_file_media`). Files over the preview limits,
//! and formats with no preview, say so as the Nexus app does.

use crate::ui::format::file_size;
use crate::ui::glass::FloatingGround as _;
use crate::ui::tooltip::Tip as _;
use std::cell::Cell;
use std::io::Cursor;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use base64::{Engine as _, engine::general_purpose::STANDARD};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Editor, EditorState, Input, InputEvent, InputState, Position, RopeExt as _};
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{Sizable, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_workbench::inline_media::{self, Loaded, MediaKind};
use nexus_workbench::output_files::{self, Preview, Status};

use super::file_lifetime::{Guard, Lifetime};
use super::language_server::{Servers, text as server_text};
use super::{INSET, Place, icon_button};
use crate::code_media::{self, Media};
use crate::palette::Palette;
use crate::pdf_theme::Theme;
use crate::web::WebView;

pub(super) mod completion;
mod editor;
mod format;
mod git;
mod language;
mod merge;
mod pdf_ask;
mod pdf_bring_in;
mod pdf_canvas;
mod pdf_card_place;
mod pdf_cards;
mod pdf_contents;
mod pdf_desk;
mod pdf_desk_place;
mod pdf_find;
mod pdf_flags;
mod pdf_flash;
mod pdf_ink;
mod pdf_lift;
mod pdf_marks;
mod pdf_memory;
mod pdf_notes_list;
mod pdf_outline;
mod pdf_passages;
mod pdf_peek;
mod pdf_quotes;
mod pdf_save_copy;
mod pdf_smart_zoom;
mod pdf_tiles;
mod pdf_toolbar;
mod pdf_undo;
use editor::{Draft, LocalDocument, Resolve};
pub use pdf_ask::{ASK_AGENT_KEYS, AskPdfAgent, PdfAsk, PdfPassage};
pub use pdf_cards::{DeletePdfNote, EditPdfNote, NOTE_EDITOR_CONTEXT, NOTE_KEYS_CONTEXT, NOTE_TOOL_KEYS, PdfNoteTool};
pub use pdf_contents::CONTENTS_KEYS;
pub use pdf_flags::{NextNote, PreviousNote};
pub use pdf_ink::{ERASER_KEYS, PEN_KEYS, PdfEraserTool, PdfPenTool, UNDO_INK_KEYS, UndoPdfInk};
pub use pdf_lift::{LIFT_KEYS, LiftPdfNote};
pub use pdf_notes_list::NOTES_KEYS;
pub use pdf_passages::{
    HUE_KEYS, HighlightPdf, HighlightPdfApricot, HighlightPdfIce, HighlightPdfIris, HighlightPdfMint,
    HighlightPdfOrchid, LAST_HUE_KEYS,
};
pub(crate) use pdf_passages::{Span, anchor_of};
pub(crate) use pdf_quotes::{Cited, MOST_WAIT, POLL};
pub use pdf_quotes::{QuoteLink, ask_path, is_quote_link};
pub use pdf_toolbar::FOCUS_READING_KEYS;

// Save the edited file (⌘S / Ctrl+S, `main.rs`): bound only while the open file can be saved, so Stash keeps the keys.
// Copy the text selected on a PDF page (⌘C / Ctrl+C), or copy it with its citation (⇧⌘C / Ctrl+Shift+C), turn its
// pages (← and →), zoom it (⌘+, ⌘−, ⌘0) and go back and forward over its jumps (⌘[ and ⌘]), while the page has focus.
// Open and close its contents (⌥⌘3 / Ctrl+Shift+3) and its Notes list (⌥⌘4 / Ctrl+Shift+4) from the page or the
// sidebar. Find in it (⌘F), and go to the next
// and previous match (⌘G, ⇧⌘G), from the page or the find bar. Focus reading (⌥⌘F / Ctrl+Alt+F) is the window's: the
// Workbench that holds the Files tool takes it (`PdfFocus`).
actions!(
    file_view,
    [
        SaveFile,
        FormatDocument,
        CopyPdfText,
        CopyPdfCitation,
        PdfPreviousPage,
        PdfNextPage,
        PdfZoomIn,
        PdfZoomOut,
        PdfActualSize,
        PdfBack,
        PdfForward,
        TogglePdfContents,
        TogglePdfNotes,
        FindInPdf,
        FindNextInPdf,
        FindPreviousInPdf,
        ToggleFocusReading
    ]
);

/// Focus reading, as the window that holds the Files tool sets it: the PDF alone under the window's title bar, with no
/// sidebar, no Workbench tabs and no Files header. Only the window can hide those, so the viewer offers it only when
/// its window says it can (a Files tool in its own window cannot), and draws its part: no header, and an Exit button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PdfFocus {
    /// Not offered here.
    #[default]
    Unavailable,
    Off,
    On,
}

pub fn init_highlighting() {
    let registry = gpui_kit::component::highlighter::LanguageRegistry::singleton();
    for (language, highlights) in [
        ("swift", tree_sitter_swift::HIGHLIGHTS_QUERY),
        ("csharp", tree_sitter_c_sharp::HIGHLIGHTS_QUERY),
    ] {
        if let Some(mut grammar) = registry.language(language) {
            grammar.highlights = highlights.into();
            registry.register(language, &grammar);
        }
    }
}

/// What the viewer asks of the Files tool.
pub enum FileViewEvent {
    /// Show the file tree, leaving any editor tab open.
    Browse,
    /// A link in a Markdown preview names another file.
    Open(String),
    Definition(String, Position),
    /// A local file has loaded into an editable buffer.
    Editable,
    /// The unsaved indicator changed.
    DirtyChanged,
}

/// What the file shows once read.
enum Body {
    /// Too large, or no preview for its format: its message says so.
    Nothing,
    /// The image, and its size in pixels when they read (not an SVG's). None: it cannot be drawn here.
    Image(Option<(Arc<Image>, Option<(u32, u32)>)>),
    /// Rendered, and its source.
    Markdown {
        view: Entity<TextViewState>,
        source: Entity<EditorState>,
    },
    /// A read-only document (no script, network or forms), and its source.
    Html {
        page: Entity<WebView>,
        source: Entity<EditorState>,
    },
    Code {
        editor: Entity<EditorState>,
        local: Option<Box<LocalDocument>>,
    },
    Pdf(Box<PdfPages>),
}

/// How the PDF reader lays out a PDF (its View choices): all pages in one column you scroll through, a book's
/// two-page rows, or one page at a time that turns over. Builds without the reader show one page at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadMode {
    Continuous,
    Book,
    OnePage,
}

/// How long a page takes to turn over.
const FLIP: std::time::Duration = crate::motion::SLOW;

/// How long a PDF's view stays still before where it is being read is saved.
const PDF_SETTLE: std::time::Duration = std::time::Duration::from_secs(1);

/// The ground around a PDF's pages in `theme`: the app's own in Light; under Sepia pages in a light app a warm one, a
/// shade of the paper; under Dark pages the dark app's ground, in either app theme.
fn page_ground(theme: Theme, palette: Palette) -> Hsla {
    match theme {
        Theme::Light => palette.menu_hover,
        Theme::Sepia if palette.dark => palette.menu_hover,
        Theme::Sepia => rgb(0xE6DCC5).into(),
        Theme::Dark => Palette::solid_for(true).background,
    }
}

/// A Dark page's edge: the dark app's line, 1 px, so the page stands out from a ground nearly as dark (no shadow on a
/// flat surface). None on the lighter themes, whose paper stands out by itself.
fn page_edge(theme: Theme) -> Option<Hsla> {
    (theme == Theme::Dark).then(|| Palette::solid_for(true).border)
}

/// A page turning over: the pages it leaves, whether it goes forward, and a number that starts its animation afresh.
struct Flip {
    from: Vec<super::pdf::Sheet>,
    forward: bool,
    id: usize,
}

/// A passage of a PDF to copy: its text, its first and last page (from 1), and whether its citation goes with it.
struct Passage {
    text: String,
    pages: (usize, usize),
    cite: bool,
}

/// A PDF's pages, one drawn at a time (`PdfPreview`).
struct PdfPages {
    /// One page's worker, which keeps the document parsed across turns. Tests draw without it (`draw_pdf`).
    #[cfg_attr(test, allow(dead_code))]
    onepage: Option<crate::pdf_onepage::OnePageDoc>,
    bytes: Arc<Vec<u8>>,
    /// The file's path, whose name a citation falls back to.
    path: String,
    /// The page shown, from 1, and the count once the document has read.
    page: usize,
    pages: Option<usize>,
    labels: super::pdf_labels::PageLabels,
    /// The author and title, for a citation (PDF reader).
    info: super::pdf_citation::Info,
    /// The right-click menu over a selection, at this window position.
    menu: Option<Point<Pixels>>,
    /// The pages drawn (one, or a spread), and their size together.
    drawn: Option<(Vec<super::pdf::Sheet>, (f32, f32))>,
    /// The shown page's text, for a screen reader.
    text: SharedString,
    error: Option<String>,
    /// The first page, page count, width, screen ratio and page theme last asked for: a change draws again.
    asked: Option<(usize, usize, u32, u32, Theme)>,
    _draw: Option<Task<()>>,
    /// PDF reader: the layout and the canvas's zoom, and for Continuous and Book the canvas that scrolls and zooms
    /// (`pdf_canvas.rs`), opening while its render thread starts.
    mode: ReadMode,
    zoom: super::pdf_layout::Zoom,
    /// The pages' colours, in every layout (`pdf_theme.rs`).
    theme: Theme,
    canvas: Option<pdf_canvas::Canvas>,
    _opening: Option<Task<()>>,
    /// The pages shown before a turn, and whether it went forward: kept on screen until the next ones draw, then
    /// turned over (`flip`).
    leaving: Option<(Vec<super::pdf::Sheet>, bool)>,
    flip: Option<Flip>,
    _flip: Option<Task<()>>,
    /// One page at a time, the page images the last frame showed: each one the next frame no longer shows leaves the
    /// GPU then (`FileView::release_pdf_images`).
    painted: Vec<Arc<RenderImage>>,
    /// The shown page's glyphs and their boxes, for selecting text (PDF reader, `reader.rs`).
    glyphs: Arc<Vec<super::pdf::PageGlyph>>,
    /// The shown glyphs' blocks in reading order.
    blocks: Arc<crate::pdf_blocks::Blocks>,
    /// The selection on the shown page, from the glyph pressed on to the glyph under the pointer, and whether the
    /// button is still down.
    selection: Option<(usize, usize)>,
    selecting: bool,
    /// Where the page image was painted, to turn the pointer into page pixels.
    image_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The shown page's links, and the one pressed on: released on it without a drag, it is followed.
    links: Arc<Vec<super::pdf::PageLink>>,
    pressed_link: Option<super::pdf::LinkTarget>,
    /// Focused by a press on the page, so ⌘C / Ctrl+C copies its selection. None in tests without a window.
    focus: Option<FocusHandle>,
    /// The page number being typed, in place of "Page N".
    goto: Option<(Entity<InputState>, Subscription)>,
    /// The jumps made (links followed, pages gone to), to go back and forward over.
    history: super::pdf_history::History,
    /// The outline, and the sidebar that shows it (`pdf_contents.rs`).
    contents: pdf_contents::Contents,
    /// Find: the bar, the text index and the matches (`pdf_find.rs`).
    find: pdf_find::PdfFind,
    /// Whether the toolbar's View menu is open (`pdf_toolbar.rs`).
    view_menu: bool,
    /// The notes, and the markup tool in hand (`pdf_marks.rs`).
    notes: pdf_marks::PdfNotes,
    /// The flag preview and the note `]` last stepped to (`pdf_flags.rs`).
    flags: pdf_flags::PdfFlags,
    /// The flash a followed citation shows, never saved (`pdf_flash.rs`).
    flash: pdf_flash::PdfFlash,
}

impl PdfPages {
    fn new(bytes: Arc<Vec<u8>>) -> Self {
        Self {
            onepage: None,
            bytes,
            path: String::new(),
            page: 1,
            pages: None,
            labels: Default::default(),
            info: Default::default(),
            menu: None,
            drawn: None,
            text: SharedString::default(),
            error: None,
            asked: None,
            _draw: None,
            glyphs: Arc::default(),
            blocks: Arc::default(),
            selection: None,
            selecting: false,
            image_bounds: Rc::default(),
            links: Arc::default(),
            pressed_link: None,
            focus: None,
            goto: None,
            history: Default::default(),
            contents: Default::default(),
            find: Default::default(),
            view_menu: false,
            notes: Default::default(),
            flags: Default::default(),
            flash: Default::default(),
            mode: ReadMode::Continuous,
            zoom: Default::default(),
            theme: Theme::Light,
            canvas: None,
            _opening: None,
            leaving: None,
            flip: None,
            _flip: None,
            painted: Vec::new(),
        }
    }

    /// The page images one page at a time shows: the pages drawn, and those left behind while the next ones draw or
    /// turn over onto them. None in the canvas's layouts.
    fn page_images(&self) -> Vec<Arc<RenderImage>> {
        if self.mode == ReadMode::OnePage {
            self.sheet_images()
        } else {
            Vec::new()
        }
    }

    /// The page images held one page at a time, each once.
    fn sheet_images(&self) -> Vec<Arc<RenderImage>> {
        let drawn = self.drawn.iter().flat_map(|(sheets, _)| sheets);
        let leaving = self.leaving.iter().flat_map(|(sheets, _)| sheets);
        let flip = self.flip.iter().flat_map(|flip| &flip.from);
        let mut images: Vec<Arc<RenderImage>> = Vec::new();
        for sheet in drawn.chain(leaving).chain(flip) {
            if !images.iter().any(|image| Arc::ptr_eq(image, &sheet.image)) {
                images.push(sheet.image.clone());
            }
        }
        images
    }

    /// Let go of every page image one page at a time holds, to free them (the view goes).
    fn take_page_images(&mut self) -> Vec<Arc<RenderImage>> {
        let mut images = self.sheet_images();
        for image in std::mem::take(&mut self.painted) {
            if !images.iter().any(|kept| Arc::ptr_eq(kept, &image)) {
                images.push(image);
            }
        }
        self.drawn = None;
        self.leaving = None;
        self.flip = None;
        self._flip = None;
        self.asked = None;
        images
    }

    fn page_name(&self, page: usize) -> String {
        self.labels
            .printed(page)
            .map(str::to_owned)
            .unwrap_or_else(|| page.to_string())
    }

    fn indicator(&self) -> String {
        let page = self.page;
        let Some(pages) = self.pages else {
            return format!("Page {page} of …");
        };
        match self.labels.printed(page) {
            Some(label) if label != page.to_string() => format!("Page {label} ({page} of {pages})"),
            _ => format!("Page {page} of {pages}"),
        }
    }

    /// Where the reader is: on the canvas the spot at its reading line, one page at a time the page's top. `width` is
    /// the pane's, for a canvas not painted yet.
    fn spot(&self, width: f32) -> super::pdf_layout::Spot {
        self.canvas
            .as_ref()
            .filter(|_| self.mode != ReadMode::OnePage)
            .and_then(|canvas| canvas.spot(width))
            .unwrap_or(super::pdf_layout::Spot::top(self.page))
    }

    /// The reading state to open the PDF at again: the spot, the zoom, the layout, the contents sidebar and the theme.
    fn reading(&self, width: f32) -> super::pdf_reading::Reading {
        super::pdf_reading::Reading {
            spot: self.spot(width),
            zoom: self.zoom,
            mode: self.mode,
            contents: self.contents.sidebar,
            theme: self.theme,
        }
    }

    /// Show `spot`, kept within the document.
    fn show(&mut self, spot: super::pdf_layout::Spot) {
        let page = spot.page.clamp(1, self.pages.unwrap_or(spot.page).max(1));
        if let Some(canvas) = self.canvas.as_mut().filter(|_| self.mode != ReadMode::OnePage) {
            canvas.show(super::pdf_layout::Spot { page, ..spot });
        } else {
            self.turn_from(page);
        }
        self.page = page;
    }

    /// The way back after a jump, as the chip over the pages reads it, with the page's printed label.
    fn back_label(&self) -> Option<String> {
        let spot = self.history.offered()?;
        Some(format!("Back to page {}", self.page_name(spot.page)))
    }

    /// One page at a time never shows two side by side; a book's spreads scroll on the canvas.
    fn spread_on(&self, _: f32) -> bool {
        false
    }

    /// Keep the pages shown, to turn them over once page `to`'s draw.
    fn turn_from(&mut self, to: usize) {
        if let Some((sheets, _)) = &self.drawn
            && to != self.page
        {
            self.leaving = Some((sheets.clone(), to > self.page));
        }
    }

    /// Ask for the first page, page count, width and ratio `asked`. Another one forgets the page shown, its text,
    /// glyphs, selection and error until it draws, so a screen reader never reads one page's text under another's
    /// name. Answers whether to draw.
    fn ask(&mut self, asked: (usize, usize, u32, u32, Theme)) -> bool {
        if self.asked == Some(asked) {
            return false;
        }
        self.asked = Some(asked);
        self.drawn = None;
        self.flip = None;
        self._flip = None;
        self.text = SharedString::default();
        self.glyphs = Arc::default();
        self.blocks = Arc::default();
        self.links = Arc::default();
        self.pressed_link = None;
        self.selection = None;
        self.selecting = false;
        self.error = None;
        true
    }

    /// The pointer at `position` (window pixels) as a point on the drawn page, if the page has been painted.
    fn page_point(&self, position: Point<Pixels>) -> Option<(f32, f32)> {
        let bounds = self.image_bounds.get()?;
        Some((
            f32::from(position.x - bounds.origin.x),
            f32::from(position.y - bounds.origin.y),
        ))
    }

    /// The selected text, when a selection of two glyphs or more is made and the button is up (on the canvas, once
    /// every page it needs has its text).
    fn selected_text(&self) -> Option<String> {
        if self.mode != ReadMode::OnePage {
            return self.canvas.as_ref()?.selected_text()?.ok().map(|(text, _)| text);
        }
        let (a, b) = self.selection.filter(|_| !self.selecting)?;
        (a != b).then(|| {
            crate::pdf_blocks::runs_text(
                &self.glyphs,
                &self.blocks.runs(Some(a), Some(b), self.glyphs.len()),
                &[],
            )
        })
    }

    /// Whether a selection of two glyphs or more is made and the button is up.
    fn has_selection(&self) -> bool {
        if self.mode != ReadMode::OnePage {
            return self.canvas.as_ref().is_some_and(pdf_canvas::Canvas::has_selection);
        }
        !self.selecting && self.selection.is_some_and(|(a, b)| a != b)
    }

    /// Where a passage from pages `first` to `last` (from 1) is from: authors, short title, printed pages
    /// (`pdf_citation.rs`).
    fn citation(&self, (first, last): (usize, usize)) -> String {
        super::pdf_citation::citation(
            &self.info,
            &self.path,
            (first, self.labels.printed(first)),
            (last, self.labels.printed(last)),
        )
    }

    /// Put `passage` on the clipboard, with its citation on the line after it when it asks for one.
    fn write(&self, passage: Passage, cx: &mut App) {
        let text = if passage.cite {
            super::pdf_citation::cited(&passage.text, &self.citation(passage.pages))
        } else {
            passage.text
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

enum State {
    Opening,
    Failed(SharedString),
    Ready {
        preview: Preview,
        body: Body,
    },
    /// A video, read as an answer's video is: it has no text or image preview.
    Video(Clip),
}

/// A video in the viewer, as the Nexus app's full `MediaCard`.
enum Clip {
    Loading,
    /// Playing in the engine's player, from `file`. `size` in bytes.
    Ready {
        page: Entity<WebView>,
        size: u64,
        _file: VideoFile,
    },
    TooLarge(u64),
    Failed(SharedString),
}

/// The file a video plays from: the session's own on this computer, or a copy of a server's, removed with the viewer.
struct VideoFile {
    path: PathBuf,
    copy: bool,
}

impl Drop for VideoFile {
    fn drop(&mut self) {
        if self.copy {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// The user's file selection; renderers and native preview engines are always rebuilt. A field missing from a saved
/// state takes its default: a state saved with only `pdf_page` opens the PDF at that page's top.
#[derive(Debug, Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct FileViewState {
    pub path: String,
    pub line: Option<u32>,
    pub source: bool,
    pub zoom: bool,
    /// The PDF's file page at the reading line, and where and how it was being read.
    pub pdf_page: Option<usize>,
    pub pdf: Option<super::pdf_reading::Reading>,
}

impl FileViewState {
    /// Where to open the PDF: its reading state, else the top of its page.
    fn pdf_reading(&self) -> Option<super::pdf_reading::Reading> {
        self.pdf.or_else(|| {
            self.pdf_page.map(|page| super::pdf_reading::Reading {
                spot: super::pdf_layout::Spot::top(page),
                ..Default::default()
            })
        })
    }
}

/// File state transferred between presentations, including any unsaved buffer.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SavedFile {
    view: FileViewState,
    draft: Option<Box<Draft>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Discard {
    CloseTab,
    ReadAgain,
}

#[cfg(any(test, feature = "test-support"))]
type PreviewReply = futures::channel::oneshot::Receiver<Result<(Preview, bool), String>>;

pub struct CodeSelection {
    pub path: String,
    pub language: &'static str,
    pub first_line: u32,
    pub last_line: u32,
    pub text: String,
}

pub struct FileView {
    lifetime: Lifetime,
    #[cfg(any(test, feature = "test-support"))]
    pending_preview: Option<PreviewReply>,
    #[cfg(test)]
    pending_video: Option<futures::channel::oneshot::Receiver<Result<VideoFile, Clip>>>,
    #[cfg(test)]
    pending_pdf: Option<futures::channel::oneshot::Receiver<Result<super::pdf::Drawn, String>>>,
    #[cfg(any(test, feature = "test-support"))]
    editor_fixture: Option<crate::editor_choice::Fixture>,
    /// Where to open the PDF, until it is shown there: its layout and zoom apply as it reads, its spot once the pages'
    /// sizes are known.
    pdf_resume: Option<super::pdf_reading::Reading>,
    /// The reading last kept for this file on this computer, and the save waiting for the view to settle.
    pdf_kept: Option<super::pdf_reading::Reading>,
    _keep_pdf: Option<Task<()>>,
    place: Place,
    /// The path as opened: relative to the session's folder, or absolute.
    path: String,
    state: State,
    /// The host previews images and PDFs (always here; a server says so in its hello).
    previews: bool,
    /// Markdown's Source instead of its Preview.
    source: bool,
    /// An image at its actual size instead of fitted.
    zoom: bool,
    notice: Option<SharedString>,
    /// The preview's width, measured as it draws: an image fits it.
    width: f32,
    _read: Option<Task<()>>,
    line: Option<u32>,
    tabbed: Option<Servers>,
    completion: Option<completion::Binding>,
    definition: Option<Position>,
    focus_on_load: bool,
    /// An action must be repeated to discard unsaved edits.
    discard: Option<Discard>,
    /// Focus reading, shared with the Files tool that holds this view, which its window sets.
    pdf_focus: Rc<Cell<PdfFocus>>,
    /// A quote of this PDF an answer's link asked to show (`pdf_quotes.rs`).
    quotes: pdf_quotes::Quotes,
}

impl EventEmitter<FileViewEvent> for FileView {}

impl FileView {
    #[cfg(test)]
    pub fn new(place: Place, path: String, window: &mut Window, cx: &mut Context<Self>) -> FileView {
        Self::restore(
            place,
            FileViewState {
                path,
                ..Default::default()
            },
            Arc::new(|| true),
            window,
            cx,
        )
    }

    pub(crate) fn restore(
        place: Place,
        saved: FileViewState,
        guard: Guard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::unread(place, saved, guard);
        Self::free_pdf_on_release(cx);
        view.read(window, cx);
        view
    }

    /// A PDF's drawn pages leave the GPU with the view, in any layout.
    fn free_pdf_on_release(cx: &mut Context<Self>) {
        cx.on_release(|this, cx| this.free_pdf_drawings(cx)).detach();
    }

    pub(super) fn resume(
        place: Place,
        saved: SavedFile,
        guard: Guard,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::unread(place, saved.view, guard);
        Self::free_pdf_on_release(cx);
        match saved.draft {
            // A machine's file moves with its unsaved edits while the machine sleeps too.
            Some(draft) if view.is_current() && (view.saves() || view.remote()) => {
                view.restore_draft(*draft, window, cx);
            }
            _ => view.read(window, cx),
        }
        view
    }

    fn unread(place: Place, saved: FileViewState, guard: Guard) -> Self {
        Self {
            lifetime: Lifetime::new(guard),
            #[cfg(any(test, feature = "test-support"))]
            pending_preview: None,
            #[cfg(test)]
            pending_video: None,
            #[cfg(test)]
            pending_pdf: None,
            #[cfg(any(test, feature = "test-support"))]
            editor_fixture: None,
            pdf_resume: saved.pdf_reading(),
            pdf_kept: None,
            _keep_pdf: None,
            place,
            path: saved.path,
            state: State::Opening,
            previews: true,
            source: saved.source,
            zoom: saved.zoom,
            notice: None,
            width: 0.,
            _read: None,
            line: saved.line,
            tabbed: None,
            completion: None,
            definition: None,
            focus_on_load: false,
            discard: None,
            pdf_focus: Rc::default(),
            quotes: Default::default(),
        }
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_preview(
        place: Place,
        saved: FileViewState,
        guard: Guard,
        pending: PreviewReply,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::unread(place, saved, guard);
        Self::free_pdf_on_release(cx);
        view.pending_preview = Some(pending);
        view.read(window, cx);
        view
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_path(&self) -> &str {
        &self.path
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_preview_text(&self) -> Option<&str> {
        if !self.is_current() {
            return None;
        }
        match &self.state {
            State::Ready { preview, .. } => preview.text.as_deref(),
            _ => None,
        }
    }

    /// Invoke production callbacks after native close and report only observed task/notice state.
    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_attempt_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (bool, Option<String>) {
        self.read(window, cx);
        self.copy_path(cx);
        self.open_in_editor(cx);
        (self._read.is_some(), self.notice.as_ref().map(ToString::to_string))
    }

    pub(crate) fn is_current(&self) -> bool {
        self.lifetime.current()
    }
    pub fn is_retired(&self) -> bool {
        self.lifetime.retired()
    }

    /// Whether a PDF is read and shown.
    pub(super) fn shows_pdf(&self) -> bool {
        matches!(&self.state, State::Ready { body: Body::Pdf(_), .. })
    }

    /// The focus reading this view draws, shared with the Files tool that holds it.
    pub(super) fn share_pdf_focus(&mut self, focus: Rc<Cell<PdfFocus>>) {
        self.pdf_focus = focus;
    }

    /// Focus reading on, for this view's PDF: no header, and the toolbar's Exit button.
    fn focus_reading(&self) -> bool {
        self.pdf_focus.get() == PdfFocus::On && self.shows_pdf()
    }

    /// Give the PDF's page the keys, so its Escape and its shortcuts work at once.
    pub(super) fn focus_pdf(&self, window: &mut Window, cx: &mut App) {
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &self.state
            && let Some(focus) = &pdf.focus
        {
            window.focus(focus, cx);
        }
    }

    pub(super) fn saved_file(&self, cx: &App) -> SavedFile {
        SavedFile {
            view: self.snapshot(),
            draft: self.draft(cx).map(Box::new),
        }
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }

    pub(super) fn workspace_path(&self) -> &str {
        if let Place::Here(Ok(folder)) = &self.place
            && let Ok(path) = std::path::Path::new(&self.path).strip_prefix(&folder.path)
            && let Some(relative) = path.to_str()
        {
            return relative;
        }
        self.path.strip_prefix("./").unwrap_or(&self.path)
    }

    pub(super) fn resolved_path(&self) -> Option<&str> {
        match &self.state {
            State::Ready { preview, .. } => Some(&preview.path),
            _ => None,
        }
    }

    pub(super) fn editable(&self) -> bool {
        self.local_document().is_some()
    }

    pub(super) fn dirty(&self) -> bool {
        self.local_document().is_some_and(LocalDocument::dirty)
    }

    pub(super) fn mark_tabbed(
        &mut self,
        servers: Servers,
        completions: Option<Entity<completion::Project>>,
        cx: &mut Context<Self>,
    ) {
        self.tabbed = Some(servers);
        if let Some(project) = completions {
            self.set_completion_project(project, cx);
        }
        self.connect_language_server(cx);
        cx.notify();
    }

    pub fn snapshot(&self) -> FileViewState {
        let pdf = match &self.state {
            State::Ready {
                body: Body::Pdf(pdf), ..
            } => self.pdf_resume.or_else(|| Some(pdf.reading(self.width))),
            _ => self.pdf_resume,
        };
        FileViewState {
            path: self.path.clone(),
            line: self.line,
            source: self.source,
            zoom: self.zoom,
            pdf_page: pdf.map(|reading| reading.spot.page),
            pdf,
        }
    }

    /// The PDF's full path on this computer and its reading state, once it has been shown where it was left: what to
    /// keep for when it opens again.
    fn pdf_to_keep(&self) -> Option<(String, super::pdf_reading::Reading)> {
        let State::Ready {
            preview,
            body: Body::Pdf(pdf),
        } = &self.state
        else {
            return None;
        };
        let local = matches!(self.place, Place::Here(Ok(_)));
        (local && self.pdf_resume.is_none() && pdf.pages.is_some())
            .then(|| (preview.path.clone(), pdf.reading(self.width)))
    }

    /// Keep where the PDF is being read, a moment after the view settles.
    fn keep_pdf_reading(&mut self, cx: &mut Context<Self>) {
        let Some((key, reading)) = self.pdf_to_keep() else {
            return;
        };
        if self.pdf_kept == Some(reading) {
            return;
        }
        self.pdf_kept = Some(reading);
        let settle = cx.background_executor().timer(PDF_SETTLE);
        self._keep_pdf = Some(cx.background_executor().spawn(async move {
            settle.await;
            super::pdf_reading::save(&key, reading);
        }));
    }

    pub fn retire(&mut self, cx: &mut Context<Self>) {
        if self.is_retired() {
            return;
        }
        // Closing the file keeps where it was read, without waiting for the view to settle.
        if let Some((key, reading)) = self.pdf_to_keep() {
            self._keep_pdf = None;
            cx.background_executor()
                .spawn(async move { super::pdf_reading::save(&key, reading) })
                .detach();
        }
        self.lifetime.retire();
        self._read = None;
        self.release_document(cx);
        self.state = State::Failed("This file view is no longer active.".into());
        self.notice = None;
        cx.notify();
    }

    fn release_document(&mut self, cx: &mut Context<Self>) {
        self.save_pdf_notes_now(cx);
        self.free_pdf_drawings(cx);
        // A rendered child or an old test/tool handle may still retain the WebView entity.
        // Explicitly dispose a CEF document owner before dropping its presentation state.
        let page = match &self.state {
            State::Ready {
                body: Body::Html { page, .. },
                ..
            }
            | State::Video(Clip::Ready { page, .. }) => Some(page.clone()),
            _ => None,
        };
        if let Some(page) = page {
            page.update(cx, |page, _| drop(page.retain()));
        }
    }

    /// A file picker or search result requests a source line, counted from one.
    pub fn open_line(&mut self, line: Option<u32>) {
        if !self.is_current() {
            return;
        }
        self.line = line;
        self.source = line.is_some();
        self.definition = None;
    }

    pub(super) fn jump_to_line(&mut self, line: u32, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        self.open_line(Some(line));
        self.place_at_line(cx);
        cx.notify();
    }

    pub(super) fn definition_position(&self) -> Option<Position> {
        self.definition
    }

    pub(super) fn jump_to_definition(&mut self, position: Position, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        self.open_line(Some(position.line.saturating_add(1)));
        self.definition = Some(position);
        self.place_at_line(cx);
        if self.source_editor().is_some() {
            self.focus_source(window, cx);
        } else {
            self.focus_source_on_load();
        }
        cx.notify();
    }

    pub(super) fn focus_source_on_load(&mut self) {
        self.focus_on_load = true;
    }

    pub(super) fn focus_source(&self, window: &mut Window, cx: &mut App) {
        if let Some(editor) = self.source_editor() {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    fn place_at_line(&self, cx: &mut Context<Self>) {
        let (Some(line), Some(editor)) = (self.line, self.source_editor()) else {
            return;
        };
        editor.update(cx, |editor, cx| {
            let fallback = Position::new(line.saturating_sub(1), 0);
            let position = self
                .definition
                .and_then(|position| server_text::editor_position(editor.text(), position))
                .unwrap_or(fallback);
            let offset = editor.text().position_to_offset(&position);
            editor.set_selected_range(offset..offset, cx);
        });
    }

    fn source_editor(&self) -> Option<&Entity<EditorState>> {
        match &self.state {
            State::Ready {
                body:
                    Body::Code { editor, .. } | Body::Markdown { source: editor, .. } | Body::Html { source: editor, .. },
                ..
            } => Some(editor),
            _ => None,
        }
    }

    pub(super) fn visible_editor(&self) -> Option<&Entity<EditorState>> {
        if self.source
            || matches!(
                &self.state,
                State::Ready {
                    body: Body::Code { .. },
                    ..
                }
            )
        {
            self.source_editor()
        } else {
            None
        }
    }

    pub(super) fn selected_code(&self, window: &Window, cx: &App) -> Option<CodeSelection> {
        let editor = self.visible_editor()?.read(cx);
        if !self.is_current() || !editor.focus_handle(cx).contains_focused(window, cx) {
            return None;
        }
        let range = editor.selected_range();
        if range.is_empty() {
            return None;
        }
        let buffer = editor.text();
        let text = buffer.slice(range.clone()).to_string();
        if text.trim().is_empty() {
            return None;
        }
        let end = buffer.offset_to_position(range.end);
        let path = self.workspace_path();
        Some(CodeSelection {
            path: path.to_owned(),
            language: super::files::language_of(path),
            first_line: buffer.offset_to_position(range.start).line + 1,
            last_line: end.line + u32::from(end.character > 0),
            text,
        })
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.source_editor()
            .expect("loaded editor")
            .update(cx, |editor, cx| editor.replace_all(text, window, cx));
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_select_source(
        &mut self,
        range: std::ops::Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.source_editor().expect("loaded editor").update(cx, |editor, cx| {
            editor.set_selected_range(range, cx);
            editor.focus(window, cx);
        });
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_buffer(&self, cx: &App) -> Option<SharedString> {
        self.source_editor().map(|editor| editor.read(cx).value())
    }

    #[cfg(test)]
    pub(super) fn fixture_caret(&self, cx: &App) -> Option<Position> {
        self.source_editor().map(|editor| editor.read(cx).cursor_position())
    }

    fn remote(&self) -> bool {
        matches!(self.place, Place::Server(_))
    }

    /// Whether an edited file saves where the session runs: its folder here, or its machine's host
    /// (`wb_file_write`).
    fn saves(&self) -> bool {
        match &self.place {
            Place::Here(folder) => folder.is_ok(),
            Place::Server(server) => server.writes(),
        }
    }

    /// Whether the file plays as a video here: a video, where the session's machine reads media (`useInlineMedia`).
    fn video(&self) -> bool {
        inline_media::media_kind(&self.path) == Some(MediaKind::Video)
            && match &self.place {
                Place::Here(_) => true,
                Place::Server(server) => server.shows_media(),
            }
    }

    /// Read the video (again), off the UI thread, and open it in a player.
    fn read_video(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        let permit = self.lifetime.next();
        self.release_document(cx);
        self.state = State::Video(Clip::Loading);
        self.notice = None;
        let path = self.path.clone();
        let valid = permit.guard();
        let read = self.video_read(path, valid, cx);
        self._read = Some(cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !permit.current() {
                    return;
                }
                this.state = State::Video(match read {
                    Err(clip) => clip,
                    Ok(file) => match url::Url::from_file_path(&file.path) {
                        Ok(url) => {
                            let size = file.path.metadata().map(|meta| meta.len()).unwrap_or_default();
                            let page = cx.new(|cx| WebView::document(url.as_str(), window, cx));
                            Clip::Ready {
                                page,
                                size,
                                _file: file,
                            }
                        }
                        Err(()) => Clip::Failed("The video could not be read.".into()),
                    },
                });
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn video_read(&mut self, path: String, valid: Guard, cx: &mut Context<Self>) -> Task<Result<VideoFile, Clip>> {
        #[cfg(test)]
        if let Some(read) = self.pending_video.take() {
            return cx
                .background_executor()
                .spawn(async move { read.await.expect("fixture video reply must be completed") });
        }
        match &self.place {
            Place::Here(Err(error)) => Task::ready(Err(Clip::Failed(error.clone().into()))),
            Place::Here(Ok(folder)) => {
                let root = folder.path.clone();
                cx.background_executor().spawn(async move {
                    if !valid() {
                        return Err(Clip::Failed("This file view is no longer active.".into()));
                    }
                    match code_media::load(code_media::Source::Here(root), path, MediaKind::Video).await {
                        Media::Video { file: Some(path), .. } => Ok(VideoFile { path, copy: false }),
                        Media::TooLarge(size) => Err(Clip::TooLarge(size)),
                        Media::Failed(error) => Err(Clip::Failed(error.into())),
                        _ => Err(Clip::Failed("The video could not be read.".into())),
                    }
                })
            }
            Place::Server(server) => {
                let server = server.clone();
                cx.background_executor().spawn(async move {
                    if !valid() {
                        return Err(Clip::Failed("This file view is no longer active.".into()));
                    }
                    let read = inline_media::read_all(&path, |offset| {
                        let server = server.clone();
                        let path = path.clone();
                        async move { server.media(&path, offset).await }
                    })
                    .await;
                    match read {
                        Err(error) => Err(Clip::Failed(error.into())),
                        Ok(Loaded::TooLarge { size }) => Err(Clip::TooLarge(size)),
                        Ok(Loaded::Ready { bytes, .. }) => {
                            if !valid() {
                                return Err(Clip::Failed("This file view is no longer active.".into()));
                            }
                            let dir = crate::paths::cache_dir().join("file-videos");
                            copy_of(&dir, &path, &bytes).map_err(|error| Clip::Failed(error.into()))
                        }
                    }
                })
            }
        }
    }

    /// Read the file (again), off the UI thread.
    fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        if self.video() {
            return self.read_video(window, cx);
        }
        let permit = self.lifetime.next();
        // A PDF read again opens where it was being read.
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &self.state
            && self.pdf_resume.is_none()
        {
            self.pdf_resume = Some(pdf.reading(self.width));
        }
        // A PDF on this computer opened without a reading state opens where it was last read.
        let stored = self.pdf_resume.is_none() && matches!(self.place, Place::Here(Ok(_)));
        self.release_document(cx);
        let was_dirty = self.dirty();
        self.state = State::Opening;
        if was_dirty {
            cx.emit(FileViewEvent::DirtyChanged);
        }
        self.notice = None;
        self.discard = None;
        let path = self.path.clone();
        let read = self.preview_read(path, permit.guard(), cx);
        self._read = Some(cx.spawn_in(window, async move |this, cx| {
            let read = read.await;
            let kept = match &read {
                Ok((preview, ..)) if stored && preview.media_type == "application/pdf" => {
                    let key = preview.path.clone();
                    cx.background_executor()
                        .spawn(async move { super::pdf_reading::load(&key) })
                        .await
                }
                _ => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if !permit.current() {
                    return;
                }
                this.state = match read {
                    Err(error) => State::Failed(error.into()),
                    Ok((mut preview, previews, bytes)) => {
                        this.previews = previews;
                        let mut body = body_of(&mut preview, bytes, window, cx);
                        if let Body::Pdf(pdf) = &mut body {
                            pdf.page = 1;
                            this.pdf_resume = this.pdf_resume.or(kept);
                            this.pdf_kept = kept;
                            if let Some(resume) = this.pdf_resume {
                                pdf.mode = resume.mode;
                                pdf.zoom = resume.zoom.valid();
                                pdf.contents.sidebar = resume.contents.valid();
                                pdf.theme = resume.theme;
                            }
                        }
                        State::Ready { preview, body }
                    }
                };
                this.load_pdf_notes(cx);
                this.place_at_line(cx);
                if std::mem::take(&mut this.focus_on_load) {
                    this.focus_source(window, cx);
                }
                this.watch_source(window, cx);
                this.connect_language_server(cx);
                if this.editable() {
                    cx.emit(FileViewEvent::Editable);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The file's machine answers again: read what failed meanwhile, and check an open editor against its file.
    pub(super) fn recover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.state {
            State::Failed(_) | State::Video(Clip::Failed(_)) => self.read(window, cx),
            State::Ready {
                body: Body::Code { local: None, .. },
                ..
            } => self.watch_source(window, cx),
            State::Ready { .. } => self.check_disk(cx),
            _ => {}
        }
    }

    fn preview_read(
        &mut self,
        path: String,
        valid: Guard,
        cx: &mut Context<Self>,
    ) -> Task<Result<(Preview, bool, Option<Vec<u8>>), String>> {
        #[cfg(any(test, feature = "test-support"))]
        if let Some(read) = self.pending_preview.take() {
            return cx.background_executor().spawn(async move {
                read.await
                    .expect("fixture preview reply must be completed")
                    .map(|(preview, previews)| (preview, previews, None))
            });
        }
        match &self.place {
            Place::Here(Err(error)) => Task::ready(Err(error.clone())),
            Place::Here(Ok(folder)) => {
                let folder = folder.clone();
                cx.background_executor().spawn(async move {
                    if !valid() {
                        return Err("This file view is no longer active.".into());
                    }
                    // An image's or PDF's bytes as read, not through base64 and back.
                    folder
                        .preview_bytes(&path)
                        .await
                        .map(|(preview, bytes)| (preview, true, bytes))
                })
            }
            Place::Server(server) => {
                let server = server.clone();
                cx.background_executor().spawn(async move {
                    if !valid() {
                        return Err("This file view is no longer active.".into());
                    }
                    server
                        .preview(&path)
                        .await
                        .map(|(preview, previews)| (preview, previews, None))
                })
            }
        }
    }

    fn copy_path(&mut self, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        let path = match &self.state {
            State::Ready { preview, .. } => preview.path.clone(),
            _ => self.path.clone(),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(path));
        self.notice = Some("Path copied.".into());
        cx.notify();
    }

    /// Open the file in its own app, a document or image format only, on this computer.
    fn open_in_app(&mut self, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        let Place::Here(Ok(folder)) = &self.place else {
            return;
        };
        match output_files::openable(&folder.path, &self.path) {
            Ok(file) => {
                if !self.is_current() {
                    return;
                }
                self.notice = None;
                cx.open_with_system(&file);
            }
            Err(error) => self.notice = Some(error.into()),
        }
        cx.notify();
    }

    /// The preview already carries the session's folder, including its selected worktree.
    fn open_in_editor(&mut self, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        let permit = self.lifetime.capture();
        let guard = permit.guard();
        let Place::Here(Ok(folder)) = &self.place else {
            return;
        };
        let preview = match &self.state {
            State::Ready { preview, .. } => Some(preview),
            _ => None,
        };
        if !can_edit(false, preview) {
            return;
        }
        let root = folder.path.clone();
        let path = self.path.clone();
        let line = self.line;
        self.notice = None;
        #[cfg(any(test, feature = "test-support"))]
        let fixture = self.editor_fixture.clone();
        let open = cx.background_executor().spawn(async move {
            #[cfg(any(test, feature = "test-support"))]
            if let Some(fixture) = fixture {
                return fixture.open(&root, &path, line, guard.as_ref());
            }
            crate::editor_choice::open_file_guarded(&root, &path, line, guard.as_ref())
        });
        cx.spawn(async move |this, cx| {
            let result = open.await;
            let _ = this.update(cx, |this, cx| {
                if !permit.current() {
                    return;
                }
                this.notice = result.err().map(Into::into);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn fixture_editor(&mut self, fixture: crate::editor_choice::Fixture) {
        self.editor_fixture = Some(fixture);
    }

    fn confirm_discard(&mut self, action: Discard, cx: &mut Context<Self>) -> bool {
        if !self.is_current() || self.local_document().is_some_and(LocalDocument::saving) {
            return false;
        }
        if self.has_unsaved_document(cx) && self.discard != Some(action) {
            self.discard = Some(action);
            cx.notify();
            return false;
        }
        true
    }

    pub(super) fn confirm_close_tab(&mut self, cx: &mut Context<Self>) -> bool {
        self.confirm_discard(Discard::CloseTab, cx)
    }

    pub(super) fn clear_discard_confirmation(&mut self, cx: &mut Context<Self>) {
        if self.discard.take().is_some() {
            cx.notify();
        }
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.is_current() {
            cx.emit(FileViewEvent::Browse);
        }
    }

    fn read_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.confirm_discard(Discard::ReadAgain, cx) {
            self.read(window, cx);
        }
    }

    fn link_opener(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&SharedString, &ClickEvent, &mut Window, &mut App) + Send + Sync + 'static {
        let this = cx.entity().downgrade();
        let current = self.path.clone();
        let guard = self.lifetime.guard();
        move |href, _, _, cx| {
            if !guard() {
                return;
            }
            match link_target(&current, href) {
                Link::Web(url) => crate::external_link::open(&url, cx),
                Link::File(path) => {
                    let _ = this.update(cx, |_, cx| cx.emit(FileViewEvent::Open(path)));
                }
                Link::Nothing => {}
            }
        }
    }
}

/// The view of a preview just read, with its media `bytes` when they came as they are (a file on this computer), else
/// decoded from the preview's base64. An image's bytes move into the image; the preview keeps none.
fn body_of(preview: &mut Preview, bytes: Option<Vec<u8>>, window: &mut Window, cx: &mut Context<FileView>) -> Body {
    if preview.status != Status::Ready {
        return Body::Nothing;
    }
    if preview.media_type == "application/pdf" {
        let Some(bytes) = bytes.or_else(|| preview.bytes()) else {
            return Body::Nothing;
        };
        preview.data = None;
        return Body::Pdf(Box::new(PdfPages {
            focus: Some(cx.focus_handle()),
            path: preview.path.clone(),
            ..PdfPages::new(Arc::new(bytes))
        }));
    }
    if preview.media_type.starts_with("image/") {
        let bytes = bytes.or_else(|| preview.bytes());
        preview.data = None;
        return Body::Image(bytes.and_then(|bytes| image_of(&preview.media_type, bytes)));
    }
    let Some(text) = preview.text.clone() else {
        return Body::Nothing;
    };
    let code = code_editor(&preview.path, text.clone().into(), window, cx);
    if preview.media_type == "text/markdown" {
        let view = cx.new(|cx| TextViewState::markdown(&text, cx));
        return Body::Markdown { view, source: code };
    }
    if preview.media_type == "text/html" {
        let page = cx.new(|cx| WebView::document(&html_url(&text), window, cx));
        return Body::Html { page, source: code };
    }
    Body::Code {
        editor: code,
        local: None,
    }
}

fn code_editor(path: &str, text: SharedString, window: &mut Window, cx: &mut Context<FileView>) -> Entity<EditorState> {
    cx.new(|cx| {
        EditorState::new(window, cx)
            .language(super::files::language_of(path))
            .line_number(true)
            .soft_wrap(false)
            .searchable(true)
            .default_value(text)
    })
}

/// An HTML file's text as the address of its read-only document (`previewHtml`).
fn html_url(text: &str) -> String {
    format!(
        "data:text/html;base64,{}",
        STANDARD.encode(output_files::preview_html(text))
    )
}

/// A server's video, copied into `dir` on this computer for the player (the app's cache). The copy goes with the
/// viewer.
fn copy_of(dir: &std::path::Path, path: &str, bytes: &[u8]) -> Result<VideoFile, String> {
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let name = file_name(path);
    let extension = name.rsplit_once('.').map(|(_, extension)| extension).unwrap_or("mp4");
    let copy = dir.join(format!("{}.{extension}", uuid::Uuid::new_v4()));
    std::fs::write(&copy, bytes).map_err(|error| error.to_string())?;
    Ok(VideoFile { path: copy, copy: true })
}

/// The image GPUI draws for `bytes`, and its pixels. None for a format GPUI does not draw (AVIF) or a raster image
/// whose header does not read: the Nexus app's web view fails on those too, and says so.
pub fn image_of(media_type: &str, bytes: Vec<u8>) -> Option<(Arc<Image>, Option<(u32, u32)>)> {
    let format = match media_type {
        "image/png" => ImageFormat::Png,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        "image/svg+xml" => ImageFormat::Svg,
        _ => return None,
    };
    let pixels = if format == ImageFormat::Svg {
        None
    } else {
        let pixels = ::image::ImageReader::new(Cursor::new(bytes.as_slice()))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())?;
        Some(pixels)
    };
    Some((Arc::new(Image::from_bytes(format, bytes)), pixels))
}

/// Where a link in a Markdown preview leads.
#[derive(Debug, PartialEq)]
enum Link {
    Web(String),
    /// A file, relative to the session's folder or absolute.
    File(String),
    Nothing,
}

/// A link in the Markdown file at `current`: a web address opens in the browser; a path opens in the viewer, from the
/// file's own folder unless absolute (`OutputLinks` in `output-links.tsx`).
fn link_target(current: &str, href: &str) -> Link {
    let href = href.trim();
    let lower = href.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        return Link::Web(href.to_string());
    }
    // Any other scheme, or an anchor in this page.
    let path = href.split(['#', '?']).next().unwrap_or_default();
    if path.is_empty() || (lower.contains("://") || (path.contains(':') && !is_drive(path))) {
        return Link::Nothing;
    }
    let path = path.strip_prefix("./").unwrap_or(path);
    if path.starts_with('/') || path.starts_with("~/") || is_drive(path) {
        return Link::File(path.to_string());
    }
    match current.rsplit_once('/') {
        Some((dir, _)) => Link::File(format!("{dir}/{path}")),
        None => Link::File(path.to_string()),
    }
}

/// `C:/` or `C:\`: a Windows path, not a scheme.
fn is_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'/' | b'\\')
}

/// The line under the header: where the file is, and its size.
fn meta(preview: &Preview, remote: bool) -> String {
    format!(
        "{}\n{}{}{}",
        preview.path,
        if remote { "Remote machine · " } else { "" },
        if preview.outside_project {
            "Outside project · "
        } else {
            ""
        },
        file_size(preview.size)
    )
}

/// What a file over the preview limit says: a PDF's limit for a PDF, the media limit for anything else.
fn too_large(remote: bool, media_type: &str) -> String {
    let limit = match (media_type, remote) {
        ("application/pdf", false) => output_files::MAX_LOCAL_PDF,
        ("application/pdf", true) => output_files::MAX_PDF,
        _ => output_files::MAX_MEDIA,
    };
    format!(
        "This file exceeds the {} MB preview limit. {}",
        limit / 1024 / 1024,
        if remote {
            "Open it on its machine."
        } else {
            "Use Open in default app to view the full file."
        }
    )
}

/// What a format with no preview says; `previews` off: the machine's Nexus is older than image and PDF previews.
fn unsupported(remote: bool, previews: bool) -> String {
    format!(
        "A preview is unavailable for this format. {}{}",
        if remote {
            "Open it on its machine."
        } else {
            "Use Open in default app to view it."
        },
        if previews {
            ""
        } else {
            " Update Nexus on this machine for image and PDF previews."
        }
    )
}

/// What a binary (a format with no preview) shows: one line, its name and size. `previews` off: the machine's Nexus is
/// older than image and PDF previews, and the line says so.
fn binary_line(preview: &Preview, previews: bool) -> String {
    format!(
        "{} · {}{}",
        file_name(&preview.path),
        file_size(preview.size),
        if previews {
            ""
        } else {
            " · Update Nexus on this machine for image and PDF previews"
        }
    )
}

/// `width` × `height` fitted to `room` across, never larger than it is (`max-width: 100%` in `outputs.css`).
fn fit(width: u32, height: u32, room: f32) -> (f32, f32) {
    let (width, height) = (width as f32, height as f32);
    if width <= 0. || room <= 0. {
        return (width, height);
    }
    let scale = (room / width).min(1.);
    (width * scale, height * scale)
}

pub(super) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// A text button, pressed or not, as the Nexus app's `link-button`s over a preview.
fn link_button(id: &'static str, label: &'static str, pressed: bool, palette: Palette) -> Stateful<Div> {
    super::chip(id, label, pressed, palette)
}

impl FileView {
    fn source_toggle(&self, palette: Palette, cx: &Context<Self>) -> AnyElement {
        h_flex()
            .flex_none()
            .gap(px(4.))
            .child(
                link_button("file-preview", "Preview", !self.source, palette).on_click(cx.listener(
                    |this, _, _, cx| {
                        if !this.is_current() {
                            return;
                        }
                        this.source = false;
                        cx.notify();
                    },
                )),
            )
            .child(
                link_button("file-source", "Source", self.source, palette).on_click(cx.listener(|this, _, _, cx| {
                    if !this.is_current() {
                        return;
                    }
                    this.source = true;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn image_view(&self, image: &Option<(Arc<Image>, Option<(u32, u32)>)>, palette: Palette) -> AnyElement {
        let Some((image, pixels)) = image else {
            return message("This image could not be displayed. Try Open in default app.", palette).into_any_element();
        };
        let room = (self.width - 2. * INSET).max(0.);
        let drawn = img(ImageSource::Image(image.clone())).with_fallback(move || {
            message("This image could not be displayed. Try Open in default app.", palette).into_any_element()
        });
        let drawn = match pixels {
            Some((width, height)) if self.zoom => drawn.w(px(*width as f32)).h(px(*height as f32)),
            Some((width, height)) => {
                let (width, height) = fit(*width, *height, room);
                drawn.w(px(width)).h(px(height))
            }
            None => drawn.max_w(px(room.max(1.))),
        };
        div()
            .flex()
            .justify_center()
            .min_w_full()
            .child(drawn.flex_none())
            .into_any_element()
    }
}

impl FileView {
    /// A video as the Nexus app's full `MediaCard`: the player over its caption, or a card while it loads or fails.
    fn video_view(&self, clip: &Clip, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let name = file_name(&self.path).to_string();
        let caption = |detail: String| {
            h_flex()
                .flex_none()
                .gap(px(6.))
                .px(px(INSET))
                .py(px(6.))
                .text_size(px(12.))
                .text_color(palette.foreground)
                .child(
                    gpui_kit::component::Icon::new(Lucide::Film)
                        .size(px(13.))
                        .text_color(palette.faint),
                )
                .child(div().min_w(px(0.)).truncate().child(name.clone()))
                .child(div().flex_none().text_color(palette.faint).child(detail))
        };
        match clip {
            Clip::Ready { page, size, .. } => v_flex()
                .flex_1()
                .min_h(px(0.))
                .child(div().flex_1().min_h(px(0.)).child(page.clone()))
                .child(caption(inline_media::size_label(*size)))
                .into_any_element(),
            Clip::Loading => caption("Loading video…".into()).into_any_element(),
            Clip::TooLarge(size) => caption(inline_media::too_large(MediaKind::Video, *size)).into_any_element(),
            Clip::Failed(error) => self.failure(error, palette, cx),
        }
    }

    /// Why the file did not open, centred in the pane as the Files tool's other notes are: an icon, a title, the path,
    /// what to do, then Try again and Back to Files.
    fn failure(&self, error: &str, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let failure = Failure::of(error, &self.path);
        let buttons = h_flex()
            .gap(px(8.))
            .mt(px(10.))
            .child(
                crate::pages::ui::primary_button("file-try-again", "Try again", palette)
                    .on_click(cx.listener(|this, _, window, cx| this.read(window, cx))),
            )
            .child(
                crate::pages::ui::button("file-failed-back", "Back to Files", palette)
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            );
        v_flex()
            .flex_1()
            .min_h(px(0.))
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .px(px(32.))
            .pb(px(40.))
            .child(
                gpui_kit::component::Icon::new(failure.icon)
                    .size(px(28.))
                    .text_color(palette.faint)
                    .mb(px(6.)),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette.foreground)
                    .child(failure.title),
            )
            .when_some(failure.path, |column, path| {
                column.child(
                    div()
                        .max_w(px(320.))
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(palette.faint)
                        .text_center()
                        .child(path),
                )
            })
            .child(
                div()
                    .max_w(px(320.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(palette.muted)
                    .text_center()
                    .child(failure.detail),
            )
            .child(buttons)
            .into_any_element()
    }
}

/// What the failed state says (`FileView::failure`), apart from its drawing so tests can read it.
#[derive(Debug, PartialEq)]
struct Failure {
    icon: Lucide,
    title: &'static str,
    /// The path asked for, when no file is there: the person checks it against the agent's reply.
    path: Option<String>,
    detail: String,
}

impl Failure {
    fn of(error: &str, path: &str) -> Self {
        if output_files::is_missing(error) {
            return Failure {
                icon: Lucide::FileSearch,
                title: "File not found",
                path: Some(path.to_string()),
                detail:
                    "The agent may not have saved it yet, or saved it in another folder. Try again once it exists, \
                         or ask the agent where it is."
                        .into(),
            };
        }
        Failure {
            icon: Lucide::CircleAlert,
            title: "This file could not open",
            path: None,
            detail: error.to_string(),
        }
    }
}

impl FileView {
    /// Draw the PDF's page for the pane's width, unless it is drawn (or being drawn) for it already.
    fn draw_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        self.release_pdf_images(window, cx);
        let permit = self.lifetime.capture();
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        // Continuous and Book draw on the canvas, through its render thread. In any layout every page image held is
        // counted, and kept under the reader's cap (`pdf_memory.rs`).
        if pdf.mode != ReadMode::OnePage {
            self.prepare_canvas(window, cx);
            self.prepare_pdf_ink(window, cx);
            self.hold_pdf_images(window, cx);
            return;
        }
        self.prepare_pdf_ink(window, cx);
        self.hold_pdf_images(window, cx);
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        // The preview's width less its padding, as the Nexus app's box less 24, and less the contents beside it.
        let width = (self.width - pdf.contents.pushes(self.width) - 2. * INSET)
            .floor()
            .max(100.);
        let ratio = window.scale_factor().clamp(1., 2.);
        let (page, count) = super::reader::shown_with(pdf.page, pdf.spread_on(width));
        let theme = pdf.theme;
        let asked = (page, count, width as u32, (ratio * 100.) as u32, theme);
        if self.width <= 0. {
            return;
        }
        if !pdf.ask(asked) {
            // Already drawn: a turn within the spread shown turns nothing over.
            if pdf.drawn.is_some() {
                pdf.leaving = None;
            }
            return;
        }
        // The worker thread would wake the test scheduler from another thread, which it refuses: tests draw each
        // turn on the executor, and `pdf_onepage`'s own test covers the worker.
        #[cfg(test)]
        let bytes = pdf.bytes.clone();
        #[cfg(test)]
        let draw = match self.pending_pdf.take() {
            Some(read) => cx
                .background_executor()
                .spawn(async move { read.await.expect("fixture PDF reply must be completed") }),
            None => cx
                .background_executor()
                .spawn(async move { super::pdf::draw_pages(bytes, page, count, width, ratio, theme) }),
        };
        #[cfg(not(test))]
        let draw = {
            let doc = pdf
                .onepage
                .get_or_insert_with(|| crate::pdf_onepage::OnePageDoc::new(pdf.bytes.clone()));
            cx.background_executor()
                .spawn(doc.draw(page, count, width, ratio, theme))
        };
        pdf._draw = Some(cx.spawn(async move |this, cx| {
            let drawn = draw.await;
            let _ = this.update(cx, |this, cx| {
                if !permit.current() {
                    return;
                }
                if let State::Ready {
                    body: Body::Pdf(pdf), ..
                } = &mut this.state
                    && pdf.asked == Some(asked)
                {
                    match drawn {
                        Ok(drawn) => {
                            pdf.pages = Some(drawn.pages);
                            let desired = this
                                .pdf_resume
                                .take()
                                .map_or(pdf.page, |resume| resume.within(drawn.pages).spot.page)
                                .clamp(1, drawn.pages.max(1));
                            if pdf.page != desired {
                                pdf.page = desired;
                                pdf.asked = None;
                                cx.notify();
                                return;
                            }
                            pdf.drawn = Some((drawn.sheets, drawn.size));
                            pdf.text = drawn.text.into();
                            pdf.glyphs = drawn.glyphs;
                            pdf.blocks = drawn.blocks;
                            pdf.links = drawn.links;
                            pdf.error = None;
                            // The pages left behind turn over onto these.
                            if let Some((from, forward)) = pdf.leaving.take() {
                                let id = pdf.flip.as_ref().map_or(0, |flip| flip.id + 1);
                                pdf.flip = Some(Flip { from, forward, id });
                                pdf._flip = Some(cx.spawn(async move |this, cx| {
                                    cx.background_executor().timer(FLIP).await;
                                    let _ = this.update(cx, |this, cx| {
                                        if let State::Ready {
                                            body: Body::Pdf(pdf), ..
                                        } = &mut this.state
                                            && pdf.flip.as_ref().is_some_and(|flip| flip.id == id)
                                        {
                                            pdf.flip = None;
                                            cx.notify();
                                        }
                                    });
                                }));
                            }
                        }
                        Err(error) => {
                            pdf.error = Some(error);
                            pdf.drawn = None;
                            pdf.leaving = None;
                            pdf.text = SharedString::default();
                        }
                    }
                    cx.notify();
                }
            });
        }));
    }

    /// Go a page (or a spread) back or forward, `step` -1 or 1.
    fn turn(&mut self, step: isize, cx: &mut Context<Self>) {
        if !self.is_current() {
            return;
        }
        let width = (self.width - 2. * INSET).floor().max(100.);
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
            && let Some(pages) = pdf.pages
        {
            let book = pdf.mode == ReadMode::Book;
            let to = super::reader::turned(pdf.page, step, pdf.spread_on(width) || book, pages);
            if let Some(canvas) = pdf.canvas.as_mut().filter(|_| pdf.mode != ReadMode::OnePage) {
                canvas.jump(to);
            } else {
                pdf.turn_from(to);
            }
            pdf.page = to;
            cx.notify();
        }
    }

    /// Show page `page` (from 1), kept within the document: a jump, which Back returns from.
    fn go_to(&mut self, page: usize, cx: &mut Context<Self>) {
        let width = self.width;
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        {
            let to = page.clamp(1, pdf.pages.unwrap_or(page).max(1));
            let from = pdf.spot(width);
            if from != super::pdf_layout::Spot::top(to) {
                pdf.history.jumped(from);
            }
            if let Some(canvas) = pdf.canvas.as_mut().filter(|_| pdf.mode != ReadMode::OnePage) {
                canvas.jump(to);
            } else {
                pdf.turn_from(to);
            }
            pdf.page = to;
            cx.notify();
        }
    }

    /// Follow a link on a PDF page: to its page, or out to the web.
    fn follow(&mut self, target: super::pdf::LinkTarget, cx: &mut Context<Self>) {
        match target {
            super::pdf::LinkTarget::Page(page) => self.go_to(page, cx),
            super::pdf::LinkTarget::Web(address) => crate::external_link::open(&address, cx),
        }
    }

    /// Go back (`back`) or forward over the jumps, to the spot each left. Answers whether there was one to go to.
    fn travel(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        let width = self.width;
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return false;
        };
        let here = pdf.spot(width);
        let to = if back {
            pdf.history.back(here)
        } else {
            pdf.history.forward(here)
        };
        let Some(to) = to else {
            return false;
        };
        pdf.show(to);
        cx.notify();
        true
    }

    /// Lay the PDF out as `mode`: the line read stays on the reading line; one page at a time shows the page shown most.
    fn set_mode(&mut self, mode: ReadMode, cx: &mut Context<Self>) {
        let width = self.width;
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
            && pdf.mode != mode
        {
            let spot = pdf.spot(width);
            pdf.mode = mode;
            pdf.asked = None;
            pdf.leaving = None;
            // The canvas draws its own pages: one page at a time lets go of its own, to draw them again if it comes
            // back (`release_pdf_images` frees them from the GPU at the next frame).
            if mode != ReadMode::OnePage {
                pdf.drawn = None;
                pdf.flip = None;
                pdf._flip = None;
            }
            if let Some(canvas) = pdf.canvas.as_mut().filter(|_| mode != ReadMode::OnePage) {
                canvas.relayout(mode == ReadMode::Book, spot);
                pdf.page = spot.page;
            }
            // One page at a time draws no tiles: the canvas's go (freed at the next frame) and stop being drawn.
            if let Some(canvas) = pdf.canvas.as_mut().filter(|_| mode == ReadMode::OnePage) {
                let tiles = canvas.tiles.take_images(&mut canvas.engine);
                canvas.retired.extend(tiles);
            }
            cx.notify();
        }
    }

    /// Colour the PDF's pages as `theme`, in every layout: the pages in view draw again in it, and the drawings in
    /// another theme are let go.
    pub(super) fn set_page_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        if pdf.theme == theme {
            return;
        }
        pdf.theme = theme;
        pdf.asked = None;
        pdf.leaving = None;
        if let Some(canvas) = pdf.canvas.as_mut() {
            canvas.retheme(theme);
        }
        cx.notify();
    }

    /// Escape in the go-to-page field: close it without jumping, and give the page the keys back. Answers whether the
    /// field was open.
    pub(super) fn close_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        if pdf.goto.take().is_none() {
            return false;
        }
        if let Some(focus) = &pdf.focus {
            window.focus(focus, cx);
        }
        cx.notify();
        true
    }

    /// Enter follows a printed label or page number. Leaving the field cancels the jump.
    fn start_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(pdf.page_name(pdf.page)));
        let subscription = cx.subscribe_in(&input, window, |this, input, event: &InputEvent, _, cx| {
            let State::Ready {
                body: Body::Pdf(pdf), ..
            } = &mut this.state
            else {
                return;
            };
            let page = match event {
                InputEvent::PressEnter { .. } => pdf.labels.resolve(&input.read(cx).value()),
                InputEvent::Blur => None,
                _ => return,
            };
            pdf.goto = None;
            if let Some(page) = page {
                this.go_to(page, cx);
            }
            cx.notify();
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        pdf.goto = Some((input, subscription));
        cx.notify();
    }

    /// Start (`start`) or extend the text selection to the glyph under `position`; `done` ends a drag. A press and a
    /// release on the same glyph select nothing; on a link, they follow it.
    fn select(
        &mut self,
        position: Point<Pixels>,
        start: bool,
        done: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        if !start && !pdf.selecting && pdf.pressed_link.is_none() {
            return;
        }
        let point = pdf.page_point(position);
        let link = point
            .and_then(|(x, y)| super::reader::link_at(&pdf.links, x, y))
            .map(|link| link.target.clone());
        let at = point.and_then(|(x, y)| {
            if start {
                super::reader::glyph_at(&pdf.glyphs, x, y)
            } else {
                pdf.blocks
                    .focus_at(&pdf.glyphs, pdf.selection.map(|(from, _)| from), x, y)
            }
        });
        if start {
            if let Some(focus) = &pdf.focus {
                window.focus(focus, cx);
            }
            pdf.pressed_link = link.clone();
            pdf.selection = at.map(|at| (at, at));
            pdf.selecting = at.is_some();
        } else if let (Some((from, _)), Some(at)) = (pdf.selection, at)
            && pdf.selecting
        {
            pdf.selection = Some((from, at));
        }
        if done {
            pdf.selecting = false;
            let dragged = pdf.selection.is_some_and(|(a, b)| a != b);
            if !dragged {
                pdf.selection = None;
            }
            let page = pdf.page.saturating_sub(1);
            let follow = pdf
                .pressed_link
                .take()
                .filter(|pressed| !dragged && link.as_ref() == Some(pressed));
            if let Some(target) = follow {
                self.follow(target, cx);
            } else if !dragged && let Some(point) = point {
                // A click on a highlight opens its popover (`pdf_passages.rs`).
                self.click_passage(page, point, position, cx);
            }
        }
        cx.notify();
    }

    /// Copy the selected text of the PDF (⌘C / Ctrl+C).
    fn copy_selection(&mut self, _: &CopyPdfText, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_pdf(false, cx);
    }

    /// Copy the selected text of the PDF with its citation on the line after it (⇧⌘C / Ctrl+Shift+C).
    fn copy_with_citation(&mut self, _: &CopyPdfCitation, _: &mut Window, cx: &mut Context<Self>) {
        self.copy_pdf(true, cx);
    }

    /// Copy the selection, with its citation when `cite`, and close the right-click menu. On the canvas a selection
    /// over pages whose text has not come yet copies once it has.
    fn copy_pdf(&mut self, cite: bool, cx: &mut Context<Self>) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        pdf.menu = None;
        let passage = if let Some(canvas) = pdf.canvas.as_mut().filter(|_| pdf.mode != ReadMode::OnePage) {
            canvas.copy(cite)
        } else {
            pdf.selected_text().map(|text| Passage {
                text,
                pages: (pdf.page, pdf.page),
                cite,
            })
        };
        if let Some(passage) = passage {
            pdf.write(passage, cx);
        }
        cx.notify();
    }

    /// A right click on the PDF opens its menu at `position`, over a selection only: a menu of nothing to copy offers
    /// nothing.
    fn open_pdf_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
        else {
            return;
        };
        if !pdf.has_selection() {
            return;
        }
        if let Some(focus) = &pdf.focus {
            window.focus(focus, cx);
        }
        pdf.menu = Some(position);
        cx.stop_propagation();
        cx.notify();
    }

    fn close_pdf_menu(&mut self, cx: &mut Context<Self>) {
        if let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &mut self.state
            && pdf.menu.take().is_some()
        {
            cx.notify();
        }
    }

    /// Whether Escape is the PDF's now: from the page, a link preview or a menu to close, a stroke being drawn to cancel
    /// (`pdf_ink.rs`), or a note's drag, typing, menu, tool or selection to end (`pdf_cards.rs`); from the page or the
    /// find field, the find bar; from the go-to-page field, the field; from the contents' filter, text to clear or a
    /// sidebar over the pages to close. The window's own Escape (leaving focus reading, putting a maximized Workbench
    /// back) waits for these.
    pub(super) fn pdf_takes_escape(&self, window: &Window, cx: &App) -> bool {
        let State::Ready {
            body: Body::Pdf(pdf), ..
        } = &self.state
        else {
            return false;
        };
        let has_keys = |input: Option<&Entity<InputState>>| {
            input.is_some_and(|input| input.read(cx).focus_handle(cx).contains_focused(window, cx))
        };
        let page = pdf
            .focus
            .as_ref()
            .is_some_and(|focus| focus.contains_focused(window, cx));
        let find = has_keys(pdf.find.field.as_ref().map(|(input, _)| input));
        let contents = &pdf.contents;
        (page
            && (self.preview_shown()
                || self.flag_preview_shown()
                || pdf.view_menu
                || pdf.menu.is_some()
                || pdf.notes.passages.open()))
            || ((page || pdf.notes.typing_focused(window, cx))
                && (pdf.notes.takes_escape() || pdf.notes.ink.takes_escape()))
            || (pdf.find.open && (page || find))
            || has_keys(pdf.goto.as_ref().map(|(input, _)| input))
            || (has_keys(contents.filter.as_ref().map(|(input, _)| input))
                && (contents.filtering() || contents.overlays(self.width)))
            || pdf_notes_list::takes_escape(pdf, self.width, window, cx)
    }

    /// Escape on the page closes the right-click menu or the View menu before it goes on (to focus reading's, say).
    /// Answers whether one was open.
    pub(super) fn close_pdf_menus(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(pdf) = self.pdf_mut() else {
            return false;
        };
        let open = pdf.menu.take().is_some() | std::mem::take(&mut pdf.view_menu);
        if open {
            cx.notify();
        }
        open
    }

    /// Esc on a PDF's page, in every layout, most local first, each step taking the key (as `apps/desktop/docs/sticky-notes.md` orders it): a drag
    /// (a stroke, a card moved or lifted), then typing in a note, then every popover at once (a passage's, a link's or a
    /// flag's preview, the page's menus, a card's menu, the desk's pile), then the markup tool in hand, then the note
    /// selected, then the find bar. The go-to-page field and the sidebar's filter take it in their own fields. Answers
    /// whether it took the key; else it goes on, to the window.
    pub(super) fn escape_on_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.cancel_ink(cx) || self.escape_note_edit(window, cx) {
            return true;
        }
        if self.close_passage_popover(cx)
            | self.close_preview(cx)
            | self.close_flag_preview(cx)
            | self.close_pdf_menus(cx)
            | self.close_note_popovers(window, cx)
        {
            return true;
        }
        if self.escape_note_tools(window, cx) {
            return true;
        }
        if self.pdf_mut().is_some_and(|pdf| pdf.find.open) {
            self.close_find(window, cx);
            return true;
        }
        false
    }
}

/// The right-click menu over a PDF selection: Copy, and Copy with citation, each with its keys.
fn pdf_menu(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Option<AnyElement> {
    use crate::shortcut_label::label;
    use crate::ui::menu::menu_item_hover;
    let at = pdf.menu?;
    let (copy_keys, cite_keys) = if cfg!(target_os = "macos") {
        ("cmd-c", "cmd-shift-c")
    } else {
        ("ctrl-c", "ctrl-shift-c")
    };
    let row = |id: &'static str, text: &'static str, keys: &str| {
        h_flex()
            .id(id)
            .debug_selector(move || id.into())
            .h(px(28.))
            .px(px(8.))
            .gap(px(12.))
            .rounded(px(6.))
            .text_size(px(13.))
            .text_color(palette.foreground)
            .cursor_pointer()
            .hover(|style| menu_item_hover(style, palette))
            .child(div().flex_1().child(text))
            .child(div().text_size(px(12.)).text_color(palette.faint).child(label(keys)))
    };
    Some(
        deferred(
            anchored().position(at).snap_to_window_with_margin(px(8.)).child(
                v_flex()
                    .id("pdf-menu")
                    .w(px(220.))
                    .p(px(4.))
                    .rounded(px(10.))
                    .floating_ground(10.0, palette.menu, false, &palette)
                    .shadow(palette.pop_shadow(palette.pop_ring()))
                    .occlude()
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_pdf_menu(cx)))
                    .child(
                        row("pdf-menu-copy", "Copy", copy_keys)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_pdf(false, cx))),
                    )
                    .child(
                        row("pdf-menu-cite", "Copy with citation", cite_keys)
                            .on_click(cx.listener(|this, _, _, cx| this.copy_pdf(true, cx))),
                    )
                    // Ask the agent about it (`pdf_ask.rs`).
                    .child(
                        row("pdf-menu-ask", "Ask agent", pdf_ask::ASK_AGENT_KEYS)
                            .on_click(cx.listener(|this, _, window, cx| this.ask_from_menu(window, cx))),
                    )
                    // Highlight it in a colour, or add a note to it (`pdf_passages.rs`).
                    .child(pdf_passages::menu_rows(palette, cx)),
            ),
        )
        .with_priority(2)
        .into_any_element(),
    )
}

/// The drawn pages, each where it sits, and the pages left behind turning over onto them (`Flip`): the
/// two-dimensional page turn, a page narrowing to its left edge or the spine and the next one opening from it,
/// darkening as it lifts.
fn sheets_layer(sheets: &[super::pdf::Sheet], (width, height): (f32, f32), flip: Option<&Flip>) -> AnyElement {
    let layer = div()
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .children(sheets.iter().map(|sheet| sheet_at(sheet, sheet.left, sheet.size.0, 0.)));
    let Some(flip) = flip else {
        return layer.into_any_element();
    };
    let (from, to, forward) = (flip.from.clone(), sheets.to_vec(), flip.forward);
    layer
        .child(div().absolute().inset_0().with_animation(
            ("pdf-flip", flip.id),
            Animation::new(FLIP).with_easing(crate::motion::standard),
            move |turning, t| turning.children(turned_over(&from, &to, forward, t)),
        ))
        .into_any_element()
}

/// A page's image at `left`, squeezed to `wide`, under a shade of `shade` black.
fn sheet_at(sheet: &super::pdf::Sheet, left: f32, wide: f32, shade: f32) -> Div {
    div()
        .absolute()
        .left(px(left))
        .top_0()
        .w(px(wide.max(0.)))
        .h(px(sheet.size.1))
        .overflow_hidden()
        .child(
            img(ImageSource::Render(sheet.image.clone()))
                .size_full()
                .object_fit(ObjectFit::Fill),
        )
        .when(shade > 0., |page| {
            page.child(div().absolute().inset_0().bg(hsla(0., 0., 0., shade)))
        })
}

/// What covers the new pages at `t` (0 to 1) of a turn from the pages `from` to `to`. A spread to a spread: going
/// forward, the old right page narrows into the spine, uncovering the new right page, then the new left page opens out
/// of the spine over the old left one; back, the same mirrored. One page: going forward, the old page folds away to its
/// left edge, uncovering the next; back, the earlier page unfolds from the left edge over it.
fn turned_over(from: &[super::pdf::Sheet], to: &[super::pdf::Sheet], forward: bool, t: f32) -> Vec<Div> {
    const SHADE: f32 = 0.28;
    if from.len() == 2 && to.len() == 2 {
        let spine = to[1].left;
        let (first_half, share) = if t < 0.5 {
            (true, 1. - 2. * t)
        } else {
            (false, 2. * t - 1.)
        };
        let shade = SHADE * (1. - share);
        return match (forward, first_half) {
            (true, true) => vec![
                sheet_at(&from[0], from[0].left, from[0].size.0, 0.),
                sheet_at(&from[1], spine, from[1].size.0 * share, shade),
            ],
            (true, false) => vec![
                sheet_at(&from[0], from[0].left, from[0].size.0, 0.),
                sheet_at(&to[0], spine - to[0].size.0 * share, to[0].size.0 * share, shade),
            ],
            (false, true) => vec![
                sheet_at(&from[1], from[1].left, from[1].size.0, 0.),
                sheet_at(&from[0], spine - from[0].size.0 * share, from[0].size.0 * share, shade),
            ],
            (false, false) => vec![
                sheet_at(&from[1], from[1].left, from[1].size.0, 0.),
                sheet_at(&to[1], spine, to[1].size.0 * share, shade),
            ],
        };
    }
    let (Some(old), Some(new)) = (from.first(), to.first()) else {
        return Vec::new();
    };
    if forward {
        vec![sheet_at(old, old.left, old.size.0 * (1. - t), SHADE * t)]
    } else {
        vec![
            sheet_at(old, old.left, old.size.0, 0.),
            sheet_at(new, new.left, new.size.0 * t, SHADE * (1. - t)),
        ]
    }
}

/// Back and forward over the PDF's jumps from the mouse's side buttons, which GPUI also makes of macOS swipe events.
/// With no jump that way, the window's own history takes them.
fn with_travel<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    let travel = |back: bool| {
        cx.listener(move |this: &mut FileView, _: &MouseDownEvent, _, cx| {
            if this.travel(back, cx) {
                cx.stop_propagation();
            }
        })
    };
    element
        .on_mouse_down(MouseButton::Navigate(NavigationDirection::Back), travel(true))
        .on_mouse_down(MouseButton::Navigate(NavigationDirection::Forward), travel(false))
}

/// ⌘[ and ⌘] over the PDF's jumps; with no jump that way the keys go on to the window's Back and Forward.
fn with_travel_keys<E: InteractiveElement>(element: E, cx: &mut Context<FileView>) -> E {
    element
        .on_action(cx.listener(|this, _: &PdfBack, _, cx| {
            if !this.travel(true, cx) {
                cx.propagate();
            }
        }))
        .on_action(cx.listener(|this, _: &PdfForward, _, cx| {
            if !this.travel(false, cx) {
                cx.propagate();
            }
        }))
}

/// "Back to page 56" floating over the pages after a jump, with the printed label: pressing it goes back, and it leaves
/// once the reader goes back.
fn back_chip(pdf: &PdfPages, palette: Palette, cx: &mut Context<FileView>) -> Option<Div> {
    let label = pdf.back_label()?;
    Some(
        h_flex()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(12.))
            .justify_center()
            .child(
                h_flex()
                    .id("pdf-back")
                    .occlude()
                    .h(px(26.))
                    .pl(px(8.))
                    .pr(px(10.))
                    .gap(px(6.))
                    .rounded(px(13.))
                    .floating_ground(13., palette.menu, true, &palette)
                    .border_1()
                    .border_color(palette.border)
                    .text_size(px(12.))
                    .text_color(palette.secondary)
                    .cursor_pointer()
                    .hover(|chip| chip.text_color(palette.foreground))
                    .child(
                        gpui_kit::component::Icon::new(Lucide::CornerUpLeft)
                            .size(px(13.))
                            .text_color(palette.icon),
                    )
                    .child(label.clone())
                    // A text label shows no tooltip; its accessible name is its words.
                    .aria_label(label)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.travel(true, cx);
                    })),
            ),
    )
}

/// Drawn PDF pages whose text can be selected (PDF reader): a drag from glyph to glyph tints one box per line,
/// ⌘C / Ctrl+C copies it, and ⇧⌘C or the right-click menu copies it with its citation. Their links show the pointing hand, and a click follows one. ← and → turn the pages; ⌘[
/// and ⌘] go back and forward over the jumps.
fn selectable_page(
    pdf: &PdfPages,
    picture: AnyElement,
    (width, height): (f32, f32),
    cx: &mut Context<FileView>,
) -> AnyElement {
    let boxes = pdf
        .selection
        .map(|(a, b)| crate::pdf_blocks::boxes(&pdf.glyphs, pdf.blocks.runs(Some(a), Some(b), pdf.glyphs.len())))
        .unwrap_or_default();
    let tint = |([left, top, right, bottom], colour): ([f32; 4], Hsla)| {
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(right - left))
            .h(px(bottom - top))
            .bg(colour)
    };
    // The find's matches on the page, under the selection.
    let found = pdf
        .find
        .tints_on(pdf.page.saturating_sub(1), &pdf.glyphs, Some(&pdf.blocks), pdf.theme);
    let found = found.into_iter().map(tint);
    let tints = boxes.into_iter().map(move |line| tint((line, pdf.theme.selection())));
    // The pages' notes, layered as on the canvas (`pdf_marks.rs`).
    let notes = pdf_marks::paint_sheets(pdf, cx);
    // Only the pointer's shape: the page's own listeners select and follow.
    let links = pdf.links.iter().enumerate().map(|(n, link)| {
        let [left, top, right, bottom] = link.rect;
        div()
            .id(("pdf-link", n))
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(right - left))
            .h(px(bottom - top))
            .cursor_pointer()
    });
    let bounds = pdf.image_bounds.clone();
    let page = div()
        .id("file-pdf-text")
        .debug_selector(|| "file-pdf-text".into())
        .key_context("PdfPage");
    let page = pdf_flags::with_note_keys(page, cx);
    let palette = cx.global::<crate::pages::Theme>().0;
    let menu = pdf_menu(pdf, palette, cx);
    let page = pdf_cards::with_note_keys(pdf_find::with_find_keys(with_travel_keys(page, cx), cx), cx);
    pdf_passages::with_passage_keys(pdf_ink::with_ink_keys(page, cx), cx)
        .when_some(pdf.focus.as_ref(), |page, focus| page.track_focus(focus))
        .on_action(cx.listener(FileView::copy_selection))
        .on_action(cx.listener(FileView::copy_with_citation))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(|this, event: &MouseDownEvent, window, cx| this.open_pdf_menu(event.position, window, cx)),
        )
        .children(menu)
        .on_action(cx.listener(|this, _: &PdfPreviousPage, _, cx| this.turn(-1, cx)))
        .on_action(cx.listener(|this, _: &PdfNextPage, _, cx| this.turn(1, cx)))
        // Escape in the order every layout keeps (`FileView::escape_on_page`); with nothing left it goes on.
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" && this.escape_on_page(window, cx) {
                cx.stop_propagation();
            }
        }))
        .relative()
        .w(px(width))
        .h(px(height))
        .flex_none()
        .cursor(CursorStyle::IBeam)
        .child(picture)
        .children(page_edge(pdf.theme).map(|edge| div().absolute().inset_0().border_1().border_color(edge)))
        .children(notes.under)
        .children(found)
        .children(notes.ink)
        .children(tints)
        .children(links)
        .children(notes.over)
        .child(
            canvas(move |painted, _, _| bounds.set(Some(painted)), |_, _, _, _| {})
                .absolute()
                .inset_0()
                .size_full(),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                this.select(event.position, true, false, window, cx)
            }),
        )
        .on_mouse_move(
            cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.select(event.position, false, false, window, cx)
            }),
        )
        .on_mouse_up(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, window, cx| this.select(event.position, false, true, window, cx)),
        )
        .on_mouse_up_out(
            MouseButton::Left,
            cx.listener(|this, event: &MouseUpEvent, window, cx| this.select(event.position, false, true, window, cx)),
        )
        .into_any_element()
}

/// The shown PDF page's text as a screen reader reads it, as the Nexus app's hidden paragraph (`sr-only`) under the
/// page: none when the page has no text.
fn page_text(text: &str) -> Option<accesskit::Node> {
    (!text.is_empty()).then(|| {
        let mut node = accesskit::Node::new(accesskit::Role::Label);
        node.set_value(text);
        node
    })
}

fn message(text: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .px(px(INSET))
        .py(px(INSET))
        .text_size(px(13.))
        .line_height(px(19.))
        .text_color(palette.foreground)
        .child(text.into())
}

impl Render for FileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = cx.global::<crate::pages::Theme>().0;
        if !self.is_current() {
            self.retire(cx);
            return message("This file view is no longer active.", palette).into_any_element();
        }
        self.draw_pdf(window, cx);
        self.keep_find_indexing(cx);
        self.keep_passages_found(cx);
        self.keep_quote_followed(cx);
        self.keep_contents_current();
        self.keep_pdf_reading(cx);
        let remote = self.remote();
        let shown_path = match &self.state {
            State::Ready { preview, .. } => preview.path.clone(),
            _ => self.path.clone(),
        };
        // Open in default app: on this computer, for any file but the project's code (the Nexus app opens that in an editor).
        let openable = !remote
            && match &self.state {
                State::Ready { preview, .. } => !is_code(preview),
                State::Video(_) => true,
                _ => false,
            };
        let editable = can_edit(
            remote,
            match &self.state {
                State::Ready { preview, .. } => Some(preview),
                _ => None,
            },
        );
        let local = self.local_document();
        let saveable = local.is_some();
        let unsaved = local.is_some_and(LocalDocument::dirty);
        let can_save_now = local.is_some_and(LocalDocument::can_save_now);
        let title = if saveable {
            self.workspace_path()
        } else {
            file_name(&shown_path)
        };
        // Focus reading leaves the PDF alone: no header, no line under it.
        let focused = self.focus_reading();
        let header = h_flex()
            .debug_selector(|| "file-header".into())
            .flex_none()
            .h(px(36.))
            .pl(px(INSET - 6.))
            .pr(px(INSET - 6.))
            .gap(px(2.))
            .child(
                icon_button("file-back", Lucide::ArrowLeft, palette)
                    .aria_label("Back to Files")
                    .on_click(cx.listener(|this, _, _, cx| this.back(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(12.))
                    .font_family(crate::tokens::CODE_FONT)
                    .text_color(palette.foreground)
                    .when(saveable || self.tabbed.is_none(), |label| {
                        label
                            .child(title.to_string())
                            .when(unsaved && self.tabbed.is_none(), |label| label.child(" •"))
                    }),
            )
            .when(can_save_now, |header| {
                header.child(
                    icon_button("file-save", Lucide::Save, palette)
                        .tip_icon("Save")
                        .on_click(cx.listener(|this, _, window, cx| this.save(&SaveFile, window, cx))),
                )
            })
            .when(
                matches!(
                    &self.state,
                    State::Ready { preview, body: Body::Markdown { .. } | Body::Html { .. } }
                        if preview.status == Status::Ready
                ),
                |header| header.child(self.source_toggle(palette, cx)),
            )
            .children(self.format_button(palette, cx))
            .children(self.completion_button(palette, cx))
            .child(
                icon_button("file-copy-path", Lucide::Copy, palette)
                    .tip_icon("Copy file path")
                    .on_click(cx.listener(|this, _, _, cx| this.copy_path(cx))),
            )
            .child(
                icon_button("file-read-again", Lucide::RotateCw, palette)
                    .tip_icon("Read again")
                    .on_click(cx.listener(|this, _, window, cx| this.read_again(window, cx))),
            )
            .when(editable, |header| {
                header.child(
                    icon_button("file-open-editor", Lucide::SquarePen, palette)
                        .tip_icon("Open in editor")
                        .on_click(cx.listener(|this, _, _, cx| this.open_in_editor(cx))),
                )
            })
            .when(openable, |header| {
                header.child(
                    icon_button("file-open-app", Lucide::ArrowUpRight, palette)
                        .tip_icon("Open in default app")
                        .on_click(cx.listener(|this, _, _, cx| this.open_in_app(cx))),
                )
            });
        let faint = |text: String| {
            div()
                .flex_none()
                .px(px(INSET))
                .pb(px(6.))
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(palette.faint)
                .child(text)
        };
        let mut column = v_flex()
            .size_full()
            .when(saveable, |column| {
                column
                    .key_context("FileView")
                    .on_action(cx.listener(Self::save))
                    .on_action(cx.listener(Self::format))
            })
            .when(!focused, |column| column.child(header));
        let preview = match &self.state {
            State::Opening => {
                return column
                    .child(faint(format!("Opening {}…", file_name(&self.path))))
                    .into_any_element();
            }
            State::Failed(error) => {
                let error = error.clone();
                return column.child(self.failure(&error, palette, cx)).into_any_element();
            }
            State::Ready { preview, body } => (preview, body),
            State::Video(clip) => return column.child(self.video_view(clip, palette, cx)).into_any_element(),
        };
        let (preview, body) = preview;
        // A binary is one line, its name and size: no meta above it.
        if preview.status == Status::Unsupported {
            return column
                .child(message(binary_line(preview, self.previews), palette))
                .into_any_element();
        }
        if !saveable && !focused {
            column = column.child(faint(meta(preview, remote)));
        }
        let notice = match self.discard {
            Some(Discard::CloseTab) => Some("Unsaved changes. Close this tab again to discard them."),
            Some(Discard::ReadAgain) => Some("Unsaved changes. Select Read again to discard them."),
            None => self.notice.as_deref(),
        };
        if let Some(notice) = notice {
            column = column.child(faint(notice.into()));
        }
        if let Some(notice) = local.and_then(LocalDocument::disk_notice) {
            let held = local.is_some_and(LocalDocument::holds_change);
            column = column.child(faint(notice.into())).child(
                h_flex()
                    .flex_none()
                    .px(px(INSET - 4.))
                    .pb(px(6.))
                    .gap(px(4.))
                    // The overlap prompt: the person's text is never overwritten without one of these.
                    .when(held, |actions| {
                        actions
                            .child(
                                link_button("file-keep-yours", "Keep yours", false, palette)
                                    .debug_selector(|| "file-keep-yours".into())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_held(Resolve::KeepYours, window, cx)
                                    })),
                            )
                            .child(
                                link_button("file-take-theirs", "Take the agent's", false, palette)
                                    .debug_selector(|| "file-take-theirs".into())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_held(Resolve::TakeTheirs, window, cx)
                                    })),
                            )
                            .child(
                                link_button("file-keep-both", "Keep both", false, palette)
                                    .debug_selector(|| "file-keep-both".into())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_held(Resolve::KeepBoth, window, cx)
                                    })),
                            )
                    })
                    .child(
                        link_button("file-check-disk", "Check disk", false, palette)
                            .debug_selector(|| "file-check-disk".into())
                            .on_click(cx.listener(|this, _, _, cx| this.check_disk(cx))),
                    )
                    .when(unsaved, |actions| {
                        actions.child(
                            link_button("file-copy-draft", "Copy draft", false, palette)
                                .debug_selector(|| "file-copy-draft".into())
                                .on_click(cx.listener(|this, _, _, cx| this.copy_draft(cx))),
                        )
                    }),
            );
        }
        if let Some(strip) = self.bring_in_strip(palette, cx) {
            column = column.child(strip);
        }
        if let Some(notice) = self.completion_status(cx) {
            column = column.child(faint(notice.into()));
        }
        if local.is_some_and(|local| local.formatting.is_some()) {
            column = column.child(faint("Formatting…".into()));
        }
        match preview.status {
            Status::TooLarge => {
                return column
                    .child(message(too_large(remote, &preview.media_type), palette))
                    .into_any_element();
            }
            Status::Unsupported => {
                return column
                    .child(message(binary_line(preview, self.previews), palette))
                    .into_any_element();
            }
            Status::Ready => {}
        }
        if preview.truncated {
            column = column.child(faint("Only the first 1 MB is shown.".into()));
        }
        let actions = |row: Div| row.flex_none().px(px(INSET - 4.)).pb(px(6.)).gap(px(4.));
        let entity = cx.entity().downgrade();
        // The preview's width, for an image to fit.
        let measure = canvas(
            move |bounds, _, cx| {
                let width = f32::from(bounds.size.width);
                let _ = entity.update(cx, |this, cx| {
                    if (this.width - width).abs() > 0.5 {
                        this.width = width;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let scroller = |id: &'static str| div().id(id).relative().flex_1().min_h(px(0.)).overflow_scroll();
        let content: AnyElement = match body {
            Body::Nothing => message(unsupported(remote, self.previews), palette).into_any_element(),
            Body::Image(image) => {
                column = column.child(
                    actions(h_flex()).child(
                        link_button(
                            "file-zoom",
                            if self.zoom { "Fit image" } else { "Actual size" },
                            self.zoom,
                            palette,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.is_current() {
                                return;
                            }
                            this.zoom = !this.zoom;
                            cx.notify();
                        })),
                    ),
                );
                scroller("file-image")
                    .child(measure)
                    .child(div().p(px(INSET)).child(self.image_view(image, palette)))
                    .into_any_element()
            }
            Body::Markdown { view, source } => {
                if self.source {
                    code_view(source, true, palette)
                } else {
                    scroller("file-markdown")
                        .child(
                            div()
                                .px(px(INSET))
                                .py(px(INSET))
                                .text_size(px(14.))
                                .line_height(px(22.))
                                .child(crate::ui::prose::prose(
                                    crate::external_link::text_view(view)
                                        .selectable(true)
                                        .on_link_click(self.link_opener(cx)),
                                    palette,
                                )),
                        )
                        .into_any_element()
                }
            }
            Body::Html { page, source } => {
                column = column.child(faint("Read-only HTML · embedded assets only".into()));
                if self.source {
                    code_view(source, true, palette)
                } else {
                    div().flex_1().min_h(px(0.)).child(page.clone()).into_any_element()
                }
            }
            Body::Code { editor, .. } => code_view(editor, !saveable, palette),
            Body::Pdf(pdf) => {
                let page = pdf.page;
                if let Some(error) = &pdf.error {
                    column = column.child(message(format!("This PDF could not be displayed. {error}"), palette));
                }
                let pane = self.width;
                // PDF reader: the toolbar over the top of the pages, fitted to the pane's room by its longest page
                // field. The Workbench's own Expand button gives the page the window.
                let field = {
                    let words = pdf.widest_indicator();
                    let run = window.text_style().to_run(words.len());
                    let line = window.text_system().shape_line(words.into(), px(12.), &[run], None);
                    f32::from(line.width)
                };
                let toolbar = pdf_toolbar::toolbar(pdf, self.pdf_focus.get(), pane, field, palette, cx);
                if pdf.mode != ReadMode::OnePage {
                    let pages = pdf_canvas::element(pdf, Empty, palette, cx);
                    return column
                        .child(pdf_contents::beside_pages(
                            pdf, measure, pages, toolbar, pane, palette, cx,
                        ))
                        .into_any_element();
                }
                // While the next pages draw, the ones left behind stay on screen.
                let leaving = pdf.leaving.as_ref().map(|(sheets, _)| {
                    let size = sheets.iter().fold((0f32, 0f32), |(wide, high), sheet| {
                        (wide + sheet.size.0, high.max(sheet.size.1))
                    });
                    (sheets.clone(), size)
                });
                let shown = pdf.drawn.clone().or(leaving).map(|(sheets, (width, height))| {
                    let picture = sheets_layer(&sheets, (width, height), pdf.flip.as_ref());
                    selectable_page(pdf, picture, (width, height), cx)
                });
                let text = pdf.text.clone();
                let area = div()
                    .relative()
                    .flex_1()
                    .min_w(px(0.))
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    // Light keeps the pane's own ground, as before themes.
                    .when(pdf.theme != Theme::Light, |area| {
                        area.bg(page_ground(pdf.theme, palette))
                    });
                let pages = scroller("file-pdf").child(
                    div()
                        .id("file-pdf-page")
                        .role(accesskit::Role::Image)
                        .aria_label(format!("PDF page {}", pdf.page_name(page)))
                        .a11y_synthetic_children(move |builder| {
                            if let Some(node) = page_text(&text) {
                                builder.push_child(builder.synthetic_node_id("text"), node);
                            }
                        })
                        .p(px(INSET))
                        // The page starts below the toolbar, which lies over the scroller's top.
                        .pt(px(pdf_toolbar::TOOLBAR + INSET))
                        .flex()
                        .justify_center()
                        .min_w_full()
                        .children(shown),
                );
                let chip = back_chip(pdf, palette, cx);
                let room = (pane - pdf.contents.pushes(pane), 600.);
                let bar = pdf_find::find_bar(pdf, room, palette, cx);
                // The view's own marks over the page, as on the canvas (`pdf_marks.rs`).
                let view_marks = pdf_marks::paint_view(pdf, room, cx);
                let area = area.child(pages).children(view_marks).children(chip).children(bar);
                let area = with_travel(area, cx).into_any_element();
                pdf_contents::beside_pages(pdf, measure, area, toolbar, pane, palette, cx)
            }
        };
        column
            .child(content)
            .children(local.and_then(|local| local.git.as_ref()?.render(palette)))
            .into_any_element()
    }
}

fn code_view(editor: &Entity<EditorState>, readonly: bool, palette: Palette) -> AnyElement {
    div()
        .id("file-code")
        .debug_selector(|| "file-code".into())
        .flex_1()
        .min_h(px(0.))
        .child(
            Editor::new(editor)
                .readonly(readonly)
                .size_full()
                .appearance(false)
                .font_family(crate::tokens::CODE_FONT)
                .text_size(px(13.))
                .line_height(px(18.))
                .text_color(palette.foreground),
        )
        .into_any_element()
}

/// Text of the project that is not Markdown or HTML: the Nexus app offers an editor for it, not Open in default app.
fn is_code(preview: &Preview) -> bool {
    preview.text.is_some()
        && preview.media_type != "text/markdown"
        && preview.media_type != "text/html"
        && !preview.outside_project
}

/// Open in editor: only a local code file opens in this computer's editor; documents keep Open in default app.
fn can_edit(remote: bool, preview: Option<&Preview>) -> bool {
    !remote && preview.is_some_and(is_code)
}

/// Edited and saved in place: the project's code, read whole, here or on the session's machine (`wb_file_write`,
/// when its host takes it). A truncated read would cut it short.
fn can_save(preview: &Preview) -> bool {
    is_code(preview) && !preview.truncated
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn a_missing_file_says_not_found_with_its_path_and_other_errors_say_themselves() {
        let missing = Failure::of(output_files::MISSING, ".nexus/artifacts/demo.gif");
        assert_eq!(missing.title, "File not found");
        assert_eq!(missing.icon, Lucide::FileSearch);
        assert_eq!(missing.path.as_deref(), Some(".nexus/artifacts/demo.gif"));
        assert!(!missing.detail.contains("missing or has moved"));
        let denied = "The operating system denied access to this file. Check its permissions and try again.";
        let other = Failure::of(denied, "a.md");
        assert_eq!(other.title, "This file could not open");
        assert_eq!((other.path, other.detail.as_str()), (None, denied));
    }

    #[test]
    fn editor_action_is_for_local_project_text_only() {
        let mut preview = Preview {
            path: "/project with spaces/src/nested file.rs".into(),
            media_type: "text/plain".into(),
            size: 10,
            outside_project: false,
            text: Some("fn main() {}".into()),
            data: None,
            truncated: false,
            status: Status::Ready,
            offset: None,
        };
        assert!(can_edit(false, Some(&preview)));
        assert!(!can_edit(true, Some(&preview)), "remote paths stay on their machine");
        assert!(!can_edit(false, None), "loading and failed reads have no action");
        preview.outside_project = true;
        assert!(!can_edit(false, Some(&preview)));
        preview.outside_project = false;
        for media_type in ["text/markdown", "text/html"] {
            preview.media_type = media_type.into();
            assert!(!can_edit(false, Some(&preview)), "documents open in their own app");
        }
        preview.media_type = "image/png".into();
        preview.text = None;
        assert!(!can_edit(false, Some(&preview)));
        preview.media_type = "text/plain".into();
        preview.text = Some(String::new());
        assert!(can_edit(false, Some(&preview)), "empty source files remain editable");
        assert!(can_save(&preview), "here or on its machine, through its host");
        preview.truncated = true;
        assert!(!can_save(&preview), "saving a truncated read would cut the file short");
        assert!(
            can_edit(false, Some(&preview)),
            "an outside editor still opens it whole"
        );
    }

    #[test]
    fn local_pdf_limit_message_distinguishes_remote_previews() {
        assert_eq!(
            too_large(false, "application/pdf"),
            "This file exceeds the 4096 MB preview limit. Use Open in default app to view the full file."
        );
        assert_eq!(
            too_large(true, "application/pdf"),
            "This file exceeds the 64 MB preview limit. Open it on its machine."
        );
    }

    #[test]
    fn the_messages_are_the_nexus_desktop() {
        assert_eq!(
            too_large(false, "image/png"),
            "This file exceeds the 16 MB preview limit. Use Open in default app to view the full file."
        );
        assert_eq!(
            too_large(true, "image/png"),
            "This file exceeds the 16 MB preview limit. Open it on its machine."
        );
        assert_eq!(
            unsupported(false, true),
            "A preview is unavailable for this format. Use Open in default app to view it."
        );
        assert_eq!(
            unsupported(true, false),
            "A preview is unavailable for this format. Open it on its machine. Update Nexus on this machine for image and PDF previews."
        );
        let preview = Preview {
            path: "/p/a.md".into(),
            media_type: "text/markdown".into(),
            size: 2048,
            outside_project: true,
            text: Some(String::new()),
            data: None,
            truncated: false,
            status: Status::Ready,
            offset: None,
        };
        assert_eq!(meta(&preview, true), "/p/a.md\nRemote machine · Outside project · 2 KB");
    }

    /// "binary" is one of the editor's states: a binary shows as one line, its name and size.
    #[test]
    fn a_binary_is_one_line_with_its_name_and_size() {
        let preview = Preview {
            path: "/p/assets/blob.bin".into(),
            media_type: "application/octet-stream".into(),
            size: 2048,
            outside_project: false,
            text: None,
            data: None,
            truncated: false,
            status: Status::Unsupported,
            offset: None,
        };
        let line = binary_line(&preview, true);
        assert_eq!(line, "blob.bin · 2 KB");
        assert!(!line.contains('\n'));
        assert!(!binary_line(&preview, false).contains('\n'));
    }

    #[test]
    fn markdown_links_open_files_from_the_files_folder_and_web_pages_in_the_browser() {
        assert_eq!(link_target("docs/a.md", "b.md"), Link::File("docs/b.md".into()));
        assert_eq!(
            link_target("docs/a.md", "./img/c.png#x"),
            Link::File("docs/img/c.png".into())
        );
        assert_eq!(link_target("a.md", "../b.md"), Link::File("../b.md".into()));
        assert_eq!(link_target("docs/a.md", "/etc/hosts"), Link::File("/etc/hosts".into()));
        assert_eq!(
            link_target("docs/a.md", "https://nexus.xyz"),
            Link::Web("https://nexus.xyz".into())
        );
        assert_eq!(link_target("docs/a.md", "#usage"), Link::Nothing);
        assert_eq!(link_target("docs/a.md", "javascript:alert(1)"), Link::Nothing);
        assert_eq!(link_target("docs/a.md", "C:/x.md"), Link::File("C:/x.md".into()));
    }

    #[test]
    fn html_opens_as_the_nexus_desktop_read_only_document() {
        let url = html_url("<p>é</p>");
        let data = url.strip_prefix("data:text/html;base64,").expect("a data address");
        let page = String::from_utf8(STANDARD.decode(data).expect("base64")).expect("UTF-8");
        assert_eq!(page, output_files::preview_html("<p>é</p>"));
    }

    #[test]
    fn a_servers_video_copy_goes_with_the_viewer_and_the_sessions_own_file_stays() {
        let dir = std::env::temp_dir().join(format!("nexus-file-view-{}", uuid::Uuid::new_v4()));
        let copy = copy_of(&dir, "out/flow.webm", &[1, 2, 3]).expect("copy the video");
        let path = copy.path.clone();
        assert_eq!(path.extension().and_then(|e| e.to_str()), Some("webm"));
        assert_eq!(std::fs::read(&path).expect("read the copy"), [1, 2, 3]);
        drop(copy);
        assert!(!path.exists());
        let _ = std::fs::remove_dir(&dir);
        let own = std::env::temp_dir().join(format!("nexus-file-view-{}.webm", uuid::Uuid::new_v4()));
        std::fs::write(&own, [1]).expect("write the video");
        drop(VideoFile {
            path: own.clone(),
            copy: false,
        });
        assert!(own.exists());
        let _ = std::fs::remove_file(own);
    }

    #[test]
    fn the_pdf_page_line_reads_as_the_nexus_desktop() {
        let mut pdf = PdfPages::new(Arc::default());
        assert_eq!(pdf.indicator(), "Page 1 of …");
        pdf.page = 2;
        pdf.pages = Some(5);
        assert_eq!(pdf.indicator(), "Page 2 of 5");
    }

    #[test]
    fn a_state_saved_with_only_the_pdf_page_still_loads_and_opens_at_that_pages_top() {
        let old: FileViewState = serde_json::from_str(r#"{ "path": "book.pdf", "pdf_page": 120 }"#).unwrap();
        assert_eq!(
            (old.path.as_str(), old.pdf_page, old.pdf),
            ("book.pdf", Some(120), None)
        );
        let reading = old.pdf_reading().unwrap();
        assert_eq!(reading.spot, super::super::pdf_layout::Spot::top(120));
        assert_eq!(reading.mode, ReadMode::Continuous);
        assert_eq!(reading.zoom, super::super::pdf_layout::Zoom::FitWidth);
        let empty: FileViewState = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, FileViewState::default());
        assert_eq!(empty.pdf_reading(), None);
    }

    #[test]
    fn a_pdfs_full_reading_state_round_trips() {
        let state = FileViewState {
            path: "book.pdf".into(),
            pdf_page: Some(134),
            pdf: Some(super::super::pdf_reading::Reading {
                spot: super::super::pdf_layout::Spot { page: 134, down: 0.375 },
                zoom: super::super::pdf_layout::Zoom::Scale(1.5),
                mode: ReadMode::Book,
                contents: super::super::pdf_reading::Sidebar {
                    open: true,
                    width: 300.,
                },
                theme: Theme::Dark,
            }),
            ..Default::default()
        };
        let text = serde_json::to_string(&state).unwrap();
        let back: FileViewState = serde_json::from_str(&text).unwrap();
        assert_eq!(back, state);
        assert_eq!(back.pdf_reading(), state.pdf);
    }

    #[test]
    fn turning_the_pdf_page_forgets_the_last_pages_text_until_the_new_one_draws() {
        let mut pdf = PdfPages {
            pages: Some(2),
            text: "Quarterly report".into(),
            asked: Some((1, 1, 400, 100, Theme::Light)),
            selection: Some((0, 3)),
            ..PdfPages::new(Arc::new(Vec::new()))
        };
        assert!(!pdf.ask((1, 1, 400, 100, Theme::Light)));
        assert_eq!(pdf.text.as_ref(), "Quarterly report");
        assert!(pdf.ask((2, 1, 400, 100, Theme::Light)));
        assert_eq!(pdf.text.as_ref(), "");
        assert!(pdf.drawn.is_none() && pdf.error.is_none() && pdf.selection.is_none());
        // Two pages side by side are another drawing, and so is the same page in another theme.
        assert!(pdf.ask((2, 2, 400, 100, Theme::Light)));
        assert!(pdf.ask((2, 2, 400, 100, Theme::Sepia)));
    }

    /// A drawn page's image, one blank pixel.
    fn blank_page() -> Arc<RenderImage> {
        Arc::new(RenderImage::new(vec![::image::Frame::new(::image::RgbaImage::new(
            1, 1,
        ))]))
    }

    #[test]
    fn a_turn_keeps_the_pages_shown_to_turn_them_over_and_a_turn_to_the_same_page_keeps_none() {
        let sheet = super::super::pdf::Sheet {
            page: 4,
            image: blank_page(),
            size: (300., 400.),
            left: 0.,
            scale: 0.5,
        };
        let mut pdf = PdfPages {
            page: 4,
            pages: Some(9),
            drawn: Some((vec![sheet], (300., 400.))),
            ..PdfPages::new(Arc::new(Vec::new()))
        };
        pdf.turn_from(4);
        assert!(pdf.leaving.is_none());
        pdf.turn_from(5);
        assert!(
            pdf.leaving
                .as_ref()
                .is_some_and(|(sheets, forward)| sheets[0].page == 4 && *forward)
        );
        pdf.turn_from(2);
        assert!(pdf.leaving.as_ref().is_some_and(|(_, forward)| !forward));
    }

    #[test]
    fn a_turn_over_a_spread_covers_the_new_pages_with_the_old_ones_until_half_way() {
        let sheet = |page: usize, left: f32| super::super::pdf::Sheet {
            page,
            image: blank_page(),
            size: (300., 400.),
            left,
            scale: 0.5,
        };
        let (from, to) = ([sheet(14, 0.), sheet(15, 300.)], [sheet(16, 0.), sheet(17, 300.)]);
        // Forward: the old left page and the old right page narrowing into the spine; then the new left page opening.
        assert_eq!(turned_over(&from, &to, true, 0.25).len(), 2);
        assert_eq!(turned_over(&from, &to, true, 0.75).len(), 2);
        // One page back: the old page stays under the earlier one unfolding.
        assert_eq!(turned_over(&from[..1], &to[..1], false, 0.5).len(), 2);
        assert_eq!(turned_over(&from[..1], &to[..1], true, 0.5).len(), 1);
    }

    #[test]
    fn a_one_page_selection_leaves_out_the_margin_note() {
        use crate::pdf::tests::{pdf_pages, read_pages};
        use crate::pdf_blocks::tests::{PARA, at, margin_page};
        let (g, _, _) = read_pages(pdf_pages(&[&margin_page()])).pop().unwrap();
        let pdf = PdfPages {
            selection: Some((at(&g, "Alpha"), at(&g, PARA[3]) + PARA[3].len() - 1)),
            blocks: Arc::new(crate::pdf_blocks::Blocks::of(&g)),
            glyphs: Arc::new(g),
            mode: ReadMode::OnePage,
            ..PdfPages::new(Arc::new(Vec::new()))
        };
        assert_eq!(pdf.selected_text(), Some(PARA.join(" ")));
    }

    #[test]
    fn a_finished_selection_of_two_glyphs_or_more_gives_its_text() {
        let glyph = |text: &str, left: f32| super::super::pdf::PageGlyph {
            text: text.into(),
            rect: [left, 0., left + 10., 12.],
            em: 12.,
        };
        let mut pdf = PdfPages {
            glyphs: Arc::new(vec![glyph("R", 0.), glyph("e", 10.), glyph("L", 30.), glyph("U", 40.)]),
            selection: Some((0, 3)),
            selecting: true,
            mode: ReadMode::OnePage,
            ..PdfPages::new(Arc::new(Vec::new()))
        };
        assert_eq!(pdf.selected_text(), None, "not while the button is down");
        pdf.selecting = false;
        assert_eq!(pdf.selected_text().as_deref(), Some("Re LU"));
        pdf.selection = Some((2, 2));
        assert_eq!(pdf.selected_text(), None, "one glyph is no selection");
    }

    #[test]
    fn a_screen_reader_reads_the_pdf_pages_text_and_nothing_for_a_page_without_text() {
        let node = page_text("Quarterly report Revenue grew").expect("a node");
        assert_eq!(node.role(), accesskit::Role::Label);
        assert_eq!(node.value(), Some("Quarterly report Revenue grew"));
        assert!(page_text("").is_none());
    }

    #[test]
    fn an_image_fits_the_pane_and_never_grows() {
        assert_eq!(fit(1000, 500, 400.), (400., 200.));
        assert_eq!(fit(100, 50, 400.), (100., 50.));
    }

    #[test]
    fn gpui_draws_the_nexus_desktop_image_formats_but_avif() {
        let mut png = Vec::new();
        ::image::RgbaImage::new(3, 2)
            .write_to(&mut Cursor::new(&mut png), ::image::ImageFormat::Png)
            .expect("encode a PNG");
        let (_, pixels) = image_of("image/png", png).expect("a PNG draws");
        assert_eq!(pixels, Some((3, 2)));
        assert!(image_of("image/png", b"not a png".to_vec()).is_none());
        assert!(image_of("image/avif", vec![0; 8]).is_none());
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#.to_vec();
        assert_eq!(image_of("image/svg+xml", svg).map(|(_, pixels)| pixels), Some(None));
    }
}

#[cfg(test)]
mod retention_tests;

#[cfg(test)]
mod pdf_escape_tests;

#[cfg(test)]
mod pdf_speed_tests;

#[cfg(test)]
mod corpus_tests;

#[cfg(test)]
#[path = "pdf_notes_recovery_tests.rs"]
mod pdf_notes_recovery_tests;
