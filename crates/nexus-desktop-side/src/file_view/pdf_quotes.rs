//! Following a checked citation back to its quote. An agent's answer cites the book as `[p.N: "exact words"]`
//! (`pdf_citation_check.rs`); once the answer has finished, each citation is shown for what the check made of it:
//!
//! - verified: a link, `nexus-pdf://open?path=…&page=…&quote=…`, that opens the PDF at the quote;
//! - check on the page: a link to the page alone and a small "check on the page" marker after it;
//! - not found: a warning marker and no link.
//!
//! The links are made when the answer is drawn (`render_citations`): the stored answer is never rewritten, and a
//! model that writes such a link itself gets nothing from it (`ui::cited_answers` follows only links the app made).
//!
//! Following a link is `FileView::goto_quote(page, quote)`: the history-aware jump to the page (Back says "Back to
//! page N"), then the quote's glyphs are located over the page's find index and flashed (`pdf_flash.rs`): a tint that
//! fades in and out, never a selection. A link from a "check on the page" citation (`goto_check`) outlines the place
//! the words most nearly are, else the page. The jump happens as soon as the PDF is read; the flash when the page's
//! text is indexed and drawn.
//!
//! In a drawn answer, a paragraph with no verified citation in it reads as the model's own: it is drawn as a block
//! quote, which the answer's views give a muted bar at the left, and the answer ends with a line saying what the bar
//! means (`render_citations`). Verified quotes, and the paragraphs that hold them, stay as they are. PROVISIONAL.

use std::ops::Range;

use super::super::pdf_anchor::DocText;
use super::super::pdf_citation_check::{self, Citation, State as Checked};
use super::pdf_flash::{Look, Where, locate_on_page};
use super::pdf_passages::Span;
use super::*;

/// The scheme of a link to a quote in a PDF.
pub const SCHEME: &str = "nexus-pdf";
/// What follows a citation that only the page can settle. PROVISIONAL.
const CHECK_MARKER: &str = " *(check on the page)*";
/// What stands before and after a citation found nowhere in the PDF. PROVISIONAL.
const WARNING_MARKER: &str = "\u{26a0}\u{fe0e} ";
const NOT_FOUND_MARKER: &str = " *(not found in the PDF)*";
/// What ends an answer that has paragraphs drawn as the model's own, saying what their bar means. PROVISIONAL.
const OWN_WORDS_LEGEND: &str =
    "*A paragraph with a bar is the model's own words: no quote in it was checked against the PDF.*";
/// How long a checked answer waits for a PDF to open and index, and how often it looks. PROVISIONAL.
pub(crate) const MOST_WAIT: std::time::Duration = std::time::Duration::from_secs(600);
pub(crate) const POLL: std::time::Duration = std::time::Duration::from_millis(500);

/// A link to a place in a PDF: its path as the answer's side named it, a file page (from 1), the quote, and whether
/// the quote is only to be looked for on the page (`check`: the citation was not verified).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteLink {
    pub path: String,
    pub page: usize,
    pub quote: Option<String>,
    pub check: bool,
}

impl QuoteLink {
    /// The link as markdown carries it.
    pub fn href(&self) -> String {
        let mut href = format!("{SCHEME}://open?path={}&page={}", encode(&self.path), self.page);
        if let Some(quote) = &self.quote {
            href.push_str("&quote=");
            href.push_str(&encode(quote));
        }
        if self.check {
            href.push_str("&check=1");
        }
        href
    }

    /// The link `href` is, if it is one of ours.
    pub fn parse(href: &str) -> Option<Self> {
        let query = href.strip_prefix(SCHEME)?.strip_prefix("://open?")?;
        let (mut path, mut page, mut quote, mut check) = (None, None, None, false);
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=')?;
            match key {
                "path" => path = Some(decode(value)?),
                "page" => page = value.parse().ok().filter(|page| *page >= 1),
                "quote" => quote = Some(decode(value)?),
                "check" => check = value == "1",
                _ => {}
            }
        }
        Some(Self {
            path: path.filter(|path| !path.is_empty())?,
            page: page?,
            quote: quote.filter(|quote| !quote.trim().is_empty()),
            check,
        })
    }
}

