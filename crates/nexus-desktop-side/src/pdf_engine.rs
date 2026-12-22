//! The PDF reader's render engine: one thread keeps the PDF open with one hayro cache and draws the pages the view
//! asks for, straight to GPUI's BGRA images (no PNG round trip). A page is asked for at a scale bucket (steps of
//! 2^(1/4)), so a zoom that lands near a bucket shows sharp at once and the view scales the nearest drawn bucket in
//! between. The view says which pages it still wants each frame; asks it no longer wants are skipped. Measured on a
//! 541-page textbook (release build, Apple silicon): ~2.5 ms a page at 2x (p95 10.5 ms), 7.8 MB a page at 2x.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, mpsc};

use futures::channel::mpsc as answers;
use gpui_kit::RenderImage;
use hayro::hayro_interpret::kurbo::Affine;
use hayro::hayro_interpret::{InterpreterSettings, TransformExt};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::page::Pages;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use super::pdf::{PageGlyph, PageLink};

/// A page drawn bigger than this many pixels draws at a smaller bucket, scaled up by the GPU (tiles come later):
/// GPUI's textures stop at 16384 px, and one Letter page at 400% on a Retina screen would be ~124 MB.
pub const MAX_PIXELS: f32 = 8_000_000.;

/// A page (from 0) at a scale bucket.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Key {
    pub page: usize,
    pub bucket: i32,
}

/// The bucket at or just above `pixels_per_point`, so a page never draws softer than asked.
pub fn bucket(pixels_per_point: f32) -> i32 {
    (pixels_per_point.max(1. / 64.).log2() * 4. - 1e-3).ceil() as i32
}

/// The pixels per point of `bucket`.
pub fn bucket_scale(bucket: i32) -> f32 {
    2f32.powf(bucket as f32 / 4.)
}

/// The bucket to draw a page of `size` points at `pixels_per_point`, kept under `MAX_PIXELS`.
pub fn capped_bucket(size: (f32, f32), pixels_per_point: f32) -> i32 {
    let mut chosen = bucket(pixels_per_point);
    while chosen > -24 && size.0 * size.1 * bucket_scale(chosen).powi(2) > MAX_PIXELS {
        chosen -= 1;
    }
    chosen
}

/// A page's text, glyph boxes and links, in points from its top left.
#[derive(Debug, Default)]
pub struct PageText {
    pub text: String,
    pub glyphs: Vec<PageGlyph>,
    pub links: Vec<PageLink>,
}

/// What the engine answers.
pub enum Done {
    Page(Key, Arc<RenderImage>),
    /// Asked for, but no longer wanted when its turn came: ask again if it is wanted later.
    Skipped(Key),
    Text(usize, Arc<PageText>),
}

enum Job {
    Render(Key),
    Text(usize),
}

/// The document as opened: each page's size in points (as drawn: crop box, rotation), known before any page draws;
/// its printed page labels, its author and title, and its outline.
pub struct Opened {
    pub sizes: Vec<(f32, f32)>,
    pub(crate) labels: super::pdf_labels::PageLabels,
    pub(crate) info: super::pdf_citation::Info,
    pub(crate) outline: super::pdf_outline::Outline,
}

pub struct Engine {
    jobs: mpsc::Sender<Job>,
    wanted: Arc<Mutex<HashSet<Key>>>,
    asked: HashSet<Key>,
    texts: HashSet<usize>,
    /// UI tests' deterministic scheduler refuses wakes from another thread: there the jobs run on the caller's.
    inline: Option<(Arc<Vec<u8>>, answers::UnboundedSender<Done>)>,
}

impl Engine {
    /// As `open`, with every job done on the caller's thread when asked (UI tests).
    pub fn open_inline(bytes: Arc<Vec<u8>>) -> Result<(Engine, Opened, answers::UnboundedReceiver<Done>), String> {
        let (mut engine, opened, answered) = Self::open(bytes.clone())?;
        let (answer, inline_answered) = answers::unbounded();
        engine.inline = Some((bytes, answer));
        drop(answered);
        Ok((engine, opened, inline_answered))
    }

