//! How fast and how light the PDF reader is on real PDFs, step by step: reading the file, opening it, the first page's
//! pixels, every page drawn at Fit width and at 200%, each page's text, its blocks and its find index, and the memory
//! each takes. Local only: the PDFs never enter the repository.
//!
//! One PDF, every measurement:
//! `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf_speed_tests::book --ignored --nocapture --test-threads=1`
//! A folder of PDFs, one line each (opens, pages drawn, slowest page, what hayro warned of):
//! `PDF_CORPUS=dir cargo test --release -p nexus-desktop-side -- pdf_speed_tests::corpus --ignored --nocapture --test-threads=1`
//! Set `PDF_REDRAW=1` to time a second draw and compare every pixel.
//! Without the variable each does nothing.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use hayro::hayro_interpret::kurbo::Affine;
use hayro::hayro_interpret::{InterpreterSettings, InterpreterWarning, TransformExt};
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use super::super::pdf_engine::{self, CACHE_DRAWS, Done, Engine, Key, bucket, bucket_scale, capped_bucket};
use super::super::pdf_find::PageIndex;
use super::super::pdf_theme::Theme;
use super::super::reader;

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.
}

/// p50, p95 and max of `values`, and their sum.
fn spread(mut values: Vec<f64>) -> (f64, f64, f64, f64) {
    if values.is_empty() {
        return (f64::NAN, f64::NAN, f64::NAN, 0.);
    }
    values.sort_by(f64::total_cmp);
    let at = |q: f64| values[((values.len() - 1) as f64 * q).round() as usize];
    (at(0.5), at(0.95), at(1.), values.iter().sum())
}

fn line(name: &str, unit: &str, values: Vec<f64>) {
    let count = values.len();
    let (p50, p95, max, sum) = spread(values);
    println!(
        "  {name:<46} p50 {p50:>8.2} {unit}  p95 {p95:>8.2} {unit}  max {max:>8.2} {unit}  sum {sum:>9.1} {unit}  (n={count})"
    );
}

/// The process's physical footprint and resident size, in MB (macOS; zero elsewhere).
fn memory_mb() -> (f64, f64) {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
        }
        let mut info = [0u64; 64];
        // SAFETY: flavor 2 (RUSAGE_INFO_V2) writes 168 bytes, inside the 512 given.
        let read = unsafe { proc_pid_rusage(std::process::id() as i32, 2, info.as_mut_ptr()) };
        if read == 0 {
            // After a 16-byte id and six counters: `ri_resident_size`, `ri_phys_footprint`.
            return (info[9] as f64 / 1_048_576., info[8] as f64 / 1_048_576.);
        }
    }
    (0., 0.)
}

/// The bucket Fit width draws at in a `pane` px wide view on a 2x screen.
fn fit_bucket(size: (f32, f32), pane: f32) -> i32 {
    let fit = (pane - 2. * super::super::pdf_layout::GAP) / size.0;
    capped_bucket(size, fit * 2.)
}

fn render<'a>(
    sheet: &'a hayro::hayro_syntax::page::Page<'a>,
    cache: &RenderCache<'a>,
    at: i32,
    settings: &InterpreterSettings,
) -> hayro::vello_cpu::Pixmap {
    let scale = bucket_scale(at);
    hayro::render(
        sheet,
        cache,
        settings,
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    )
}

