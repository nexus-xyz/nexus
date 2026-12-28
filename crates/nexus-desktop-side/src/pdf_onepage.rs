//! Keep the document and raster cache on one thread across One page turns.
//! Dropping the view closes the request channel and releases both.

#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};

use futures::channel::oneshot;
use hayro::RenderCache;

use crate::pdf::{self, Drawn};
use crate::pdf_engine::CACHE_DRAWS;
use crate::pdf_theme::Theme;

struct Request {
    first: usize,
    count: usize,
    width: f32,
    ratio: f32,
    theme: Theme,
    reply: oneshot::Sender<Result<Drawn, String>>,
}

pub(crate) struct OnePageDoc {
    requests: mpsc::Sender<Request>,
    bytes: Arc<Vec<u8>>,
    #[cfg(test)]
    parses: Arc<AtomicUsize>,
}

impl OnePageDoc {
    pub(crate) fn new(bytes: Arc<Vec<u8>>) -> Self {
        let (requests, inbox) = mpsc::channel::<Request>();
        let doc = Self {
            requests,
            bytes: bytes.clone(),
            #[cfg(test)]
            parses: Arc::default(),
        };
        #[cfg(test)]
        let parses = doc.parses.clone();
        // If the thread cannot start, the disconnected channel selects the fallback.
        let _ = std::thread::Builder::new().name("pdf-onepage".into()).spawn(move || {
            #[cfg(test)]
            parses.fetch_add(1, Ordering::Relaxed);
            let pdf = match pdf::parse(bytes) {
                Ok(pdf) => pdf,
                Err(error) => {
                    for request in inbox {
                        let _ = request.reply.send(Err(error.clone()));
                    }
                    return;
                }
            };
            let mut cache = RenderCache::new();
            let mut draws = 0;
            for Request {
                first,
                count,
                width,
                ratio,
                theme,
                reply,
            } in inbox
            {
                if reply.is_canceled() {
                    continue;
                }
                // Count both sheets of a spread against the same cache budget.
                if draws + count > CACHE_DRAWS {
                    cache = RenderCache::new();
                    draws = 0;
                }
                draws += count;
                let _ = reply.send(pdf::draw_with(&pdf, &cache, first, count, width, ratio, theme));
            }
        });
        doc
    }

    /// Await off the UI thread so a failed worker can fall back to a standalone draw.
    pub(crate) fn draw(
        &self,
        first: usize,
        count: usize,
        width: f32,
        ratio: f32,
        theme: Theme,
    ) -> impl Future<Output = Result<Drawn, String>> + use<> {
        let (reply, answer) = oneshot::channel();
        let _ = self.requests.send(Request {
            first,
            count,
            width,
            ratio,
            theme,
            reply,
        });
        let bytes = self.bytes.clone();
        async move {
            answer
                .await
                .unwrap_or_else(|_| pdf::draw_pages(bytes, first, count, width, ratio, theme))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_parse_once_and_match_standalone_draws() {
        let bytes = Arc::new(pdf::tests::pdf_pages(&[
            "BT /F1 18 Tf 72 700 Td (First) Tj ET",
            "BT /F1 18 Tf 72 700 Td (Second) Tj ET",
            "BT /F1 18 Tf 72 700 Td (Third) Tj ET",
        ]));
        let doc = OnePageDoc::new(bytes.clone());
        for (first, count, theme) in [(1, 1, Theme::Light), (2, 2, Theme::Sepia)] {
            let actual = futures::executor::block_on(doc.draw(first, count, 400., 1., theme)).unwrap();
            let expected = pdf::draw_pages(bytes.clone(), first, count, 400., 1., theme).unwrap();
            assert_eq!(actual.text, expected.text);
            assert_eq!(actual.glyphs, expected.glyphs);
            assert_eq!(actual.links, expected.links);
            assert_eq!(actual.sheets.len(), count);
            for (sheet, reference) in actual.sheets.iter().zip(expected.sheets) {
                assert_eq!(sheet.left, reference.left);
                assert_eq!(sheet.image.as_bytes(0).unwrap(), reference.image.as_bytes(0).unwrap());
            }
        }
        assert_eq!(doc.parses.load(Ordering::Relaxed), 1);
    }
}