    /// Open the PDF in `bytes` (slow-ish: run it off the UI thread) and start its render thread. The thread ends when
    /// the engine is dropped.
    pub fn open(bytes: Arc<Vec<u8>>) -> Result<(Engine, Opened, answers::UnboundedReceiver<Done>), String> {
        let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let pdf = Pdf::new(bytes.clone()).map_err(|error| match error {
                hayro::hayro_syntax::LoadPdfError::Decryption(_) => "It is encrypted.".to_string(),
                hayro::hayro_syntax::LoadPdfError::Invalid => "It is not a valid PDF.".to_string(),
            })?;
            let sizes: Vec<(f32, f32)> = pdf.pages().iter().map(|page| page.render_dimensions()).collect();
            if sizes.is_empty() {
                return Err("It has no pages.".to_string());
            }
            Ok(Opened {
                sizes,
                labels: super::pdf_labels::PageLabels::read(&pdf),
                info: super::pdf_citation::Info::read(&pdf),
                outline: super::pdf_outline::Outline::read(&pdf),
            })
        }))
        .unwrap_or_else(|_| Err("It could not be read.".into()))?;
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (answer, answered) = answers::unbounded();
        let wanted = Arc::new(Mutex::new(HashSet::new()));
        let still_wanted = wanted.clone();
        std::thread::Builder::new()
            .name("pdf-render".into())
            .spawn(move || work(bytes, inbox, still_wanted, answer))
            .map_err(|error| error.to_string())?;
        Ok((
            Engine {
                jobs,
                wanted,
                asked: HashSet::new(),
                texts: HashSet::new(),
                inline: None,
            },
            opened,
            answered,
        ))
    }

    /// The pages the view wants now, most wanted first: those not asked for yet are asked for, and earlier asks not
    /// in `keys` are skipped when their turn comes.
    pub fn want(&mut self, keys: &[Key]) {
        if let Ok(mut wanted) = self.wanted.lock() {
            wanted.clear();
            wanted.extend(keys.iter().copied());
        }
        for key in keys {
            if self.asked.insert(*key) {
                self.send(Job::Render(*key));
            }
        }
    }

    fn send(&self, job: Job) {
        match &self.inline {
            Some((bytes, answer)) => {
                let Ok(pdf) = Pdf::new(bytes.clone()) else {
                    return;
                };
                let _ = answer.unbounded_send(run(pdf.pages(), &RenderCache::new(), job, &self.wanted));
            }
            None => {
                let _ = self.jobs.send(job);
            }
        }
    }

    /// `key` answered, skipped or forgotten: it may be asked for again.
    pub fn settle(&mut self, key: Key) {
        self.asked.remove(&key);
    }

    /// Ask for page `page`'s text, once.
    pub fn text(&mut self, page: usize) {
        if self.texts.insert(page) {
            self.send(Job::Text(page));
        }
    }
}

fn work(
    bytes: Arc<Vec<u8>>,
    inbox: mpsc::Receiver<Job>,
    wanted: Arc<Mutex<HashSet<Key>>>,
    answer: answers::UnboundedSender<Done>,
) {
    let Ok(pdf) = Pdf::new(bytes) else {
        return;
    };
    let pages = pdf.pages();
    let cache = RenderCache::new();
    while let Ok(job) = inbox.recv() {
        if answer.unbounded_send(run(pages, &cache, job, &wanted)).is_err() {
            return;
        }
    }
}