/// Every measurement on one PDF.
#[test]
#[ignore]
fn book() {
    let Ok(path) = std::env::var("PDF_BENCH") else {
        return;
    };
    let pane: f32 = std::env::var("PDF_BENCH_PANE")
        .ok()
        .and_then(|pane| pane.parse().ok())
        .unwrap_or(720.);
    let (foot0, _) = memory_mb();
    println!("{path}");
    println!("build: {}", if cfg!(debug_assertions) { "debug" } else { "release" });

    // 1. The file: read as it is, and through base64 as a server's preview brings it (read, base64 out, base64 back).
    let started = Instant::now();
    let bytes = std::fs::read(&path).expect("the PDF reads");
    let read_ms = ms(started);
    let file_mb = bytes.len() as f64 / 1e6;
    let dir = std::path::Path::new(&path).parent().unwrap();
    let name = std::path::Path::new(&path).file_name().unwrap().to_str().unwrap();
    let started = Instant::now();
    let preview = nexus_workbench::output_files::read(dir, name).expect("the preview reads");
    let preview_ms = ms(started);
    let base64_mb = preview.data.as_ref().map_or(0, String::len) as f64 / 1e6;
    let started = Instant::now();
    let decoded = preview.bytes().expect("base64 decodes");
    let decode_ms = ms(started);
    assert_eq!(decoded, bytes);
    drop((preview, decoded));
    println!(
        "file {file_mb:.1} MB: read {read_ms:.1} ms; through base64 (read + base64 {base64_mb:.1} MB) {preview_ms:.1} ms, \
         decoded again {decode_ms:.1} ms; peak held in that path {:.1} MB",
        file_mb * 2. + base64_mb
    );

    // 2. Opening, as `Engine::open` does before its thread starts.
    let bytes = Arc::new(bytes);
    let started = Instant::now();
    let pdf = Pdf::new(bytes.clone()).expect("opens");
    let parse_ms = ms(started);
    let started = Instant::now();
    let pages = pdf.pages();
    let sizes: Vec<(f32, f32)> = pages.iter().map(|page| page.render_dimensions()).collect();
    let sizes_ms = ms(started);
    let started = Instant::now();
    let _labels = super::super::pdf_labels::PageLabels::read(&pdf);
    let labels_ms = ms(started);
    let started = Instant::now();
    let _info = super::super::pdf_citation::Info::read(&pdf);
    let info_ms = ms(started);
    let started = Instant::now();
    let _outline = super::super::pdf_outline::Outline::read(&pdf);
    let outline_ms = ms(started);
    println!(
        "{} pages, {} objects; open: xref + trailer {parse_ms:.1} ms, page tree + sizes {sizes_ms:.1} ms, labels {labels_ms:.1} ms, \
         info {info_ms:.1} ms, outline {outline_ms:.1} ms",
        pages.len(),
        pdf.len()
    );
    let (foot_open, _) = memory_mb();

    // 3. From nothing to the first page's pixels through the engine, as the reader opens a PDF.
    let first = fit_bucket(sizes[0], pane);
    let started = Instant::now();
    let (mut engine, opened, mut answered) = Engine::open(bytes.clone()).expect("opens");
    let open_ms = ms(started);
    engine.want(&[Key {
        page: 0,
        bucket: first,
        theme: Theme::Light,
    }]);
    loop {
        if let Done::Page(..) = futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer")
        {
            break;
        }
    }
    let first_ms = ms(started);
    engine.text(0);
    loop {
        if let Done::Text(..) = futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer")
        {
            break;
        }
    }
    let text_first_ms = ms(started);
    drop((engine, opened, answered));
    println!(
        "engine: open {open_ms:.1} ms, first page pixels at Fit width ({pane} px pane, 2x, bucket {first}) {first_ms:.1} ms, \
         its text {text_first_ms:.1} ms"
    );

    // 4. Every page drawn as the render thread draws them: one cache, fresh every `CACHE_DRAWS`.
    let warnings = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = warnings.clone();
    let settings = InterpreterSettings {
        warning_sink: Arc::new(move |warning: InterpreterWarning| {
            if let Ok(mut seen) = sink.lock() {
                seen.push(format!("{warning:?}"));
            }
        }),
        ..Default::default()
    };
    for (label, at_of) in [
        (
            "Fit width",
            Box::new(|size| fit_bucket(size, pane)) as Box<dyn Fn((f32, f32)) -> i32>,
        ),
        ("200% (4 px/pt)", Box::new(|size| capped_bucket(size, 4.))),
    ] {
        let (mut draw, mut convert, mut mp, mut copy) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut cache = RenderCache::new();
        let (before, _) = memory_mb();
        let mut peak = before;
        for (n, sheet) in pages.iter().enumerate() {
            if n % CACHE_DRAWS == 0 {
                cache = RenderCache::new();
            }
            let at = at_of(sizes[n]);
            let started = Instant::now();
            let pixmap = render(sheet, &cache, at, &settings);
            draw.push(ms(started));
            mp.push(f64::from(pixmap.width()) * f64::from(pixmap.height()) / 1e6);
            let started = Instant::now();
            let copied = pixmap.data_as_u8_slice().to_vec();
            copy.push(ms(started));
            drop(copied);
            let started = Instant::now();
            let image = pdf_engine::bgra(pixmap, Theme::Light);
            convert.push(ms(started));
            drop(image);
            if n % 16 == 0 {
                peak = peak.max(memory_mb().0);
            }
        }
        println!("every page at {label}, one thread:");
        line("draw (hayro)", "ms", draw);
        line("to a GPUI image (recolour in place)", "ms", convert);
        line("  a copy of the page's pixels, for scale", "ms", copy);
        line("megapixels a page", "MP", mp);
        println!(
            "  footprint grew {:+.0} MB while drawing (the hayro cache)",
            peak - before
        );
    }
    // 4b. What the reader perceives, every 5th page at Fit width: the same page drawn again (warm), at a quarter of the
    // pixels, and what a tile pool of 256 px tiles needs when blank tiles take nothing and grey tiles one byte a pixel.
    {
        let (mut warm, mut quarter, mut cold) = (Vec::new(), Vec::new(), Vec::new());
        let (mut full_bytes, mut pool_bytes, mut tiles_all, mut tiles_blank, mut tiles_grey) = (0f64, 0f64, 0, 0, 0);
        let mut tiles_ink = 0;
        let mut first_page_bgra: Option<Vec<u8>> = None;
        for n in (0..pages.len()).step_by(5) {
            let cache = RenderCache::new();
            let at = fit_bucket(sizes[n], pane);
            let started = Instant::now();
            let pixmap = render(&pages[n], &cache, at, &settings);
            cold.push(ms(started));
            let started = Instant::now();
            let _ = render(&pages[n], &cache, at, &settings);
            warm.push(ms(started));
            let started = Instant::now();
            let _ = render(&pages[n], &cache, at - 4, &settings);
            quarter.push(ms(started));
            let (w, h) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
            let px = pixmap.data_as_u8_slice();
            full_bytes += (w * h * 4) as f64;
            for ty in (0..h).step_by(256) {
                for tx in (0..w).step_by(256) {
                    let (tw, th) = ((w - tx).min(256), (h - ty).min(256));
                    let (mut blank, mut grey) = (true, true);
                    // The darkest pixel is the tile's ink if the tile is one ink over white.
                    let mut ink = [255u8; 3];
                    for y in ty..ty + th {
                        for p in px[(y * w + tx) * 4..(y * w + tx + tw) * 4].as_chunks::<4>().0 {
                            blank &= p[0] == 255 && p[1] == 255 && p[2] == 255;
                            grey &= p[0] == p[1] && p[1] == p[2];
                            if u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2])
                                < u32::from(ink[0]) + u32::from(ink[1]) + u32::from(ink[2])
                            {
                                ink = [p[0], p[1], p[2]];
                            }
                        }
                    }
                    // One ink over white, to within one level a channel: each pixel is white * (1 - a) + ink * a for one
                    // coverage a, so a byte of coverage and the tile's ink give it back.
                    let one_ink = !blank && !grey && {
                        let span = [
                            255 - i32::from(ink[0]),
                            255 - i32::from(ink[1]),
                            255 - i32::from(ink[2]),
                        ];
                        let widest = (0..3).max_by_key(|&c| span[c]).unwrap_or(0);
                        (ty..ty + th).all(|y| {
                            px[(y * w + tx) * 4..(y * w + tx + tw) * 4]
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .all(|p| {
                                    let a = f64::from(255 - i32::from(p[widest])) / f64::from(span[widest].max(1));
                                    (0..3).all(|c| {
                                        let expect = 255. - a * f64::from(span[c]);
                                        (expect - f64::from(p[c])).abs() <= 1.5
                                    })
                                })
                        })
                    };
                    tiles_all += 1;
                    if one_ink {
                        tiles_ink += 1;
                    }
                    if blank {
                        tiles_blank += 1;
                    } else if grey || one_ink {
                        tiles_grey += 1;
                        pool_bytes += (tw * th) as f64;
                    } else {
                        pool_bytes += (tw * th * 4) as f64;
                    }
                }
            }
            if first_page_bgra.is_none() {
                first_page_bgra = Some(px.to_vec());
            }
        }
        println!("perceived, every 5th page at Fit width:");
        line("first draw, fresh cache", "ms", cold);
        line("the same page again, warm cache", "ms", warm);
        line("at a quarter of the pixels (bucket - 4)", "ms", quarter);
        println!(
            "  256 px tiles: {tiles_all} in all, {tiles_blank} blank ({:.0}%), {tiles_grey} grey ({:.0}%), {tiles_ink} one ink \
             over white ({:.0}%); pool bytes (blank 0, grey or one ink 1 B/px, else 4) {:.1} MB vs {:.1} MB as whole BGRA \
             pages ({:.1}x less)",
            100. * tiles_blank as f64 / tiles_all as f64,
            100. * tiles_grey as f64 / tiles_all as f64,
            100. * tiles_ink as f64 / tiles_all as f64,
            pool_bytes / 1e6,
            full_bytes / 1e6,
            full_bytes / pool_bytes
        );
        // A page's last-seen pixels kept on disk, read back before anything is parsed.
        if let Some(bgra) = first_page_bgra {
            let file = std::env::temp_dir().join(format!("pdf-bench-preview-{}", std::process::id()));
            std::fs::write(&file, &bgra).unwrap();
            let started = Instant::now();
            let back = std::fs::read(&file).unwrap();
            let read_full = ms(started);
            let grey_quarter: Vec<u8> = bgra.as_chunks::<16>().0.iter().map(|p| p[1]).collect();
            std::fs::write(&file, &grey_quarter).unwrap();
            let started = Instant::now();
            let small = std::fs::read(&file).unwrap();
            let read_small = ms(started);
            let _ = std::fs::remove_file(&file);
            println!(
                "  a cached page read back from disk: {:.1} MB BGRA in {read_full:.2} ms; a {:.2} MB grey quarter preview in \
                 {read_small:.2} ms",
                back.len() as f64 / 1e6,
                small.len() as f64 / 1e6
            );
        }
    }
    let mut seen: Vec<String> = warnings.lock().unwrap().clone();
    seen.sort();
    seen.dedup_by(|a, b| a == b);
    println!("hayro warnings: {seen:?}");

    // 5. The same at Fit width over every core: each worker its own parse and cache.
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    let started = Instant::now();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let pdf = Pdf::new(bytes.clone()).expect("opens");
                let pages = pdf.pages();
                let cache = RenderCache::new();
                let settings = InterpreterSettings::default();
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(sheet) = pages.get(n) else {
                        break;
                    };
                    let pixmap = render(sheet, &cache, fit_bucket(sizes[n], pane), &settings);
                    drop(pdf_engine::bgra(pixmap, Theme::Light));
                }
            });
        }
    });
    println!(
        "every page at Fit width over {workers} threads: {:.0} ms wall",
        ms(started)
    );

    // 6. Each page's text (glyphs, ink, links), its lines and running heads, its blocks, its find index.
    let (mut text, mut lines, mut blocks, mut index, mut glyphs_n) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0);
    let (mut index_bytes, mut text_bytes) = (0usize, 0usize);
    let mut read = Vec::with_capacity(pages.len());
    for sheet in pages.iter() {
        let start: Affine = sheet.initial_transform(true).to_kurbo();
        let started = Instant::now();
        let (words, glyphs, ink) = super::super::pdf::content_of(sheet, start);
        let _links = super::super::pdf::links_of(pages, sheet, start);
        text.push(ms(started));
        glyphs_n += glyphs.len();
        text_bytes += words.len()
            + glyphs
                .iter()
                .map(|glyph| glyph.text.len() + std::mem::size_of_val(glyph))
                .sum::<usize>()
            + ink.len() * 16;
        let started = Instant::now();
        let _ = reader::lines(&glyphs);
        lines.push(ms(started));
        // The block under each line's start, as a smart zoom or a drag asks: every line of the page once.
        let started = Instant::now();
        for (from, _) in reader::lines(&glyphs).iter().step_by(4) {
            let [left, top, _, bottom] = glyphs[*from].rect;
            let _ = super::pdf_smart_zoom::text_block(&glyphs, left + 1., (top + bottom) / 2.);
        }
        blocks.push(ms(started));
        let started = Instant::now();
        let page_index = PageIndex::of(&glyphs);
        index.push(ms(started));
        index_bytes += page_index.bytes();
        read.push((glyphs, ink, sheet.render_dimensions().1));
    }
    println!("every page's text, one thread ({glyphs_n} glyphs):");
    line("glyphs + ink + links (interpret the page)", "ms", text);
    line("lines", "ms", lines);
    line("blocks (one per 4 lines, smart zoom finder)", "ms", blocks);
    line("find index of the page", "ms", index);
    let started = Instant::now();
    let running = (0..read.len())
        .map(|at| {
            reader::running_lines(at, |n| {
                read.get(n)
                    .map_or_else(reader::Page::default, |(glyphs, ink, height)| reader::Page {
                        blocks: None,
                        glyphs,
                        height: *height,
                        ink,
                    })
            })
            .len()
        })
        .sum::<usize>();
    println!(
        "  running heads of every page {:.1} ms ({running} lines); text kept {:.1} MB, find index {:.1} MB",
        ms(started),
        text_bytes as f64 / 1e6,
        index_bytes as f64 / 1e6
    );
    drop(read);

    // Include open time and consume images as they arrive, as the reader does.
    let started = Instant::now();
    let (mut engine, _, mut answered) = Engine::open(bytes.clone()).expect("opens");
    let keys: Vec<_> = sizes
        .iter()
        .enumerate()
        .map(|(page, &size)| Key {
            page,
            bucket: fit_bucket(size, pane),
            theme: Theme::Light,
        })
        .collect();
    engine.want(&keys);
    for _ in &keys {
        assert!(matches!(
            futures::executor::block_on(futures::StreamExt::next(&mut answered)),
            Some(Done::Page(..))
        ));
    }
    println!("every page at Fit width through the engine: {:.0} ms", ms(started));
    drop((engine, answered));
    first_pixels();

    // 7. The find index through the engine.
    let started = Instant::now();
    let (mut engine, _, mut answered) = Engine::open(bytes.clone()).expect("opens");
    engine.index(0);
    let mut indexes = vec![None; sizes.len()];
    let mut indexed = 0;
    while indexed < sizes.len() {
        if let Done::Indexed(page, index) =
            futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer")
        {
            indexes[page] = Some(index);
            indexed += 1;
        }
    }
    println!("find index of every page through the engine: {:.0} ms", ms(started));
    drop((engine, answered));

    // Time the cache read separately from PDF parsing and message delivery.
    {
        use crate::pdf_disk_cache::{Cache, CacheKey};
        let root = tempfile::tempdir().unwrap();
        let cache = Cache::at(root.path().into());
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let key = CacheKey::new(&bytes, modified);
        let indexes: Vec<_> = indexes.into_iter().map(Option::unwrap).collect();
        cache.store_index(key, &indexes).unwrap();
        drop(indexes);
        let dir = std::fs::read_dir(root.path()).unwrap().next().unwrap().unwrap().path();
        let size = std::fs::metadata(dir.join("index.bin")).unwrap().len();
        let mut reads = Vec::new();
        for _ in 0..11 {
            let started = Instant::now();
            let loaded = cache.load_index(CacheKey::new(&bytes, modified), sizes.len()).unwrap();
            reads.push(ms(started));
            assert_eq!(loaded.len(), sizes.len());
        }
        println!("warm find index: {size} bytes, median {:.2} ms", spread(reads).0);
    }

    // 8. The same over every core.
    let started = Instant::now();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                let pdf = Pdf::new(bytes.clone()).expect("opens");
                let pages = pdf.pages();
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(sheet) = pages.get(n) else {
                        break;
                    };
                    let start: Affine = sheet.initial_transform(true).to_kurbo();
                    let _ = PageIndex::of(&super::super::pdf::text_of(sheet, start).1);
                }
            });
        }
    });
    println!(
        "find index of every page over {workers} threads: {:.0} ms wall",
        ms(started)
    );

    // 9. Memory: a page's image at each zoom, and what opening held.
    let letter = sizes[0];
    for (label, at) in [
        ("Fit width", fit_bucket(letter, pane)),
        ("100% 2x", bucket(2.)),
        ("200% 2x", capped_bucket(letter, 4.)),
    ] {
        let (wide, high) = pdf_engine::page_pixels(letter, at);
        println!(
            "a page's image at {label}: {wide} x {high} px, {:.1} MB BGRA",
            f64::from(wide) * f64::from(high) * 4. / 1e6
        );
    }
    let (foot_end, _) = memory_mb();
    println!(
        "footprint: {foot0:.0} MB at start, {foot_open:.0} MB once open (+{:.0}), {foot_end:.0} MB at the end",
        foot_open - foot0
    );
}

