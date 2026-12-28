//! The flash: what a followed citation shows on the page. A transient mark, never part of the document: it is held by
//! the view (`PdfPages::flash`) and painted over the page it names, and it is not written into the PDF, not stored with
//! the notes (`pdf_notes.rs`), and not in the undo history (`pdf_undo.rs`).
//!
//! - A verified citation tints the quote's lines, in find's colour for the page theme. The tint fades in, holds and
//!   fades out, and is gone. There is no selection after it: the tint stands where a selection would, and copying is
//!   the reader's own selection. PROVISIONAL.
//! - A citation only the page can settle ("check on the page") outlines the page area where the words most nearly
//!   are, when a near match is on the page, else the whole page.
//!
//! The times are the reader's own (`motion::*`); the constants below are the shape of the flash. PROVISIONAL.

use std::time::Duration;

use super::super::pdf_anchor::{DocText, TextAnchor, TextPosition, TextQuote, locate};
use super::super::pdf_find::fold;
use super::pdf_marks::{PageMarks, PagePlace};
use super::pdf_passages::{Span, glyphs_of, page_size, units_per_point};
use super::*;

/// The flash fades in over this, holds, and fades out.
pub(super) const FADE_IN: Duration = crate::motion::UI_LONG;
pub(super) const HOLD: Duration = crate::motion::SLOW;
pub(super) const FADE_OUT: Duration = crate::motion::SLOW;
/// How long a flash lives: its three parts.
pub(super) const SHOWN: Duration =
    Duration::from_millis((FADE_IN.as_millis() + HOLD.as_millis() + FADE_OUT.as_millis()) as u64);
/// A little past `SHOWN` before the flash is dropped, so the last frame of the fade is not cut.
const SLACK: Duration = crate::motion::HOVER;
/// The outline's width, how far it stands out from the words it surrounds, and its corners, in logical pixels.
const OUTLINE: f32 = 2.;
const OUTLINE_GAP: f32 = 4.;
const OUTLINE_RADIUS: f32 = 4.;

/// How strong the flash is `elapsed` after it began, from 0 to 1.
pub(super) fn level(elapsed: Duration) -> f32 {
    if elapsed < FADE_IN {
        crate::motion::ease_out(elapsed.as_secs_f32() / FADE_IN.as_secs_f32())
    } else if elapsed < FADE_IN + HOLD {
        1.
    } else if elapsed < SHOWN {
        1. - crate::motion::ease_out((elapsed - FADE_IN - HOLD).as_secs_f32() / FADE_OUT.as_secs_f32())
    } else {
        0.
    }
}

/// How the flash marks its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    /// The quote's lines, tinted.
    Tint,
    /// The place's box, outlined.
    Outline,
}

/// Where it is: the glyphs of a quote, or a whole page (from 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Where {
    Lines(Span),
    Page(usize),
}

pub(super) struct Flash {
    id: usize,
    pub(super) look: Look,
    pub(super) at: Where,
    _gone: Task<()>,
}

/// The one flash a PDF shows.
#[derive(Default)]
pub(super) struct PdfFlash {
    pub(super) shown: Option<Flash>,
    flashes: usize,
}

impl PdfFlash {
    /// What is flashing now.
    #[cfg(test)]
    pub(super) fn showing(&self) -> Option<(Look, Where)> {
        self.shown.as_ref().map(|flash| (flash.look, flash.at))
    }
}

/// Where the words `quote` are on file page `page` (from 1), whose find index is `index`: the first and last glyph.
/// An exact place or a near one (`pdf_anchor::locate`); None when they are not on the page.
pub(super) fn locate_on_page(
    page: usize,
    quote: &str,
    index: &super::super::pdf_find::PageIndex,
) -> Option<(usize, usize)> {
    let words = fold(quote).split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return None;
    }
    let anchor = TextAnchor {
        quote: TextQuote {
            exact: words,
            prefix: String::new(),
            suffix: String::new(),
        },
        position: TextPosition { page, start: 0 },
    };
    let doc = DocText::new((1..=page).map(|n| (n == page).then(|| index.folded())));
    let located = locate(&anchor, &doc)?;
    let (_, range) = doc.pages_of(&located).into_iter().find(|(on, _)| *on == page)?;
    index.glyphs_in(range)
}

