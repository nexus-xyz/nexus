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
//! page N"), then the quote's glyphs are located over the page's find index and selected. The jump happens as soon as
//! the PDF is read; the selection when the page's text is indexed. One page at a time has no selection that outlives
//! the page turning, so there the page opens without one. PROVISIONAL.

use std::ops::Range;

use super::super::pdf_anchor::{DocText, TextAnchor, TextPosition, TextQuote, locate};
use super::super::pdf_citation_check::{self, Citation, State as Checked};
use super::super::pdf_find::fold;
use super::super::reader::Mark;
use super::*;

/// The scheme of a link to a quote in a PDF.
pub const SCHEME: &str = "nexus-pdf";
/// What follows a citation that only the page can settle. PROVISIONAL.
const CHECK_MARKER: &str = " *(check on the page)*";
/// What stands before and after a citation found nowhere in the PDF. PROVISIONAL.
const WARNING_MARKER: &str = "\u{26a0}\u{fe0e} ";
const NOT_FOUND_MARKER: &str = " *(not found in the PDF)*";
/// How long a checked answer waits for a PDF to open and index, and how often it looks. PROVISIONAL.
pub(crate) const MOST_WAIT: std::time::Duration = std::time::Duration::from_secs(600);
pub(crate) const POLL: std::time::Duration = std::time::Duration::from_millis(500);

/// A link to a place in a PDF: its path as the answer's side named it, a file page (from 1) and, when the words could
/// be placed there, the quote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteLink {
    pub path: String,
    pub page: usize,
    pub quote: Option<String>,
}

impl QuoteLink {
    /// The link as markdown carries it.
    pub fn href(&self) -> String {
        let mut href = format!("{SCHEME}://open?path={}&page={}", encode(&self.path), self.page);
        if let Some(quote) = &self.quote {
            href.push_str("&quote=");
            href.push_str(&encode(quote));
        }
        href
    }

    /// The link `href` is, if it is one of ours.
    pub fn parse(href: &str) -> Option<Self> {
        let query = href.strip_prefix(SCHEME)?.strip_prefix("://open?")?;
        let (mut path, mut page, mut quote) = (None, None, None);
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=')?;
            match key {
                "path" => path = Some(decode(value)?),
                "page" => page = value.parse().ok().filter(|page| *page >= 1),
                "quote" => quote = Some(decode(value)?),
                _ => {}
            }
        }
        Some(Self {
            path: path.filter(|path| !path.is_empty())?,
            page: page?,
            quote: quote.filter(|quote| !quote.trim().is_empty()),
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
/// link to its quote, one only the page can settle a link to the page and a marker, one found nowhere a warning. The
/// answer itself is not changed.
pub fn render_citations(answer: &str, path: &str, citations: &[Citation]) -> String {
    let mut out = String::with_capacity(answer.len() + citations.len() * 96);
    let mut from = 0;
    for citation in citations {
        let Range { start, end } = citation.at.clone();
        if start < from || end > answer.len() || !answer.is_char_boundary(start) || !answer.is_char_boundary(end) {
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
                };
                out.push_str(&linked(marker, &link));
            }
            Checked::CheckOnPage(_) => match citation.file_page {
                Some(page) => {
                    let link = QuoteLink {
                        path: path.to_string(),
                        page,
                        quote: None,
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
    out.push_str(&answer[from..]);
    out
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

/// A quote still to follow in a PDF: the file page, the words, and whether the jump to the page is made.
pub(super) struct Waiting {
    page: usize,
    quote: String,
    jumped: bool,
}

/// The quote a PDF is to show.
#[derive(Default)]
pub(super) struct Quotes {
    waiting: Option<Waiting>,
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
    /// on), then its words selected. An empty `quote` only goes to the page. A PDF not read yet shows it as soon as it
    /// is; the words, as soon as the page is indexed.
    pub(crate) fn goto_quote(&mut self, page: usize, quote: &str, cx: &mut Context<Self>) {
        self.quotes.waiting = Some(Waiting {
            page,
            quote: quote.trim().to_string(),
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
        if waiting.quote.is_empty() {
            return;
        }
        self.index_pdf(cx);
        if matches!(self.select_quote(waiting.page, &waiting.quote, cx), Select::Later) {
            self.quotes.waiting = Some(waiting);
        }
    }

    /// Select the glyphs of `quote` on file page `page` (from 1), when that page is indexed.
    fn select_quote(&mut self, page: usize, quote: &str, cx: &mut Context<Self>) -> Select {
        let Some(pdf) = self.pdf_mut() else {
            return Select::Later;
        };
        // One page at a time keeps no selection; a page past the end of the book never gets an index to wait for.
        if pdf.mode == ReadMode::OnePage || pdf.pages.is_some_and(|pages| page == 0 || page > pages) {
            return Select::Done;
        }
        let (Some(canvas), Some(index)) = (
            pdf.canvas.as_mut(),
            pdf.find.find.index(page.saturating_sub(1)).cloned(),
        ) else {
            return Select::Later;
        };
        let words = fold(quote).split_whitespace().collect::<Vec<_>>().join(" ");
        let anchor = TextAnchor {
            quote: TextQuote {
                exact: words,
                prefix: String::new(),
                suffix: String::new(),
            },
            position: TextPosition { page, start: 0 },
        };
        let doc = DocText::new((1..=page).map(|n| (n == page).then(|| index.folded())));
        let glyphs = locate(&anchor, &doc)
            .map(|located| doc.pages_of(&located))
            .and_then(|pages| pages.into_iter().find(|(on, _)| *on == page))
            .and_then(|(_, range)| index.glyphs_in(range));
        if let Some((first, last)) = glyphs {
            let at = |glyph| Mark { page: page - 1, glyph };
            canvas.selection = Some((at(first), at(last)));
            cx.notify();
        }
        Select::Done
    }
}

#[cfg(test)]
#[path = "pdf_quotes_tests.rs"]
mod tests;