/// From the PDF's bytes to the first page's pixels through the engine, 25 times: the median and the spread, so one
/// noisy run does not decide a comparison.
/// `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf_speed_tests::first_pixels --ignored --nocapture`.
#[test]
#[ignore]
fn first_pixels() {
    let Ok(path) = std::env::var("PDF_BENCH") else {
        return;
    };
    let bytes = Arc::new(std::fs::read(&path).expect("the PDF reads"));
    let first = fit_bucket(
        Pdf::new(bytes.clone()).expect("opens").pages()[0].render_dimensions(),
        720.,
    );
    let mut times = Vec::new();
    for _ in 0..25 {
        let started = Instant::now();
        let (mut engine, _, mut answered) = Engine::open(bytes.clone()).expect("opens");
        engine.want(&[Key {
            page: 0,
            bucket: first,
            theme: Theme::Light,
        }]);
        while !matches!(
            futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer"),
            Done::Page(..)
        ) {}
        times.push(ms(started));
    }
    line("bytes -> engine open -> first page pixels", "ms", times);
}

/// What opening a PDF holds, alone in its process: the file, hayro's parsed document (cross references, page tree),
/// and one page drawn and its cache.
/// `PDF_BENCH=book.pdf cargo test --release -p nexus-desktop-side -- pdf_speed_tests::open_memory --ignored --nocapture`.
#[test]
#[ignore]
fn open_memory() {
    let Ok(path) = std::env::var("PDF_BENCH") else {
        return;
    };
    let start = memory_mb().0;
    let bytes = Arc::new(std::fs::read(&path).expect("the PDF reads"));
    let read = memory_mb().0;
    let pdf = Pdf::new(bytes.clone()).expect("opens");
    let pages = pdf.pages();
    let sizes: Vec<(f32, f32)> = pages.iter().map(|page| page.render_dimensions()).collect();
    let _outline = super::super::pdf_outline::Outline::read(&pdf);
    let _labels = super::super::pdf_labels::PageLabels::read(&pdf);
    let opened = memory_mb().0;
    let cache = RenderCache::new();
    let image = pdf_engine::bgra(
        render(
            &pages[0],
            &cache,
            fit_bucket(sizes[0], 720.),
            &InterpreterSettings::default(),
        ),
        Theme::Light,
    );
    let drawn = memory_mb().0;
    println!(
        "{path}: file {:.1} MB held as {:+.1} MB; parsed document {:+.1} MB; first page drawn (image + cache) {:+.1} MB",
        bytes.len() as f64 / 1e6,
        read - start,
        opened - read,
        drawn - opened
    );
    drop(image);
}