/// Do one job: draw a page still wanted, or read a page's text.
fn run<'a>(pages: &'a Pages<'a>, cache: &RenderCache<'a>, job: Job, wanted: &Mutex<HashSet<Key>>) -> Done {
    match job {
        Job::Render(key) => {
            let still = wanted.lock().map(|wanted| wanted.contains(&key)).unwrap_or(false);
            match pages.get(key.page) {
                Some(sheet) if still => {
                    let scale = bucket_scale(key.bucket);
                    let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        hayro::render(
                            sheet,
                            cache,
                            &InterpreterSettings::default(),
                            &RenderSettings::default(),
                            &PixmapSettings {
                                x_scale: scale,
                                y_scale: scale,
                                bg_color: WHITE,
                            },
                        )
                    }));
                    match drawn.ok().and_then(bgra) {
                        Some(image) => Done::Page(key, image),
                        None => Done::Skipped(key),
                    }
                }
                _ => Done::Skipped(key),
            }
        }
        Job::Text(page) => {
            let text = pages
                .get(page)
                .and_then(|sheet| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let start: Affine = sheet.initial_transform(true).to_kurbo();
                        let (text, glyphs) = super::pdf::text_of(sheet, start);
                        let links = super::pdf::links_of(pages, sheet, start);
                        PageText { text, glyphs, links }
                    }))
                    .ok()
                })
                .unwrap_or_default();
            Done::Text(page, Arc::new(text))
        }
    }
}

/// hayro's pixmap as a GPUI image. Opaque on white, so premultiplied is plain: swap red and blue for BGRA.
fn bgra(pixmap: hayro::vello_cpu::Pixmap) -> Option<Arc<RenderImage>> {
    let (wide, high) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    let mut pixels = pixmap.data_as_u8_slice().to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let buffer = ::image::RgbaImage::from_raw(wide, high, pixels)?;
    Some(Arc::new(RenderImage::new(vec![::image::Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bucket_is_never_softer_than_asked_and_a_huge_page_draws_under_the_cap() {
        assert_eq!(bucket(1.), 0);
        assert_eq!(bucket(2.), 4);
        assert!(bucket_scale(bucket(1.3)) >= 1.3);
        assert!(bucket_scale(bucket(1.3)) < 1.3 * 1.2);
        let letter = (612., 792.);
        assert_eq!(capped_bucket(letter, 2.), 4, "a Letter page at 2x is ~1.9 MP");
        let capped = capped_bucket(letter, 8.);
        assert!(letter.0 * letter.1 * bucket_scale(capped).powi(2) <= MAX_PIXELS);
    }

    #[test]
    fn the_engine_draws_a_wanted_page_and_reads_its_text() {
        let bytes = super::super::pdf::tests::pdf(2);
        let (mut engine, opened, mut answered) = Engine::open(Arc::new(bytes)).expect("opens");
        assert_eq!(opened.sizes, [(612., 792.), (612., 792.)]);
        let key = Key { page: 1, bucket: 0 };
        engine.want(&[key]);
        engine.text(1);
        let mut drawn = None;
        let mut text = None;
        while drawn.is_none() || text.is_none() {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Page(at, image) => drawn = Some((at, image)),
                Done::Text(page, read) => text = Some((page, read)),
                Done::Skipped(at) => panic!("skipped {at:?}"),
            }
        }
        let (at, image) = drawn.unwrap();
        assert_eq!(at, key);
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (612, 792));
        assert_eq!(text.unwrap().0, 1);
    }

    #[test]
    fn an_ask_no_longer_wanted_is_skipped() {
        let (mut engine, _, mut answered) = Engine::open(Arc::new(super::super::pdf::tests::pdf(3))).expect("opens");
        let (first, second) = (Key { page: 0, bucket: 0 }, Key { page: 2, bucket: 0 });
        // Hold the thread on a page while the view changes its mind.
        engine.want(&[first, second]);
        engine.want(&[first]);
        let mut seen = Vec::new();
        while seen.len() < 2 {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Page(at, _) => seen.push((at, true)),
                Done::Skipped(at) => seen.push((at, false)),
                Done::Text(..) => {}
            }
        }
        assert!(seen.contains(&(second, false)), "{seen:?}");
    }
}
