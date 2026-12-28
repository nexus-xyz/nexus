//! The PDF reader's render engine: one thread keeps the PDF open with a hayro cache (started afresh every
//! `CACHE_DRAWS` pages) and draws the pages the view asks for, straight to GPUI's BGRA images (no PNG round trip). A page is asked for at a scale bucket (steps of
//! 2^(1/4)), so a zoom that lands near a bucket shows sharp at once and the view scales the nearest drawn bucket in
//! between. The view says which pages it still wants each frame; asks it no longer wants are skipped. Measured on a
//! 541-page textbook (release build, Apple silicon): ~2.5 ms a page at 2x (p95 10.5 ms), 7.8 MB a page at 2x. A page
//! is asked for in a page theme too, and recoloured for it as it draws (`pdf_theme.rs`). Once find opens it also
//! indexes every page's text (`pdf_find.rs`), a page at a time and only while nothing else waits.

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
use super::pdf_find::PageIndex;
use super::pdf_theme::Theme;

/// A page drawn bigger than this many pixels draws at a smaller bucket, scaled up by the GPU, and the pages in view of
/// the continuous column are drawn over it as tiles at the true bucket (`file_view/pdf_tiles.rs`): GPUI's textures stop
/// at 16384 px, and one Letter page at 400% on a Retina screen would be ~124 MB.
pub const MAX_PIXELS: f32 = 8_000_000.;

/// A page (from 0) at a scale bucket, in a page theme.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Key {
    pub page: usize,
    pub bucket: i32,
    pub theme: Theme,
}

/// The side of a tile, in pixels (4 MB a tile): a page past `MAX_PIXELS` at its true bucket draws as a grid of these
/// over its capped drawing (`file_view/pdf_tiles.rs`).
pub const TILE: u32 = 1024;

/// One tile of a page at a scale bucket, in a page theme: the `TILE` px square at column `col` and row `row` (from 0)
/// of the page drawn whole at `bucket`.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct TileKey {
    pub page: usize,
    pub bucket: i32,
    pub theme: Theme,
    pub col: u16,
    pub row: u16,
}

/// A page of `size` points drawn whole at `bucket`, in pixels: what its grid of tiles covers.
pub fn page_pixels(size: (f32, f32), bucket: i32) -> (u32, u32) {
    let scale = f64::from(bucket_scale(bucket));
    (
        (f64::from(size.0) * scale).ceil() as u32,
        (f64::from(size.1) * scale).ceil() as u32,
    )
}