/// The share of pixels (0 to 1) where hayro's drawing of `page` (from 1) differs from poppler's (`pdftoppm`) by more
/// than a third of the grey range, both at 108 dpi: a missing font, image or shading shows as a large share; antialiasing
/// alone stays under about 1%. None when `pdftoppm` is missing or the sizes differ.
fn differs_from_poppler(
    path: &std::path::Path,
    sheet: &hayro::hayro_syntax::page::Page<'_>,
    page: usize,
) -> Option<f64> {
    let scale = 1.5f32;
    let cache = RenderCache::new();
    let ours = hayro::render(
        sheet,
        &cache,
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    let out = std::env::temp_dir().join(format!("pdf-bench-poppler-{}-{page}", std::process::id()));
    let status = std::process::Command::new("pdftoppm")
        .args([
            "-cropbox",
            "-r",
            "108",
            "-f",
            &page.to_string(),
            "-l",
            &page.to_string(),
            "-singlefile",
        ])
        .arg(path)
        .arg(&out)
        .status()
        .ok()?;
    let file = out.with_extension("ppm");
    let ppm = std::fs::read(&file).ok();
    let _ = std::fs::remove_file(&file);
    let ppm = ppm.filter(|_| status.success())?;
    // P6 <width> <height> 255 <rgb bytes>
    let mut fields = Vec::new();
    let mut at = 0;
    while fields.len() < 4 {
        while ppm.get(at)?.is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !ppm.get(at)?.is_ascii_whitespace() {
            at += 1;
        }
        fields.push(String::from_utf8_lossy(&ppm[start..at]).into_owned());
    }
    let (wide, high): (usize, usize) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
    let theirs = &ppm[at + 1..];
    let (ow, oh) = (usize::from(ours.width()), usize::from(ours.height()));
    // Sizes can differ by a pixel from rounding: compare the common area.
    if ow.abs_diff(wide) > 2 || oh.abs_diff(high) > 2 {
        return None;
    }
    let (w, h) = (ow.min(wide), oh.min(high));
    let mine = ours.data_as_u8_slice();
    let grey = |r: u8, g: u8, b: u8| (u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10;
    let mut differ = 0usize;
    for y in 0..h {
        for x in 0..w {
            let a = &mine[(y * ow + x) * 4..];
            let b = theirs.get((y * wide + x) * 3..(y * wide + x) * 3 + 3)?;
            if grey(a[0], a[1], a[2]).abs_diff(grey(b[0], b[1], b[2])) > 85 {
                differ += 1;
            }
        }
    }
    Some(differ as f64 / (w * h) as f64)
}

/// One line per PDF under `PDF_CORPUS`: whether it opens, how long, every page drawn at Fit width (720 px, 2x) or
/// failed, the slowest page, and what hayro warned of (fonts it could not load, images it could not decode).
#[test]
#[ignore]
fn corpus() {
    let Ok(dir) = std::env::var("PDF_CORPUS") else {
        return;
    };
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(dir)];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")) {
                files.push(path);
            }
        }
    }
    files.sort();
    println!(
        "| PDF | MB | pages | open ms | page p50 ms | p95 | max (page) | text p50 ms | text max | failed pages | no-text pages | warnings | differs from poppler |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    let redraw = std::env::var("PDF_REDRAW").as_deref() == Ok("1");
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let Ok(bytes) = std::fs::read(&path) else {
            println!("| {name} | unreadable |");
            continue;
        };
        let mb = bytes.len() as f64 / 1e6;
        let bytes = Arc::new(bytes);
        let started = Instant::now();
        let opened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Pdf::new(bytes.clone()).map(|pdf| {
                let n = pdf.pages().len();
                (pdf, n)
            })
        }));
        let open_ms = ms(started);
        let pdf = match opened {
            Ok(Ok((pdf, n))) if n > 0 => pdf,
            Ok(Ok(_)) => {
                println!("| {name} | {mb:.1} | 0 | {open_ms:.0} | no pages |");
                continue;
            }
            Ok(Err(error)) => {
                println!("| {name} | {mb:.1} | - | {open_ms:.0} | does not open: {error:?} |");
                continue;
            }
            Err(_) => {
                println!("| {name} | {mb:.1} | - | {open_ms:.0} | panics on open |");
                continue;
            }
        };
        let warnings = Arc::new(Mutex::new(std::collections::BTreeMap::<String, usize>::new()));
        let sink = warnings.clone();
        let settings = InterpreterSettings {
            warning_sink: Arc::new(move |warning: InterpreterWarning| {
                if let Ok(mut seen) = sink.lock() {
                    *seen.entry(format!("{warning:?}")).or_default() += 1;
                }
            }),
            ..Default::default()
        };
        let pages = pdf.pages();
        let (mut draw, mut text, mut failed, mut empty, mut slowest) = (Vec::new(), Vec::new(), 0, 0, (0., 0));
        let mut cache = RenderCache::new();
        for (n, sheet) in pages.iter().enumerate() {
            if n % CACHE_DRAWS == 0 {
                cache = RenderCache::new();
            }
            let size = sheet.render_dimensions();
            let started = Instant::now();
            let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                pdf_engine::bgra(render(sheet, &cache, fit_bucket(size, 720.), &settings), Theme::Light)
            }));
            let took = ms(started);
            if took > slowest.0 {
                slowest = (took, n + 1);
            }
            draw.push(took);
            if redraw && let Ok(Some(first)) = &drawn {
                let started = Instant::now();
                let again = pdf_engine::bgra(render(sheet, &cache, fit_bucket(size, 720.), &settings), Theme::Light);
                let warm = ms(started);
                assert!(first.as_bytes(0) == again.unwrap().as_bytes(0), "{name} page {}", n + 1);
                println!("redraw {name} p{} {took:.2} ms -> {warm:.2} ms", n + 1);
            }
            if !matches!(drawn, Ok(Some(_))) {
                failed += 1;
            }
            let started = Instant::now();
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                super::super::pdf::content_of(sheet, sheet.initial_transform(true).to_kurbo())
                    .1
                    .len()
            }));
            text.push(ms(started));
            match read {
                Ok(0) => empty += 1,
                Ok(_) => {}
                Err(_) => failed += 1,
            }
        }
        let (p50, p95, _, _) = spread(draw);
        let (t50, _, tmax, _) = spread(text);
        // Against poppler, on up to 8 pages spread through the document: the worst page.
        let compare = if std::env::var("PDF_COMPARE").is_ok() {
            let step = (pages.len() / 8).max(1);
            let worst = (0..pages.len())
                .step_by(step)
                .take(8)
                .filter_map(|n| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        differs_from_poppler(&path, &pages[n], n + 1)
                    }))
                    .ok()
                    .flatten()
                    .map(|share| (share, n + 1))
                })
                .max_by(|a, b| a.0.total_cmp(&b.0));
            worst.map_or("-".to_string(), |(share, page)| {
                format!("{:.1}% (p{page})", share * 100.)
            })
        } else {
            "-".to_string()
        };
        println!(
            "| {name} | {mb:.1} | {} | {open_ms:.0} | {p50:.1} | {p95:.1} | {:.0} (p{}) | {t50:.1} | {tmax:.0} | {failed} | {empty} | {:?} | {compare} |",
            pages.len(),
            slowest.0,
            slowest.1,
            warnings.lock().unwrap()
        );
    }
}

