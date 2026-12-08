use gpui_kit::{Bounds, point, px, size};

use super::{Foot, alphas, around, foot, snapped};
use crate::frost::{Look, Transparency};
use crate::palette::Palette;

fn looks() -> impl Iterator<Item = (Transparency, Look)> {
    [false, true].into_iter().flat_map(|dark| {
        let palette = Palette::solid_for(dark);
        Transparency::ALL.map(move |level| (level, Look::at(level, &palette)))
    })
}

#[test]
fn an_opaque_window_fades_into_its_own_color_and_a_see_through_one_splits_its_veil() {
    for (level, look) in looks() {
        match level {
            Transparency::Opaque => assert_eq!(foot(&look, false), Foot::Fade(look.veil)),
            _ => {
                let Foot::Split(ground) = foot(&look, false) else {
                    panic!("{level:?}: a see-through pane splits its ground");
                };
                assert_eq!((ground.h, ground.s, ground.l), (look.veil.h, look.veil.s, look.veil.l));
                assert_eq!(ground.a, look.pane_cover(), "{level:?}");
                // The IDE layout paints no veil to cut: a fill there would be a band.
                assert_eq!(foot(&look, true), Foot::Plain, "{level:?}");
            }
        }
    }
}

#[test]
fn the_split_layers_let_through_what_the_pane_does_on_every_row() {
    for (level, look) in looks() {
        let split = foot(&look, false);
        if !matches!(split, Foot::Split(_)) {
            continue;
        }
        let cover = look.pane_cover();
        for step in 0..=24 {
            let along = step as f32 / 24.;
            let (under, over) = alphas(split, along);
            let through = (1. - under) * (1. - over);
            assert!(
                (through - (1. - cover)).abs() < 1e-5,
                "{level:?} at {along}: {through} of the desktop shows, the pane lets {}",
                1. - cover
            );
        }
        assert_eq!(
            alphas(split, 0.),
            (cover, 0.),
            "{level:?}: the strip's top is the ground alone"
        );
        // The last rows above the dock hide the text as much as the pane can: at most a tenth shows.
        for along in [0.8, 0.9, 1.] {
            let (under, over) = alphas(split, along);
            assert!(
                under.abs() < 1e-6,
                "{level:?}: by {along} the ground is all over the text"
            );
            assert_eq!(over, cover);
            assert!(1. - over <= 0.1, "{level:?}: {} of the text shows", 1. - over);
        }
    }
}

#[test]
fn the_fade_rises_without_a_step() {
    let look = Look::at(Transparency::Opaque, &Palette::solid_for(true));
    let fade = foot(&look, false);
    let mut last = 0.;
    for step in 0..=48 {
        let (_, over) = alphas(fade, step as f32 / 48.);
        assert!(over >= last, "the fade falls back at step {step}");
        assert!(over - last < 0.1, "a step of {} at {step}", over - last);
        last = over;
    }
}

#[test]
fn the_opaque_fade_runs_from_clear_to_solid_and_plain_paints_nothing() {
    let look = Look::at(Transparency::Opaque, &Palette::solid_for(true));
    let fade = foot(&look, false);
    assert_eq!(alphas(fade, 0.), (0., 0.));
    assert_eq!(alphas(fade, 1.), (0., 1.));
    assert_eq!(alphas(Foot::Plain, 0.5), (0., 0.));
}

#[test]
fn the_strip_lies_on_whole_device_pixels() {
    // 24 logical pixels at 1.6 from a fractional top: 38 or 39 rows, edge to edge with no gap.
    let strip = Bounds::new(point(px(10.3), px(100.2)), size(px(500.), px(24.)));
    let rows = snapped(strip, 1.6);
    assert!((38..=39).contains(&rows.len()), "{} rows", rows.len());
    for pair in rows.windows(2) {
        assert_eq!(pair[0].bottom(), pair[1].top());
    }
    for row in &rows {
        let top = f32::from(row.top()) * 1.6;
        assert!((top - top.round()).abs() < 1e-3, "a row starts between pixels: {top}");
    }
}

#[test]
fn the_veil_covers_the_window_around_the_strip_and_not_in_it() {
    let room = Bounds::new(point(px(0.), px(0.)), size(px(1000.), px(800.)));
    let hole = Bounds::new(point(px(300.), px(600.)), size(px(700.), px(24.)));
    let parts = around(room, hole);
    let area = |b: &Bounds<gpui_kit::Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
    let covered: f32 = parts.iter().map(area).sum();
    assert!((covered - (area(&room) - area(&hole))).abs() < 1e-2);
    assert!(parts.iter().all(|part| part.intersect(&hole).is_empty()));
}
