use super::*;
use crate::pdf::tests::{pdf, pdf_built, pdf_pages};

#[test]
fn the_render_threads_hayro_cache_starts_afresh_every_so_many_draws() {
    let draws = CACHE_DRAWS / 4;
    let mut age = pool::CacheAge::default();
    let renewed: Vec<usize> = (1..=draws * 3 + 1).filter(|_| age.renew(4)).collect();
    assert_eq!(
        renewed,
        [draws + 1, 2 * draws + 1, 3 * draws + 1],
        "after {draws} draws each, never before"
    );
}

#[test]
fn an_ask_no_longer_wanted_is_skipped() {
    let (engine, _, mut answered) = Engine::open(Arc::new(pdf(3))).expect("opens");
    let (first, second) = (key(0), key(2));
    // Change the wanted set before either worker can check it.
    {
        let mut wanted = engine.wanted.pages.lock().unwrap();
        wanted.extend([first, second]);
        engine.send(Job::Render(first));
        engine.send(Job::Render(second));
        wanted.remove(&second);
    }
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
    let bytes = pdf_built(200, stream, "", "");
    let (mut engine, _, mut answered) = Engine::open(Arc::new(bytes)).expect("opens");
    engine.index(150);
    engine.index(0);
    // Asked once the index has started: drawn between two pages of it, long before its end.
    let key = Key {
        page: 7,
        bucket: -12,
        theme: Theme::Light,
    };
    let mut order = Vec::new();
    let mut drawn_after = None;
    while order.len() < 200 {
        match futures::executor::block_on(futures::StreamExt::next(&mut answered)).expect("an answer") {
            Done::Indexed(page, index) => {
                assert!(index.has_text());
                order.push(page);
                if order.len() == 1 {
                    engine.want(&[key]);
                }
            }
            Done::Page(at, _) => drawn_after = Some((at, order.len())),
            Done::Skipped(at) => panic!("skipped {at:?}"),
            Done::Text(page, _) => panic!("the text of page {page} without being asked"),
            Done::Tile(..) => panic!("a tile without being asked"),
        }
    }
    order.sort_unstable();
    let expected: Vec<usize> = (0..200).collect();
    assert_eq!(order, expected, "each page once, the second ask ignored");
    let (at, after) = drawn_after.expect("the page drew");
    assert_eq!(at, key);
    assert!(after < 100, "drawn after {after} indexed pages");
}

fn key(page: usize) -> Key {
    Key {
        page,
        bucket: -8,
        theme: Theme::Light,
    }
}

fn drawn(answered: &mut answers::UnboundedReceiver<Done>) -> Key {
    match futures::executor::block_on(futures::StreamExt::next(answered)) {
        Some(Done::Page(key, _)) => key,
        _ => panic!("expected a page drawing"),
    }
}

#[test]
fn the_pool_draws_pages_in_view_before_pages_around() {
    let (mut engine, _, mut answered) = Engine::open(Arc::new(pdf(40))).expect("opens");
    let mut missing: Vec<_> = (10..13).chain(0..10).chain(13..23).map(key).collect();
    for _ in 0..3 {
        engine.want_view(&missing, &(10..13));
        let at = drawn(&mut answered);
        assert!((10..13).contains(&at.page));
        assert!(missing.contains(&at));
        missing.retain(|k| *k != at);
        engine.settle(at);
    }
    engine.want_view(&missing, &(10..13));
    for _ in 0..20 {
        let at = drawn(&mut answered);
        assert!(missing.contains(&at));
        missing.retain(|k| *k != at);
    }
    assert!(missing.is_empty());
}

#[test]
fn a_page_that_takes_long_does_not_hold_up_the_others() {
    let slow = "10 10 1 1 re f\n".repeat(200_000);
    let bytes = pdf_pages(&[&slow, "", "", "", "", ""]);
    let (mut engine, _, mut answered) = Engine::open_with_workers(Arc::new(bytes), 2).expect("opens");
    engine.want(&(0..6).map(key).collect::<Vec<_>>());
    let pages: Vec<_> = (0..6).map(|_| drawn(&mut answered).page).collect();
    assert!(pages.iter().position(|&page| page == 0).unwrap() >= 3, "{pages:?}");
}

#[test]
fn dropping_the_engine_ends_every_worker() {
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};
    let (engine, _, _answered) = Engine::open(Arc::new(pdf(1))).expect("opens");
    let Jobs::Pool(pool) = &engine.jobs else {
        panic!("expected workers")
    };
    let live = pool.live();
    let wait_for = |count| {
        let start = Instant::now();
        while live.load(Ordering::SeqCst) != count {
            // Generous: threads start late on a busy machine.
            assert!(start.elapsed() < Duration::from_secs(10), "expected {count} workers");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    wait_for(pool::workers());
    drop(engine);
    wait_for(0);
}