fn draw_flate_twice() -> (f64, f64) {
    // zlib-compressed 2000 x 2000 gray samples of value 64, encoded as ASCII hex.
    let data = format!(
        "789cedc1010d000000c2a06aef9fca1e0e28{}e0dd0054ad24ee>",
        "0".repeat(7750)
    );
    let image = format!(
        "<< /Type /XObject /Subtype /Image /Width 2000 /Height 2000 /ColorSpace /DeviceGray \
        /BitsPerComponent 8 /Filter [/ASCIIHexDecode /FlateDecode] /Length {} >>\nstream\n{data}\nendstream",
        data.len()
    );
    let mut bytes = super::super::pdf::tests::pdf_with_objects(&["500 0 0 500 0 0 cm /Im Do"], "", &[image]);
    // Replace the unused font dictionary without shifting the cross-reference offsets.
    let start = bytes.windows(5).position(|w| w == b"/Font").unwrap();
    let end = start + bytes[start..].windows(8).position(|w| w == b">> >> >>").unwrap() + 5;
    bytes[start..end].fill(b' ');
    let resource = b"/XObject << /Im 5 0 R >>";
    bytes[start..start + resource.len()].copy_from_slice(resource);
    let pdf = Pdf::new(bytes).unwrap();
    let cache = RenderCache::new();
    let draw = || {
        let started = Instant::now();
        let pixels = render(&pdf.pages()[0], &cache, bucket(1.), &InterpreterSettings::default());
        (pixels, ms(started))
    };
    let (first, cold) = draw();
    let (second, warm) = draw();
    println!("Flate redraw {cold:.2} ms -> {warm:.2} ms");
    assert_eq!(&first.data_as_u8_slice()[4 * 612 * 400..][..4], &[64, 64, 64, 255]);
    assert!(first.data_as_u8_slice() == second.data_as_u8_slice());
    (cold, warm)
}