/// The size in pixels of the tile at `col`, `row` of a page that is `page` pixels: `TILE` square, less at the page's
/// right and bottom edges. None past them.
pub fn tile_pixels(page: (u32, u32), col: u32, row: u32) -> Option<(u32, u32)> {
    let (x, y) = (col.checked_mul(TILE)?, row.checked_mul(TILE)?);
    (x < page.0 && y < page.1).then(|| ((page.0 - x).min(TILE), (page.1 - y).min(TILE)))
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

/// A page's text, glyph boxes, the boxes of its drawings (paths and images) and links, in points from its top left.
#[derive(Debug, Default)]
pub struct PageText {
    /// The glyphs' blocks in reading order.
    pub blocks: crate::pdf_blocks::Blocks,
    pub text: String,
    pub glyphs: Vec<PageGlyph>,
    pub ink: Vec<[f32; 4]>,
    pub links: Vec<PageLink>,
}

/// What the engine answers.
pub enum Done {
    Page(Key, Arc<RenderImage>),
    /// A tile drawn; None when it was no longer wanted when its turn came (or could not draw): ask again if it is
    /// wanted later.
    Tile(TileKey, Option<Arc<RenderImage>>),
    /// Asked for, but no longer wanted when its turn came: ask again if it is wanted later.
    Skipped(Key),
    Text(usize, Arc<PageText>),
    /// A page's text to search (`pdf_find.rs`), made while the thread had nothing else to do.
    Indexed(usize, Arc<PageIndex>),
}

/// What the view wants now: the pages and the tiles. Asks it no longer wants are skipped.
#[derive(Default)]
struct Wanted {
    pages: Mutex<HashSet<Key>>,
    tiles: Mutex<HashSet<TileKey>>,
}

enum Job {
    Render(Key),
    Tile(TileKey),
    Text(usize),
    /// Index every page, from this one round to the one before it, whenever no other job waits.
    Index(usize),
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
    wanted: Arc<Wanted>,
    asked: HashSet<Key>,
    asked_tiles: HashSet<TileKey>,
    texts: HashSet<usize>,
    /// Whether the pages are being indexed for find, or have been.
    indexing: bool,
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

    /// Open the PDF in `bytes` (slow-ish: run it off the UI thread) and start its render thread, which draws from the
    /// document parsed here: the PDF is parsed once. The thread ends when the engine is dropped.
    pub fn open(bytes: Arc<Vec<u8>>) -> Result<(Engine, Opened, answers::UnboundedReceiver<Done>), String> {
        let (pdf, opened) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let pdf = Pdf::new(bytes).map_err(|error| match error {
                hayro::hayro_syntax::LoadPdfError::Decryption(_) => "It is encrypted.".to_string(),
                hayro::hayro_syntax::LoadPdfError::Invalid => "It is not a valid PDF.".to_string(),
            })?;
            let sizes: Vec<(f32, f32)> = pdf.pages().iter().map(|page| page.render_dimensions()).collect();
            if sizes.is_empty() {
                return Err("It has no pages.".to_string());
            }
            let opened = Opened {
                sizes,
                labels: super::pdf_labels::PageLabels::read(&pdf),
                info: super::pdf_citation::Info::read(&pdf),
                outline: super::pdf_outline::Outline::read(&pdf),
            };
            Ok((pdf, opened))
        }))
        .unwrap_or_else(|_| Err("It could not be read.".into()))?;
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (answer, answered) = answers::unbounded();
        let wanted = Arc::new(Wanted::default());
        let still_wanted = wanted.clone();
        std::thread::Builder::new()
            .name("pdf-render".into())
            .spawn(move || work(pdf, inbox, still_wanted, answer))
            .map_err(|error| error.to_string())?;
        Ok((
            Engine {
                jobs,
                wanted,
                asked: HashSet::new(),
                asked_tiles: HashSet::new(),
                texts: HashSet::new(),
                indexing: false,
                inline: None,
            },
            opened,
            answered,
        ))
    }

    /// The pages the view wants now, most wanted first: those not asked for yet are asked for, and earlier asks not
    /// in `keys` are skipped when their turn comes.
    pub fn want(&mut self, keys: &[Key]) {
        if let Ok(mut wanted) = self.wanted.pages.lock() {
            wanted.clear();
            wanted.extend(keys.iter().copied());
        }
        for key in keys {
            if self.asked.insert(*key) {
                self.send(Job::Render(*key));
            }
        }
    }

    /// The tiles the view wants now, most wanted first: as `want`, for tiles.
    pub fn want_tiles(&mut self, keys: &[TileKey]) {
        if let Ok(mut wanted) = self.wanted.tiles.lock() {
            wanted.clear();
            wanted.extend(keys.iter().copied());
        }
        for key in keys {
            if self.asked_tiles.insert(*key) {
                self.send(Job::Tile(*key));
            }
        }
    }

    /// `key` answered, skipped or forgotten: it may be asked for again.
    pub fn settle_tile(&mut self, key: TileKey) {
        self.asked_tiles.remove(&key);
    }

    fn send(&self, job: Job) {
        match &self.inline {
            Some((bytes, answer)) => {
                let Ok(pdf) = Pdf::new(bytes.clone()) else {
                    return;
                };
                let pages = pdf.pages();
                let jobs: Vec<Job> = match job {
                    Job::Index(from) => round(from, pages.len()).map(Job::Index).collect(),
                    job => vec![job],
                };
                for job in jobs {
                    let _ = answer.unbounded_send(run(pages, &RenderCache::new(), job, &self.wanted));
                }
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

    /// Allow another read after the canvas drops the completed page.
    pub fn forget_text(&mut self, page: usize) {
        self.texts.remove(&page);
    }

    /// Index every page for find, once, from page `from` (from 0) round to the one before it: each page between other
    /// jobs, so pages to draw or read never wait on more than one page being indexed (a few milliseconds).
    pub fn index(&mut self, from: usize) {
        if !self.indexing {
            self.indexing = true;
            self.send(Job::Index(from));
        }
    }
}

/// How many pages the render thread draws with one hayro cache before it starts a fresh one. hayro keeps every glyph
/// it rasterizes, at every scale, for as long as the cache lives, and has no way to trim it: on the 541-page textbook
/// about 0.4 MB a page and zoom step. A fresh cache every so many draws keeps that to tens of MB, for one parse of the
/// fonts again on the draw after, on this thread.
pub const CACHE_DRAWS: usize = 96;

/// The draws made with the render thread's hayro cache.
#[derive(Default)]
struct CacheAge(usize);

impl CacheAge {
    /// A page is about to draw: whether the cache has drawn `CACHE_DRAWS` already, and starts afresh for this one.
    fn renew(&mut self) -> bool {
        let renew = self.0 >= CACHE_DRAWS;
        self.0 = if renew { 1 } else { self.0 + 1 };
        renew
    }
}

/// The pages from `from` to the last, then from the first to the one before `from`.
fn round(from: usize, pages: usize) -> impl Iterator<Item = usize> {
    let from = from.min(pages);
    (from..pages).chain(0..from)
}

fn work(pdf: Pdf, inbox: mpsc::Receiver<Job>, wanted: Arc<Wanted>, answer: answers::UnboundedSender<Done>) {
    let pages = pdf.pages();
    let mut cache = RenderCache::new();
    let mut age = CacheAge::default();
    // The pages still to index, each done only when no other job waits.
    let mut indexing: std::collections::VecDeque<usize> = Default::default();
    loop {
        let job = match indexing.front().copied() {
            None => match inbox.recv() {
                Ok(job) => job,
                Err(_) => return,
            },
            Some(page) => match inbox.try_recv() {
                Ok(job) => job,
                // Nothing else waits: index the next page.
                Err(mpsc::TryRecvError::Empty) => {
                    indexing.pop_front();
                    if answer
                        .unbounded_send(run(pages, &cache, Job::Index(page), &wanted))
                        .is_err()
                    {
                        return;
                    }
                    continue;
                }
                Err(mpsc::TryRecvError::Disconnected) => return,
            },
        };
        if let Job::Index(from) = job {
            indexing = round(from, pages.len()).collect();
            continue;
        }
        if matches!(job, Job::Render(_) | Job::Tile(_)) && age.renew() {
            cache = RenderCache::new();
        }
        if answer.unbounded_send(run(pages, &cache, job, &wanted)).is_err() {
            return;
        }
    }
}

/// Do one job: draw a page still wanted, read a page's text, or index a page.
fn run<'a>(pages: &'a Pages<'a>, cache: &RenderCache<'a>, job: Job, wanted: &Wanted) -> Done {
    match job {
        Job::Tile(key) => {
            let still = wanted.tiles.lock().map(|wanted| wanted.contains(&key)).unwrap_or(false);
            let image = pages.get(key.page).filter(|_| still).and_then(|sheet| {
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw_tile(sheet, cache, key)))
                    .ok()
                    .flatten()
            });
            Done::Tile(key, image)
        }
        Job::Render(key) => {
            let still = wanted.pages.lock().map(|wanted| wanted.contains(&key)).unwrap_or(false);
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
                    match drawn.ok().and_then(|pixmap| bgra(pixmap, key.theme)) {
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
                        let (text, glyphs, ink) = super::pdf::content_of(sheet, start);
                        let links = super::pdf::links_of(pages, sheet, start);
                        PageText {
                            blocks: crate::pdf_blocks::Blocks::of(&glyphs),
                            text,
                            glyphs,
                            ink,
                            links,
                        }
                    }))
                    .ok()
                })
                .unwrap_or_default();
            Done::Text(page, Arc::new(text))
        }
        Job::Index(page) => {
            let index = pages
                .get(page)
                .and_then(|sheet| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let start: Affine = sheet.initial_transform(true).to_kurbo();
                        PageIndex::of(&super::pdf::text_of(sheet, start).1)
                    }))
                    .ok()
                })
                .unwrap_or_default();
            Done::Indexed(page, Arc::new(index))
        }
    }
}