/// The PDF an Ask draft names (`PDF: <path>` on a line of its own), in the text of a message that holds one.
pub fn ask_path(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("PDF: "))
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_string)
}

/// Whether `href` is a link to a quote in a PDF.
pub fn is_quote_link(href: &str) -> bool {
    href.get(..SCHEME.len() + 3)
        .is_some_and(|start| start.eq_ignore_ascii_case("nexus-pdf://"))
}

fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = text.get(at + 1..at + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `answer` as it is drawn once `citations` (from `pdf_citation_check::check` on it) are known: a verified citation a
/// link to its quote, one only the page can settle a link to the page (and its quote, to look for there) and a marker,
/// one found nowhere a warning. A paragraph with no verified citation in it is drawn as the model's own (`own_words`).
/// The answer itself is not changed.
pub fn render_citations(answer: &str, path: &str, citations: &[Citation]) -> String {
    let mut blocks = blocks(answer);
    // A citation that runs over a blank line keeps its paragraphs together.
    for citation in citations {
        let Some(at) = blocks.iter().position(|block| block.contains(&citation.at.start)) else {
            continue;
        };
        while blocks[at].end < citation.at.end && at + 1 < blocks.len() {
            let next = blocks.remove(at + 1);
            blocks[at].end = next.end;
        }
    }
    let mut out = String::with_capacity(answer.len() + citations.len() * 96);
    let mut from = 0;
    let mut own = false;
    for block in blocks {
        out.push_str(&answer[from..block.start]);
        let inside: Vec<&Citation> = citations
            .iter()
            .filter(|citation| citation.at.start >= block.start && citation.at.end <= block.end)
            .collect();
        let drawn = render_span(answer, block.clone(), path, &inside);
        if own_words(&answer[block.clone()], &inside) {
            own = true;
            out.push_str(&barred(&drawn));
        } else {
            out.push_str(&drawn);
        }
        from = block.end;
    }
    out.push_str(&answer[from..]);
    if own {
        out.push_str("\n\n");
        out.push_str(OWN_WORDS_LEGEND);
    }
    out
}

/// The part `span` of `answer`, with the `citations` in it drawn as links and markers.
fn render_span(answer: &str, span: Range<usize>, path: &str, citations: &[&Citation]) -> String {
    let mut out = String::with_capacity(span.len() + citations.len() * 96);
    let mut from = span.start;
    for citation in citations {
        let Range { start, end } = citation.at.clone();
        if start < from || end > span.end || !answer.is_char_boundary(start) || !answer.is_char_boundary(end) {
            continue;
        }
        out.push_str(&answer[from..start]);
        let marker = &answer[start..end];
        match &citation.state {
            Checked::Verified(verified) => {
                // The quote always travels: words verified after normalising (dashes, brackets, a near match) are
                // still placed by the tolerant lookup that selects them.
                let link = QuoteLink {
                    path: path.to_string(),
                    page: verified.file_page(),
                    quote: Some(citation.quote.clone()),
                    check: false,
                };
                out.push_str(&linked(marker, &link));
            }
            Checked::CheckOnPage(_) => match citation.file_page {
                Some(page) => {
                    let link = QuoteLink {
                        path: path.to_string(),
                        page,
                        quote: Some(citation.quote.clone()).filter(|quote| !quote.trim().is_empty()),
                        check: true,
                    };
                    out.push_str(&linked(marker, &link));
                    out.push_str(CHECK_MARKER);
                }
                None => out.push_str(marker),
            },
            Checked::NotFound(_) => {
                out.push_str(WARNING_MARKER);
                out.push_str(marker);
                out.push_str(NOT_FOUND_MARKER);
            }
        }
        from = end;
    }
    out.push_str(&answer[from..span.end]);
    out
}

/// The paragraphs of `text` as byte ranges: runs of lines with no blank line between them, a fenced block kept whole.
fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let (mut start, mut end, mut at) = (None, 0, 0);
    let mut fence: Option<&str> = None;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|marker| body.trim_start().starts_with(marker));
        match (fence, marker) {
            (Some(open), Some(marker)) if open == marker => fence = None,
            (None, Some(marker)) => fence = Some(marker),
            _ => {}
        }
        if body.trim().is_empty() && fence.is_none() {
            if let Some(from) = start.take() {
                blocks.push(from..end);
            }
        } else {
            start.get_or_insert(at);
            end = at + body.len();
        }
        at += line.len();
    }
    if let Some(from) = start {
        blocks.push(from..end);
    }
    blocks
}

