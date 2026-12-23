//! The outlines a note draws on a page or on the desk: the ring of a selected or typed-in card, the dashed outline left
//! at a lifted note's home, the edge a peeked card keeps: each the only signal of its state. (The flags and margin
//! markers keep their pastel fill, as the approved mock draws it; their label or icon carries them.) A note's hue is a pastel,
//! so it cannot be the line itself: on Light and Sepia paper it is under 3:1, and the app's foreground colour is no
//! better, as it follows the app's theme and not the page's (a dark page in a light app got a dark ring).
//!
//! Every outline is two-toned instead: the note ink (`CARD_INK`) with a white halo outside it. Whatever is behind, one
//! of the two tones is 3:1 or more against it (WCAG non-text contrast), and the ink is 3:1 or more against every hue,
//! so the line reads on the page, on the desk and on the card. Only palette tokens and the five hues are used.

use super::super::pdf_notes::CARD_INK;
use super::*;

/// The least contrast an outline has against what is behind it (WCAG 2.2, non-text contrast).
#[cfg(test)]
pub(super) const MIN_CONTRAST: f32 = 3.;

/// The halo's colour: the Light page's paper.
const HALO: u32 = 0xFFFFFF;

/// The inner tone of every outline.
pub(super) fn ink() -> Hsla {
    rgb(CARD_INK).into()
}

/// The outer tone of every outline.
pub(super) fn halo() -> Hsla {
    rgb(HALO).into()
}

/// A two-tone line `width` thick drawn outside a box as shadows: the ink next to the box, the halo 1 px beyond it.
pub(super) fn ring_shadows(width: f32) -> Vec<BoxShadow> {
    let around = |color: Hsla, spread: f32| BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(spread),
        inset: false,
    };
    // Painted in order: the halo first, the ink over its inner part.
    vec![around(halo(), width + 1.), around(ink(), width)]
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;
    use crate::palette::Palette;
    use crate::pdf_notes::Hue;
    use crate::pdf_theme::Theme;

    fn linear(channel: f32) -> f32 {
        if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(colour: Hsla) -> f32 {
        let c = colour.to_rgb();
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    /// The WCAG contrast ratio of two colours (opaque).
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The best an outline does against `ground`: its ink or its halo, whichever stands out.
    fn seen_on(ground: Hsla) -> f32 {
        contrast(ink(), ground).max(contrast(halo(), ground))
    }

    /// Every ground an outline can sit on: each page theme's paper, and the desk or ground round the pages under it, in
    /// a light and in a dark app.
    fn grounds() -> Vec<(String, Hsla)> {
        let mut grounds = Vec::new();
        for theme in Theme::ALL {
            grounds.push((format!("{} paper", theme.name()), rgb(theme.paper()).into()));
            for dark in [false, true] {
                let ground = super::super::page_ground(theme, Palette::solid_for(dark));
                let app = ["light", "dark"][usize::from(dark)];
                grounds.push((format!("{} ground in a {app} app", theme.name()), ground));
            }
        }
        grounds
    }

    #[test]
    fn every_outline_reads_on_every_page_and_desk_ground() {
        // The ring of a selected or typed-in card, the home outline and the peek edge, where the outline is the only
        // signal, are this ink and halo (`ring_shadows`, `paint_turned`, `home`, `edge`).
        for (name, ground) in grounds() {
            let seen = seen_on(ground);
            assert!(seen >= MIN_CONTRAST, "outlines are {seen:.2}:1 on the {name}");
        }
    }

    #[test]
    fn the_ink_reads_on_the_card_and_against_the_halo() {
        for hue in Hue::ALL {
            let fill: Hsla = rgb(hue.rgb()).into();
            assert!(contrast(ink(), fill) >= MIN_CONTRAST, "the ink on {}", hue.name());
        }
        assert!(contrast(ink(), halo()) >= MIN_CONTRAST);
    }

    #[test]
    fn the_swatch_ring_and_the_colour_dots_read_on_the_menu() {
        // A chosen swatch is ringed in the foreground over the menu (`strip`), a chosen dot is bordered in it (`hue_dots`).
        for dark in [false, true] {
            let palette = Palette::solid_for(dark);
            let seen = contrast(palette.foreground, palette.menu);
            assert!(
                seen >= MIN_CONTRAST,
                "the swatch ring is {seen:.2}:1 on a menu (dark app: {dark})"
            );
        }
    }

    #[test]
    fn what_the_old_outlines_missed() {
        // The ring was the app's foreground: dark in a light app, on a Dark page's near-black paper.
        let dark_paper: Hsla = rgb(Theme::Dark.paper()).into();
        assert!(contrast(Palette::solid_for(false).foreground, dark_paper) < MIN_CONTRAST);
        // And the hue edges (home outline, peek edge) were pastel on white. The flags and the passage flag and marker
        // keep their pastel fill, under 3:1 on white by design (PROVISIONAL, as the approved mock draws them): the
        // flag's page label carries it.
        let white: Hsla = rgb(Theme::Light.paper()).into();
        assert!(
            Hue::ALL
                .iter()
                .any(|hue| contrast(rgb(hue.rgb()).into(), white) < MIN_CONTRAST)
        );
    }
}