impl FileView {
    /// Show `look` at `at` for `SHOWN`: it replaces a flash still showing, and is dropped when its time is up.
    pub(super) fn flash(&mut self, look: Look, at: Where, cx: &mut Context<Self>) {
        let Some(pdf) = self.pdf_mut() else {
            return;
        };
        pdf.flash.flashes += 1;
        let id = pdf.flash.flashes;
        let gone = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN + SLACK).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(pdf) = this.pdf_mut()
                    && pdf.flash.shown.as_ref().is_some_and(|flash| flash.id == id)
                {
                    pdf.flash.shown = None;
                    cx.notify();
                }
            });
        });
        if let Some(pdf) = self.pdf_mut() {
            pdf.flash.shown = Some(Flash {
                id,
                look,
                at,
                _gone: gone,
            });
        }
        cx.notify();
    }
}

/// The hook for each page shown (`pdf_marks::paint_page`): the flash, when it is on this page. The tint goes with the
/// highlights (`marks.under`), the outline over the page (`marks.over`).
pub(super) fn paint(pdf: &PdfPages, place: PagePlace, marks: &mut PageMarks) {
    let Some(flash) = pdf.flash.shown.as_ref() else {
        return;
    };
    // Glyph units to the view: points placed on the canvas, or a drawn page's pixels where it sits.
    let one_page = pdf.mode == ReadMode::OnePage;
    let to_view = |[left, top, right, bottom]: [f32; 4]| {
        if one_page {
            let [x, y] = place.origin;
            [left + x, top + y, right + x, bottom + y]
        } else {
            place.rect([left, top, right, bottom])
        }
    };
    let boxes: Vec<[f32; 4]> = match flash.at {
        Where::Lines(span) if span.page == place.page => {
            let Some(glyphs) = glyphs_of(pdf, span.page).filter(|glyphs| !glyphs.is_empty()) else {
                return;
            };
            crate::pdf_find::span_boxes(
                glyphs,
                super::pdf_passages::blocks_of(pdf, span.page),
                span.first,
                span.last,
            )
        }
        Where::Page(page) if page == place.page => {
            let (Some(size), Some(unit)) = (page_size(pdf, page), units_per_point(pdf, page)) else {
                return;
            };
            vec![[0., 0., size[0] * unit, size[1] * unit]]
        }
        _ => return,
    };
    let colour = pdf.theme.find().1;
    let id = flash.id;
    match flash.look {
        Look::Tint => {
            for (at, line) in boxes.into_iter().enumerate() {
                let [l, t, r, b] = to_view(line);
                let tint = div()
                    .absolute()
                    .left(px(l))
                    .top(px(t))
                    .w(px(r - l))
                    .h(px(b - t))
                    .bg(colour);
                marks.under.push(fading(tint, id, at));
            }
        }
        Look::Outline => {
            let whole = matches!(flash.at, Where::Page(_));
            let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for line in boxes {
                let [l, t, r, b] = to_view(line);
                (left, top, right, bottom) = (left.min(l), top.min(t), right.max(r), bottom.max(b));
            }
            let gap = if whole { 0. } else { OUTLINE_GAP };
            let outline = div()
                .absolute()
                .left(px(left - gap))
                .top(px(top - gap))
                .w(px(right - left + 2. * gap))
                .h(px(bottom - top + 2. * gap))
                .rounded(px(OUTLINE_RADIUS))
                .border(px(OUTLINE))
                .border_color(Hsla { a: 0.9, ..colour });
            marks.over.push(fading(outline, id, 0));
        }
    }
}

/// `element` faded in, held and out over `SHOWN` (`level`), from when it is first painted. One animation per flash and
/// piece, so a new flash starts its own.
fn fading(element: Div, id: usize, piece: usize) -> AnyElement {
    element
        .with_animation(
            ElementId::Name(format!("pdf-flash-{id}-{piece}").into()),
            Animation::new(SHOWN),
            |element, delta| element.opacity(level(SHOWN.mul_f32(delta))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn the_flash_fades_in_holds_fades_out_and_ends() {
        assert_eq!(level(Duration::ZERO), 0.);
        assert!(level(FADE_IN / 2) > 0. && level(FADE_IN / 2) < 1.);
        assert_eq!(level(FADE_IN + HOLD / 2), 1.);
        let out = level(FADE_IN + HOLD + FADE_OUT / 2);
        assert!(out > 0. && out < 1., "{out}");
        assert_eq!(level(SHOWN), 0.);
        assert_eq!(level(SHOWN * 2), 0.);
        assert_eq!(SHOWN, FADE_IN + HOLD + FADE_OUT);
    }
}