/// Draw one tile: the page at its bucket's scale, shifted so the tile's corner is the buffer's, into a buffer of the
/// tile's size alone, then recoloured for its theme as a page is.
fn draw_tile<'a>(
    sheet: &'a hayro::hayro_syntax::page::Page<'a>,
    cache: &RenderCache<'a>,
    key: TileKey,
) -> Option<Arc<RenderImage>> {
    use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
    let (wide, high) = tile_pixels(
        page_pixels(sheet.render_dimensions(), key.bucket),
        u32::from(key.col),
        u32::from(key.row),
    )?;
    let scale = f64::from(bucket_scale(key.bucket));
    let corner = (
        -f64::from(u32::from(key.col) * TILE),
        -f64::from(u32::from(key.row) * TILE),
    );
    let start: Affine = sheet.initial_transform(true).to_kurbo();
    let transform = Affine::translate(corner) * Affine::scale(scale) * start;
    let mut ctx = RenderContext::new(wide as u16, high as u16);
    hayro::render_into(
        sheet,
        cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &mut ctx,
        transform,
    );
    ctx.flush();
    let mut pixmap = Pixmap::new(wide as u16, high as u16);
    ctx.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        },
    );
    bgra(pixmap, key.theme)
}

/// hayro's pixmap as a GPUI image in `theme`. Opaque on white, so premultiplied is plain: recolour, red and blue
/// swapped for BGRA, in the pixmap's own buffer: the page is never copied. One page at a time draws its pages this way
/// too (`pdf.rs`).
pub(crate) fn bgra(pixmap: hayro::vello_cpu::Pixmap, theme: Theme) -> Option<Arc<RenderImage>> {
    let (wide, high) = (u32::from(pixmap.width()), u32::from(pixmap.height()));
    let mut pixels = pixmap.take_rgba8(hayro::vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied);
    theme.recolour(&mut pixels, true);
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
    fn the_render_threads_hayro_cache_starts_afresh_every_so_many_draws() {
        let mut age = CacheAge::default();
        let renewed: Vec<usize> = (1..=CACHE_DRAWS * 3 + 1).filter(|_| age.renew()).collect();
        assert_eq!(
            renewed,
            [CACHE_DRAWS + 1, 2 * CACHE_DRAWS + 1, 3 * CACHE_DRAWS + 1],
            "after {CACHE_DRAWS} draws each, never before"
        );
    }

    #[test]
    fn the_engine_draws_a_wanted_page_and_reads_its_text() {
        let bytes = super::super::pdf::tests::pdf(2);
        let (mut engine, opened, mut answered) = Engine::open(Arc::new(bytes)).expect("opens");
        assert_eq!(opened.sizes, [(612., 792.), (612., 792.)]);
        let key = Key {
            page: 1,
            bucket: 0,
            theme: Theme::Light,
        };
        engine.want(&[key]);
        engine.text(1);
        let mut drawn = None;
        let mut text = None;
        while drawn.is_none() || text.is_none() {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Page(at, image) => drawn = Some((at, image)),
                Done::Text(page, read) => text = Some((page, read)),
                Done::Skipped(at) => panic!("skipped {at:?}"),
                Done::Indexed(..) => panic!("indexed without being asked"),
                Done::Tile(..) => panic!("a tile without being asked"),
            }
        }
        let (at, image) = drawn.unwrap();
        assert_eq!(at, key);
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (612, 792));
        assert_eq!(text.unwrap().0, 1);
    }

    #[test]
    fn a_page_asked_in_two_themes_draws_twice_each_recoloured_for_its_own() {
        let (mut engine, _, mut answered) = Engine::open(Arc::new(super::super::pdf::tests::pdf(1))).expect("opens");
        let key = |theme| Key {
            page: 0,
            bucket: 0,
            theme,
        };
        engine.want(&[key(Theme::Light), key(Theme::Dark)]);
        let mut drawn = std::collections::HashMap::new();
        while drawn.len() < 2 {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Page(at, image) => {
                    drawn.insert(at, image);
                }
                Done::Skipped(at) => panic!("skipped {at:?}"),
                Done::Text(..) | Done::Indexed(..) | Done::Tile(..) => {}
            }
        }
        // The page's margin, top left, in BGRA: white as drawn, the dark paper on Dark.
        let margin = |theme| drawn[&key(theme)].as_bytes(0).expect("one frame")[..4].to_vec();
        assert_eq!(margin(Theme::Light), [255, 255, 255, 255]);
        let paper = Theme::Dark.paper();
        let expected = [paper as u8, (paper >> 8) as u8, (paper >> 16) as u8, 255];
        assert!(
            margin(Theme::Dark)
                .iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 2),
            "{:?}",
            margin(Theme::Dark)
        );
    }

    /// How long recolouring takes on a real PDF, a page at the bucket Fit width draws at in a 380 and a 720 px pane on
    /// a Retina screen, against drawing it.
    /// `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf_engine::tests::theme_bench --ignored --nocapture`.
    /// Without `PDF_BENCH` it does nothing.
    #[test]
    #[ignore]
    fn theme_bench() {
        use std::time::Instant;
        let Ok(path) = std::env::var("PDF_BENCH") else {
            return;
        };
        let bytes = std::fs::read(&path).expect("the PDF reads");
        let pdf = Pdf::new(Arc::new(bytes)).expect("opens");
        let pages = pdf.pages();
        let cache = RenderCache::new();
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.;
        // The tables are made once, on first use.
        for theme in [Theme::Sepia, Theme::Dark] {
            let started = Instant::now();
            theme.recolour(&mut [255; 4], true);
            println!("{theme:?} tables made in {:.1} ms", ms(started));
        }
        for pane in [380f32, 720.] {
            let size = pages[0].render_dimensions();
            let fit = (pane - 2. * super::super::pdf_layout::GAP) / size.0;
            let at = capped_bucket(size, fit * 2.);
            let scale = bucket_scale(at);
            let (mut draw, mut times) = (0., [Vec::new(), Vec::new(), Vec::new()]);
            let sample: Vec<usize> = (0..pages.len()).step_by((pages.len() / 60).max(1)).collect();
            let mut pixels_each = 0;
            for &page in &sample {
                let started = Instant::now();
                let pixmap = hayro::render(
                    &pages[page],
                    &cache,
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &PixmapSettings {
                        x_scale: scale,
                        y_scale: scale,
                        bg_color: WHITE,
                    },
                );
                draw += ms(started);
                let pixels = pixmap.data_as_u8_slice().to_vec();
                pixels_each = pixels.len() / 4;
                for (n, theme) in Theme::ALL.into_iter().enumerate() {
                    let mut copy = pixels.clone();
                    let started = Instant::now();
                    theme.recolour(&mut copy, true);
                    times[n].push(ms(started));
                }
            }
            println!(
                "{pane} px pane, bucket {at} ({:.2} px/pt, {:.1} MP a page), {} pages: draw {:.2} ms a page",
                scale,
                pixels_each as f64 / 1e6,
                sample.len(),
                draw / sample.len() as f64
            );
            for (theme, mut times) in Theme::ALL.into_iter().zip(times) {
                times.sort_by(f64::total_cmp);
                let mean = times.iter().sum::<f64>() / times.len() as f64;
                let p95 = times[(times.len() * 95 / 100).min(times.len() - 1)];
                println!(
                    "  {theme:?}: recolour {mean:.2} ms a page (p95 {p95:.2}, max {:.2})",
                    times[times.len() - 1]
                );
            }
        }
    }

    #[test]
    fn a_tile_is_the_part_of_the_page_at_its_place_in_the_grid_down_to_the_pixel() {
        let (mut engine, _, mut answered) = Engine::open(Arc::new(super::super::pdf::tests::pdf(1))).expect("opens");
        // Bucket 8 is 4 px a point: 2448 by 3168, a grid of 3 by 4 tiles, the last of them 400 by 96.
        let page = Key {
            page: 0,
            bucket: 8,
            theme: Theme::Dark,
        };
        assert_eq!(page_pixels((612., 792.), 8), (2448, 3168));
        assert_eq!(tile_pixels((2448, 3168), 1, 1), Some((1024, 1024)));
        assert_eq!(tile_pixels((2448, 3168), 2, 3), Some((400, 96)));
        assert_eq!(tile_pixels((2448, 3168), 3, 0), None);
        assert_eq!(tile_pixels((2448, 3168), 0, 4), None);
        let tile = |col, row| TileKey {
            page: 0,
            bucket: 8,
            theme: Theme::Dark,
            col,
            row,
        };
        let tiles = [tile(0, 0), tile(1, 1), tile(2, 3)];
        engine.want(&[page]);
        engine.want_tiles(&tiles);
        let (mut whole, mut drawn) = (None, std::collections::HashMap::new());
        while whole.is_none() || drawn.len() < tiles.len() {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Page(_, image) => whole = Some(image),
                Done::Tile(key, image) => {
                    drawn.insert(key, image.expect("the tile draws"));
                }
                Done::Skipped(at) => panic!("skipped {at:?}"),
                Done::Text(..) | Done::Indexed(..) => {}
            }
        }
        let whole = whole.unwrap();
        let whole_bytes = whole.as_bytes(0).expect("one frame");
        let whole_wide = whole.size(0).width.0 as usize;
        for key in tiles {
            let image = &drawn[&key];
            let size = image.size(0);
            let (wide, high) = (size.width.0 as usize, size.height.0 as usize);
            let expected = tile_pixels((2448, 3168), u32::from(key.col), u32::from(key.row)).unwrap();
            assert_eq!((wide as u32, high as u32), expected);
            let bytes = image.as_bytes(0).expect("one frame");
            let (x0, y0) = (key.col as usize * TILE as usize, key.row as usize * TILE as usize);
            let mut differ = 0;
            for y in 0..high {
                let from = ((y0 + y) * whole_wide + x0) * 4;
                differ += bytes[y * wide * 4..(y + 1) * wide * 4]
                    .iter()
                    .zip(&whole_bytes[from..from + wide * 4])
                    .filter(|(a, b)| a.abs_diff(**b) > 2)
                    .count();
            }
            assert_eq!(differ, 0, "tile {key:?} differs from the page drawn whole");
        }
    }

    /// How long a tile takes on a real PDF at 400% and 800% on a 2x screen (8 and 16 px a point), against the page
    /// drawn whole at the capped bucket: a tile in the middle of the page and one at its top left, recoloured.
    /// `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf_engine::tests::tile_bench --ignored --nocapture`.
    /// Without `PDF_BENCH` it does nothing.
    #[test]
    #[ignore]
    fn tile_bench() {
        use std::time::Instant;
        let Ok(path) = std::env::var("PDF_BENCH") else {
            return;
        };
        let bytes = std::fs::read(&path).expect("the PDF reads");
        let pdf = Pdf::new(Arc::new(bytes)).expect("opens");
        let pages = pdf.pages();
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.;
        let sample: Vec<usize> = (0..pages.len()).step_by((pages.len() / 40).max(1)).collect();
        let stats = |mut times: Vec<f64>| {
            times.sort_by(f64::total_cmp);
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            let p95 = times[(times.len() * 95 / 100).min(times.len() - 1)];
            format!("mean {mean:.1} ms, p95 {p95:.1}, max {:.1}", times[times.len() - 1])
        };
        println!("{path}: {} pages, {} sampled", pages.len(), sample.len());
        for (zoom, asked) in [("400%", 8.), ("800%", 16.)] {
            let at = bucket(asked);
            let size = pages[0].render_dimensions();
            let grid = page_pixels(size, at);
            println!(
                "{zoom} on a 2x screen: bucket {at}, a page of {:.0} MP, {} by {} tiles",
                f64::from(grid.0) * f64::from(grid.1) / 1e6,
                grid.0.div_ceil(TILE),
                grid.1.div_ceil(TILE)
            );
            for (place, col, row) in [("middle", grid.0 / TILE / 2, grid.1 / TILE / 2), ("top left", 0, 0)] {
                for theme in [Theme::Light, Theme::Dark] {
                    // A fresh cache for each page, as the first draw of it is.
                    let (mut cold, mut warm) = (Vec::new(), Vec::new());
                    for &page in &sample {
                        let cache = RenderCache::new();
                        let key = TileKey {
                            page,
                            bucket: at,
                            theme,
                            col: col as u16,
                            row: row as u16,
                        };
                        let started = Instant::now();
                        let first = draw_tile(&pages[page], &cache, key);
                        cold.push(ms(started));
                        assert!(first.is_some());
                        let started = Instant::now();
                        draw_tile(&pages[page], &cache, key);
                        warm.push(ms(started));
                    }
                    println!(
                        "  {place} tile, {theme:?}: first draw {}; again {}",
                        stats(cold),
                        stats(warm)
                    );
                }
            }
        }
        // The page drawn whole at the capped bucket, for scale.
        let capped = capped_bucket(pages[0].render_dimensions(), 16.);
        let times: Vec<f64> = sample
            .iter()
            .map(|&page| {
                let cache = RenderCache::new();
                let scale = bucket_scale(capped);
                let started = Instant::now();
                let pixmap = hayro::render(
                    &pages[page],
                    &cache,
                    &InterpreterSettings::default(),
                    &RenderSettings::default(),
                    &PixmapSettings {
                        x_scale: scale,
                        y_scale: scale,
                        bg_color: WHITE,
                    },
                );
                bgra(pixmap, Theme::Light);
                ms(started)
            })
            .collect();
        println!(
            "the page whole at the capped bucket {capped}: first draw {}",
            stats(times)
        );
    }

    #[test]
    fn an_ask_no_longer_wanted_is_skipped() {
        let (mut engine, _, mut answered) = Engine::open(Arc::new(super::super::pdf::tests::pdf(3))).expect("opens");
        let key = |page| Key {
            page,
            bucket: 0,
            theme: Theme::Light,
        };
        let (first, second) = (key(0), key(2));
        // Hold the thread on a page while the view changes its mind.
        engine.want(&[first, second]);
        engine.want(&[first]);
        let mut seen = Vec::new();
        while seen.len() < 2 {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Page(at, _) => seen.push((at, true)),
                Done::Skipped(at) => seen.push((at, false)),
                Done::Text(..) | Done::Indexed(..) | Done::Tile(..) => {}
            }
        }
        assert!(seen.contains(&(second, false)), "{seen:?}");
    }

    #[test]
    fn indexing_goes_round_from_the_page_asked_once_and_a_page_to_draw_never_waits_for_the_rest() {
        let stream = "BT /F1 12 Tf 72 720 Td (loss function) Tj ET";
        let bytes = super::super::pdf::tests::pdf_built(200, stream, "", "");
        let (mut engine, _, mut answered) = Engine::open(Arc::new(bytes)).expect("opens");
        engine.index(150);
        engine.index(0);
        // Asked once the index has started: drawn between two pages of it, long before its end.
        let key = Key {
            page: 7,
            bucket: 0,
            theme: Theme::Light,
        };
        engine.want(&[key]);
        let mut order = Vec::new();
        let mut drawn_after = None;
        while order.len() < 200 {
            match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
                Done::Indexed(page, index) => {
                    assert!(index.has_text());
                    order.push(page);
                }
                Done::Page(at, _) => drawn_after = Some((at, order.len())),
                Done::Skipped(at) => panic!("skipped {at:?}"),
                Done::Text(page, _) => panic!("the text of page {page} without being asked"),
                Done::Tile(..) => panic!("a tile without being asked"),
            }
        }
        let expected: Vec<usize> = (150..200).chain(0..150).collect();
        assert_eq!(
            order, expected,
            "from page 151 round, each page once, the second ask ignored"
        );
        let (at, after) = drawn_after.expect("the page drew");
        assert_eq!(at, key);
        assert!(after < 100, "drawn after {after} indexed pages");
    }

    /// How long find takes on a real PDF: indexing every page on the render thread with a word's count streaming in,
    /// and searching the whole index again as a new query does.
    /// `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf_engine::tests::find_bench --ignored --nocapture`.
    /// Without `PDF_BENCH` it does nothing.
    #[test]
    #[ignore]
    fn find_bench() {
        use super::super::pdf_find::Find;
        use std::time::Instant;
        let Ok(path) = std::env::var("PDF_BENCH") else {
            return;
        };
        let bytes = std::fs::read(&path).expect("the PDF reads");
        let started = Instant::now();
        let (mut engine, opened, mut answered) = Engine::open(Arc::new(bytes)).expect("opens");
        let pages = opened.sizes.len();
        let ms = |since: Instant| since.elapsed().as_secs_f64() * 1000.;
        println!("{path}: {pages} pages, opened in {:.0} ms", ms(started));
        let started = Instant::now();
        let mut find = Find::new(pages);
        find.start("loss", 0);
        engine.index(0);
        let (mut indexed, mut first, mut kept) = (0, None, 0);
        while indexed < pages {
            if let Done::Indexed(page, index) =
                futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer")
            {
                indexed += 1;
                kept += index.bytes();
                if find.indexed(page, index) {
                    first = Some(ms(started));
                }
            }
        }
        println!(
            "\"loss\": first match shown after {:.0} ms, full count {} after {:.0} ms; index {:.1} MB",
            first.unwrap_or(f64::NAN),
            find.matches().unwrap().label(),
            ms(started),
            kept as f64 / 1e6
        );
        for query in ["loss function", "the"] {
            let started = Instant::now();
            let (generation, found) = find.start(query, 0).expect("a query").run();
            find.searched(generation, found);
            println!(
                "\"{query}\" over the whole index: {} in {:.1} ms",
                find.matches().unwrap().label(),
                ms(started)
            );
        }
    }
}