#[test]
fn flate_redraw_preserves_pixels() {
    draw_flate_twice();
}

#[test]
#[ignore = "release timing benchmark"]
fn flate_redraw_speed() {
    let (cold, warm) = draw_flate_twice();
    assert!(cold >= 5. * warm, "cold {cold} ms, warm {warm} ms");
}

/// Compare the same twenty consecutive turns, including the worker's first parse.
#[test]
#[ignore]
fn one_page_turns() {
    let Some(path) = std::env::var_os("PDF_BENCH") else {
        return;
    };
    let bytes = Arc::new(std::fs::read(path).expect("read benchmark PDF"));
    let mut fresh = Vec::new();
    let mut reused = Vec::new();
    let mut doc = None;
    for page in 1..=20 {
        let start = Instant::now();
        let drawn = crate::pdf::draw_pages(bytes.clone(), page, 1, 612., 2., Theme::Light).expect("standalone draw");
        fresh.push(ms(start));
        drop(drawn);
        let start = Instant::now();
        let worker = doc.get_or_insert_with(|| crate::pdf_onepage::OnePageDoc::new(bytes.clone()));
        let drawn = futures::executor::block_on(worker.draw(page, 1, 612., 2., Theme::Light)).expect("worker draw");
        reused.push(ms(start));
        drop(drawn);
    }
    line("One page: 20 page turns, standalone", "ms", fresh);
    line("One page: 20 page turns, worker", "ms", reused);
}