/// Whether the paragraph `text`, holding `citations`, reads as the model's own words: it is prose (not a heading, code,
/// a table, a quote or a rule) and none of its citations is verified.
fn own_words(text: &str, citations: &[&Citation]) -> bool {
    let first = text.trim_start();
    let prose = !first.starts_with(['#', '|', '>']) && !first.starts_with("```") && !first.starts_with("~~~");
    prose
        && text.chars().any(char::is_alphabetic)
        && !citations.iter().any(|citation| citation.state.verified().is_some())
}

/// `text` as a block quote: the bar an own-words paragraph gets.
fn barred(text: &str) -> String {
    text.lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The citation `marker` (`[p.N: "words"]`) as the text of a link.
fn linked(marker: &str, link: &QuoteLink) -> String {
    let text = marker.replace('[', "\\[").replace(']', "\\]");
    format!("[{text}]({})", link.href())
}

/// What a checked answer comes to.
pub(crate) enum Cited {
    /// The answer as it is drawn (None: it has no citation to show).
    Ready(Option<String>),
    /// The PDF is still opening or being indexed.
    Later,
    /// This is no PDF, or it did not open.
    Never,
}

/// A quote still to follow in a PDF: the file page, the words, whether they are only to be looked for (the citation
/// was not verified), and whether the jump to the page is made.
pub(super) struct Waiting {
    page: usize,
    quote: String,
    check: bool,
    jumped: bool,
}

/// The quote a PDF is to show.
#[derive(Default)]
pub(super) struct Quotes {
    waiting: Option<Waiting>,
}

impl Quotes {
    pub(super) fn waiting_page(&self) -> Option<usize> {
        self.waiting.as_ref()?.page.checked_sub(1)
    }
}

enum Select {
    Done,
    Later,
}

impl FileView {
    /// The answer's page citations checked against this PDF, drawn as `render_citations` has them: after the PDF is
    /// read and every page of it is indexed (find's index, made for this if find has not made it). `path` is what the
    /// links name.
    pub(crate) fn cited(&mut self, path: &str, answer: &str, cx: &mut Context<Self>) -> Cited {
        match &self.state {
            State::Opening => return Cited::Later,
            State::Ready { body: Body::Pdf(_), .. } => {}
            _ => return Cited::Never,
        }
        self.index_pdf(cx);
        let Some(pdf) = self.pdf_mut() else {
            return Cited::Never;
        };
        let find = &pdf.find.find;
        if !find.complete() {
            return Cited::Later;
        }
        let doc = DocText::new((0..find.pages()).map(|page| find.index(page).map(|index| index.folded())));
        let citations = pdf_citation_check::check(answer, &doc, &pdf.labels);
        Cited::Ready((!citations.is_empty()).then(|| render_citations(answer, path, &citations)))
    }

    /// Show the quote `quote` on file page `page` (from 1): a jump the history keeps (Back to the page the reader was
    /// on), then its words flashed. An empty `quote` only goes to the page. A PDF not read yet shows it as soon as it
    /// is; the words, as soon as the page is indexed and drawn.
    pub(crate) fn goto_quote(&mut self, page: usize, quote: &str, cx: &mut Context<Self>) {
        self.follow_quote(page, quote, false, cx);
    }

    /// Show the page a citation names that only the page can settle: the jump, then an outline round the words where
    /// they most nearly are on it, else round the page.
    pub(crate) fn goto_check(&mut self, page: usize, quote: &str, cx: &mut Context<Self>) {
        self.follow_quote(page, quote, true, cx);
    }

    fn follow_quote(&mut self, page: usize, quote: &str, check: bool, cx: &mut Context<Self>) {
        self.quotes.waiting = Some(Waiting {
            page,
            quote: quote.trim().to_string(),
            check,
            jumped: false,
        });
        self.keep_quote_followed(cx);
        cx.notify();
    }

    /// Before painting, until the quote asked for is shown: the jump once the PDF is read, the selection once the page
    /// is indexed.
    pub(super) fn keep_quote_followed(&mut self, cx: &mut Context<Self>) {
        let Some(mut waiting) = self.quotes.waiting.take() else {
            return;
        };
        match &self.state {
            State::Opening => {
                self.quotes.waiting = Some(waiting);
                return;
            }
            State::Ready { body: Body::Pdf(_), .. } => {}
            _ => return,
        }
        if !waiting.jumped {
            self.go_to(waiting.page, cx);
            waiting.jumped = true;
        }
        if waiting.quote.is_empty() && !waiting.check {
            return;
        }
        self.index_pdf(cx);
        if matches!(
            self.flash_quote(waiting.page, &waiting.quote, waiting.check, cx),
            Select::Later
        ) {
            self.quotes.waiting = Some(waiting);
        }
    }

    /// Flash the glyphs of `quote` on file page `page` (from 1), when that page is indexed (and, for the words'
    /// lines, its text is drawn): a verified quote's lines tinted; one to check, the place it most nearly is outlined,
    /// else the page. A verified quote the page does not hold flashes nothing.
    fn flash_quote(&mut self, page: usize, quote: &str, check: bool, cx: &mut Context<Self>) -> Select {
        let pane = self.width;
        let Some(pdf) = self.pdf_mut() else {
            return Select::Later;
        };
        // A page past the end of the book never gets an index to wait for.
        if pdf.pages.is_some_and(|pages| page == 0 || page > pages) {
            return Select::Done;
        }
        let Some(index) = pdf.find.find.index(page.saturating_sub(1)).cloned() else {
            return Select::Later;
        };
        let at = page - 1;
        let lines = locate_on_page(page, quote, &index);
        // The words' lines can only be drawn once the page's text is.
        let text_drawn = if pdf.mode == ReadMode::OnePage {
            pdf.page == page && !pdf.glyphs.is_empty()
        } else {
            pdf.canvas.as_ref().is_some_and(|canvas| canvas.texts.contains_key(&at))
        };
        let page_known = super::pdf_passages::page_size(pdf, at).is_some();
        if let (Some((first, last)), true) = (lines, text_drawn) {
            // The jump lands on the page's top: the words, further down, are brought into view as find brings a match.
            let room = pane - pdf.contents.pushes(pane);
            if let Some(canvas) = pdf.canvas.as_mut().filter(|_| pdf.mode != ReadMode::OnePage)
                && let Some(text) = canvas.texts.get(&at)
            {
                let boxed = super::super::reader::line_boxes(&text.glyphs, first, last)
                    .into_iter()
                    .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
                if let Some(rect) = boxed {
                    canvas.reveal(at, rect, [0.; 4], room);
                }
            }
        }
        match (lines, check) {
            (Some(_), _) if !text_drawn => return Select::Later,
            (Some((first, last)), false) => {
                let span = Span { page: at, first, last };
                self.flash(Look::Tint, Where::Lines(span), cx);
            }
            (Some((first, last)), true) => {
                let span = Span { page: at, first, last };
                self.flash(Look::Outline, Where::Lines(span), cx);
            }
            (None, true) if !page_known => return Select::Later,
            (None, true) => self.flash(Look::Outline, Where::Page(at), cx),
            (None, false) => {}
        }
        Select::Done
    }
}

#[cfg(test)]
#[path = "pdf_quotes_tests.rs"]
mod tests;
