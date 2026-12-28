//! The PDF reader's page themes: Light (the page as drawn), Sepia (warm paper, dark brown ink) and Dark (near-black
//! paper, light grey ink). A page is recoloured on the render thread right after it draws, before the view keeps it,
//! so a theme never parses or draws the PDF again. Each pixel's lightness moves onto the theme's scale from paper to
//! ink (white becomes the paper, black the ink) while its hue and chroma stay, in OKLab: on Dark paper, text and greys
//! turn their lightness over, but a colour fill (chroma above a small threshold) keeps its own lightness, gently
//! lifted, so a pale cyan stays a cyan instead of turning dark teal and a figure is not a photo negative, and on
//! Sepia a colour keeps its own hue over the warm paper. Grey pixels (most of a page: paper and text) map through a
//! table of 256, coloured ones through a table over their colour at 6 bits a channel, each made once on first use
//! (25 to 60 ms, on the render thread). Measured on a 541-page textbook (release build, Apple silicon), a page at the
//! bucket Fit width draws at in a 720 px pane on a Retina screen (2.7 MP): ~2.2 ms to recolour (p95 2.4 ms), where
//! Light's plain red and blue swap takes ~0.75 ms, against ~7.5 ms to draw it.

use std::sync::OnceLock;

use gpui_kit::{Hsla, hsla};
use serde::{Deserialize, Serialize};

/// How a PDF's pages are coloured.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Light,
    Sepia,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Light, Theme::Sepia, Theme::Dark];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Light => "Light",
            Theme::Sepia => "Sepia",
            Theme::Dark => "Dark",
        }
    }

    /// The theme after this one, round to the first.
    pub fn next(self) -> Self {
        match self {
            Theme::Light => Theme::Sepia,
            Theme::Sepia => Theme::Dark,
            Theme::Dark => Theme::Light,
        }
    }

    /// The paper, as 0xRRGGBB: what white on the page becomes.
    pub fn paper(self) -> u32 {
        match self {
            Theme::Light => 0xFFFFFF,
            Theme::Sepia => 0xF4ECD8,
            Theme::Dark => 0x1C1C1E,
        }
    }

    /// The ink, as 0xRRGGBB: what black on the page becomes. Dark's is a light grey, softer than white.
    pub fn ink(self) -> u32 {
        match self {
            Theme::Light => 0x000000,
            Theme::Sepia => 0x3B2F23,
            Theme::Dark => 0xD6D6D8,
        }
    }

    /// Selected text: a clear blue over the paper, as macOS selects, in either app theme (the app's focus colour faded
    /// too far on paper); on Dark a deeper, more opaque blue that the light ink still reads on.
    pub fn selection(self) -> Hsla {
        match self {
            Theme::Light => hsla(211. / 360., 0.95, 0.55, 0.36),
            Theme::Sepia => hsla(211. / 360., 0.8, 0.5, 0.3),
            Theme::Dark => hsla(211. / 360., 0.9, 0.55, 0.42),
        }
    }

    /// Find's tints: every match, and the one shown, stronger. Light keeps the app's find colours; Sepia's are a step
    /// stronger on the warm paper; Dark's a muted amber, the one shown orange.
    pub fn find(self) -> (Hsla, Hsla) {
        match self {
            Theme::Light => crate::ui::find_bar::mark_colors(),
            Theme::Sepia => (hsla(0.13, 0.95, 0.5, 0.38), hsla(0.08, 0.95, 0.52, 0.62)),
            Theme::Dark => (hsla(40. / 360., 0.65, 0.5, 0.34), hsla(0.08, 0.8, 0.48, 0.5)),
        }
    }

    /// Recolour `pixels`, opaque RGBA as hayro draws them, for this theme; with `bgra` they come out in BGRA order
    /// (GPUI's images). Light leaves the colours as drawn.
    pub fn recolour(self, pixels: &mut [u8], bgra: bool) {
        let pixels = pixels.as_chunks_mut::<4>().0;
        let tables = match self {
            Theme::Light => {
                if bgra {
                    for pixel in pixels {
                        pixel.swap(0, 2);
                    }
                }
                return;
            }
            Theme::Sepia => {
                static SEPIA: OnceLock<Tables> = OnceLock::new();
                SEPIA.get_or_init(|| Tables::new(Theme::Sepia))
            }
            Theme::Dark => {
                static DARK: OnceLock<Tables> = OnceLock::new();
                DARK.get_or_init(|| Tables::new(Theme::Dark))
            }
        };
        if bgra {
            tables.apply::<true>(pixels);
        } else {
            tables.apply::<false>(pixels);
        }
    }
}

/// Levels a channel keeps in the colour table: 6 bits.
const LEVELS: usize = 64;

/// A theme's colours: each grey (r = g = b) exactly, and every colour at `LEVELS` a channel, as RGB.
struct Tables {
    grey: [[u8; 3]; 256],
    colour: Vec<[u8; 3]>,
    /// A channel's level in `colour`, rounded.
    level: [u16; 256],
}

impl Tables {
    fn new(theme: Theme) -> Self {
        let map = Mapping::of(theme);
        let mut grey = [[0; 3]; 256];
        for (value, out) in grey.iter_mut().enumerate() {
            *out = map.colour([value as f32 / 255.; 3]);
        }
        let step = |level: usize| level as f32 / (LEVELS - 1) as f32;
        let mut colour = Vec::with_capacity(LEVELS * LEVELS * LEVELS);
        for r in 0..LEVELS {
            for g in 0..LEVELS {
                for b in 0..LEVELS {
                    colour.push(map.colour([step(r), step(g), step(b)]));
                }
            }
        }
        let mut level = [0; 256];
        for (value, out) in level.iter_mut().enumerate() {
            *out = ((value * (LEVELS - 1) + 127) / 255) as u16;
        }
        Self { grey, colour, level }
    }

    fn apply<const BGRA: bool>(&self, pixels: &mut [[u8; 4]]) {
        for pixel in pixels {
            let [r, g, b, _] = *pixel;
            let [r, g, b] = if r == g && g == b {
                self.grey[usize::from(r)]
            } else {
                let at = |value: u8| usize::from(self.level[usize::from(value)]);
                self.colour[(at(r) * LEVELS + at(g)) * LEVELS + at(b)]
            };
            *pixel = if BGRA { [b, g, r, 255] } else { [r, g, b, 255] };
        }
    }
}

/// From a colour's OKLab lightness to the theme's: the paper's at white, the ink's at black, its own chroma kept (a
/// little less on Dark, whose dark ground saturates colour).
struct Mapping {
    paper: [f32; 3],
    ink: [f32; 3],
    chroma: f32,
    /// Whether coloured pixels keep their own lightness (gently lifted) instead of turning it over.
    keeps_colour: bool,
}

/// Below this OKLab chroma a pixel is paper, text or grey and its lightness turns over with the theme; above
/// `COLOUR_FULL` it is a colour fill and keeps its own lightness; in between the two blend smoothly.
const COLOUR_FROM: f32 = 0.012;
const COLOUR_FULL: f32 = 0.045;

/// A colour fill's lightness on Dark: its own, squeezed into `LIFT_FLOOR..LIFT_FLOOR + LIFT_RANGE` so a deep colour
/// still reads on the dark page and a pale one stays pale without glaring.
const LIFT_FLOOR: f32 = 0.35;
const LIFT_RANGE: f32 = 0.5;

impl Mapping {
    fn of(theme: Theme) -> Self {
        Self {
            paper: oklab(srgb_of(theme.paper())),
            ink: oklab(srgb_of(theme.ink())),
            chroma: if theme == Theme::Dark { 0.85 } else { 1. },
            keeps_colour: theme == Theme::Dark,
        }
    }

    /// `rgb` (sRGB, 0 to 1) in the theme.
    fn colour(&self, rgb: [f32; 3]) -> [u8; 3] {
        let [l, a, b] = oklab(rgb);
        let inked = (1. - l).clamp(0., 1.);
        let along = |paper: f32, ink: f32| paper + (ink - paper) * inked;
        let mut out = [
            along(self.paper[0], self.ink[0]),
            along(self.paper[1], self.ink[1]) + a * self.chroma,
            along(self.paper[2], self.ink[2]) + b * self.chroma,
        ];
        if self.keeps_colour {
            let t = ((a.hypot(b) - COLOUR_FROM) / (COLOUR_FULL - COLOUR_FROM)).clamp(0., 1.);
            let weight = t * t * (3. - 2. * t);
            let lifted = LIFT_FLOOR + LIFT_RANGE * l.clamp(0., 1.);
            out[0] += (lifted - out[0]) * weight;
            // The paper's and ink's own slight tint would pull a pale colour's hue; a fill keeps just its own.
            out[1] = a * self.chroma + (out[1] - a * self.chroma) * (1. - weight);
            out[2] = b * self.chroma + (out[2] - b * self.chroma) * (1. - weight);
        }
        let out = rgb_of(out);
        out.map(|channel| (channel.clamp(0., 1.) * 255. + 0.5) as u8)
    }
}

fn srgb_of(hex: u32) -> [f32; 3] {
    [hex >> 16, hex >> 8, hex].map(|channel| (channel & 0xFF) as f32 / 255.)
}

fn linear(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(channel: f32) -> f32 {
    if channel <= 0.003_130_8 {
        channel * 12.92
    } else {
        1.055 * channel.max(0.).powf(1. / 2.4) - 0.055
    }
}

/// sRGB to OKLab (Björn Ottosson's matrices).
fn oklab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(linear);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OKLab to sRGB, unclamped.
fn rgb_of([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
    .map(gamma)
}

/// WCAG's relative luminance of `rgb` (sRGB, 0 to 1).
#[cfg(test)]
fn luminance(rgb: [f32; 3]) -> f32 {
    let [r, g, b] = rgb.map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG's contrast ratio between two colours.
#[cfg(test)]
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recoloured(theme: Theme, rgb: [u8; 3]) -> [u8; 3] {
        let mut pixel = [rgb[0], rgb[1], rgb[2], 255];
        theme.recolour(&mut pixel, false);
        [pixel[0], pixel[1], pixel[2]]
    }

    fn hex(rgb: u32) -> [u8; 3] {
        [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
    }

    fn near(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
    }

    fn unit(rgb: [u8; 3]) -> [f32; 3] {
        rgb.map(|channel| f32::from(channel) / 255.)
    }

    /// How far apart two colours look: their distance in OKLab (0.02 is about the least the eye tells apart).
    fn difference(a: [f32; 3], b: [f32; 3]) -> f32 {
        let (a, b) = (oklab(a), oklab(b));
        a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt()
    }

    /// `tint` laid over `paper`, as the GPU blends it.
    fn over(paper: [f32; 3], tint: Hsla) -> [f32; 3] {
        let rgba = gpui_kit::Rgba::from(tint);
        let top = [rgba.r, rgba.g, rgba.b];
        std::array::from_fn(|n| paper[n] + (top[n] - paper[n]) * rgba.a)
    }

    #[test]
    fn white_becomes_the_paper_black_the_ink_and_light_leaves_the_page_as_drawn() {
        for theme in Theme::ALL {
            assert!(near(recoloured(theme, [255; 3]), hex(theme.paper())), "{theme:?} white");
            assert!(near(recoloured(theme, [0; 3]), hex(theme.ink())), "{theme:?} black");
        }
        assert_eq!(recoloured(Theme::Light, [200, 30, 40]), [200, 30, 40]);
        // In GPUI's order, red and blue swap.
        let mut pixel = [200, 30, 40, 255];
        Theme::Light.recolour(&mut pixel, true);
        assert_eq!(pixel, [40, 30, 200, 255]);
        let mut pixel = [255, 255, 255, 255];
        Theme::Sepia.recolour(&mut pixel, true);
        let paper = hex(Theme::Sepia.paper());
        assert!(near([pixel[2], pixel[1], pixel[0]], paper), "{pixel:?}");
    }

    #[test]
    fn mid_grey_lands_between_paper_and_ink_and_dark_turns_light_text_dark() {
        let grey = |theme: Theme, value: u8| luminance(unit(recoloured(theme, [value; 3])));
        let sepia = grey(Theme::Sepia, 128);
        assert!(luminance(unit(hex(0x3B2F23))) < sepia && sepia < luminance(unit(hex(0xF4ECD8))));
        // Sepia's greys stay warm: more red than blue.
        let [r, _, b] = recoloured(Theme::Sepia, [128; 3]);
        assert!(r > b, "{r} {b}");
        // On Dark the order turns over: a light grey is darker than a dark one.
        assert!(grey(Theme::Dark, 220) < grey(Theme::Dark, 128));
        assert!(grey(Theme::Dark, 128) < grey(Theme::Dark, 30));
    }

    #[test]
    fn a_saturated_red_stays_red_and_a_blue_blue_on_every_theme() {
        for theme in Theme::ALL {
            let [r, g, b] = recoloured(theme, [220, 30, 30]);
            assert!(
                r > g.saturating_add(60) && r > b.saturating_add(60),
                "{theme:?} red: {r} {g} {b}"
            );
            let [r, g, b] = recoloured(theme, [30, 60, 220]);
            assert!(
                b > r.saturating_add(60) && b > g.saturating_add(30),
                "{theme:?} blue: {r} {g} {b}"
            );
        }
        // Dark turns lightness over for paper and text, not the colour: a pale yellow fill stays a yellow, not a
        // negative's blue, and keeps reading on the dark page.
        let [r, g, b] = recoloured(Theme::Dark, [250, 240, 150]);
        assert!(r > b && g > b, "{r} {g} {b}");
    }

    /// A mixed page of 2.7 MP: paper, text, greys and colour fills.
    fn sample_page() -> Vec<u8> {
        let mut page = Vec::with_capacity(2_700_000 * 4);
        for n in 0..2_700_000u32 {
            let rgb = match n % 16 {
                0..=9 => [255; 3],
                10..=11 => [(n % 251) as u8; 3],
                12 => [190, 240, 245],
                13 => [250, 240, 150],
                14 => [(n % 200) as u8, 60, 220],
                _ => [0; 3],
            };
            page.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        page
    }

    #[test]
    fn recolouring_a_full_page_stays_cheap() {
        let page = sample_page();
        let mut best = f32::MAX;
        for _ in 0..7 {
            let mut copy = page.clone();
            let start = std::time::Instant::now();
            Theme::Dark.recolour(&mut copy, true);
            best = best.min(start.elapsed().as_secs_f32() * 1000.);
        }
        eprintln!("dark recolour of 2.7 MP: {best:.1} ms");
        // Debug builds are far slower than release; this only catches a table that stopped being a lookup.
        assert!(best < 400., "{best:.1} ms");
    }

    fn hue_degrees(rgb: [u8; 3]) -> f32 {
        let [_, a, b] = oklab(unit(rgb));
        b.atan2(a).to_degrees()
    }

    #[test]
    fn on_dark_a_pale_colour_keeps_its_hue_and_is_not_darker_than_mid_while_greys_map_as_before() {
        // Colours on the table's 6-bit grid, so the table's rounding does not add to the hue the mapping keeps.
        for pale in [[194, 243, 247], [251, 243, 151], [247, 202, 206], [202, 247, 206]] {
            let out = recoloured(Theme::Dark, pale);
            let turn = (hue_degrees(out) - hue_degrees(pale) + 540.) % 360. - 180.;
            assert!(turn.abs() < 4., "{pale:?} -> {out:?}: hue turned {turn:.1} degrees");
            assert!(oklab(unit(out))[0] >= 0.5, "{pale:?} -> {out:?} is darker than mid");
        }
        // Greys keep the lightness-turning map: a light grey is dark, a dark one light.
        let map = Mapping::of(Theme::Dark);
        for value in [0u8, 30, 128, 220, 255] {
            let want = map.colour([f32::from(value) / 255.; 3]);
            assert_eq!(recoloured(Theme::Dark, [value; 3]), want, "grey {value}");
        }
    }

    #[test]
    fn paper_and_ink_read_at_well_over_seven_to_one() {
        for theme in Theme::ALL {
            let ratio = contrast(unit(hex(theme.paper())), unit(hex(theme.ink())));
            assert!(ratio > 10., "{theme:?}: {ratio:.1}");
        }
    }

    #[test]
    fn each_theme_tints_selection_and_matches_visibly_with_the_ink_still_legible_on_them() {
        for theme in Theme::ALL {
            let (paper, ink) = (unit(hex(theme.paper())), unit(hex(theme.ink())));
            let (all, current) = theme.find();
            for (name, tint) in [("selection", theme.selection()), ("match", all), ("current", current)] {
                let tinted = over(paper, tint);
                let shows = difference(tinted, paper);
                assert!(shows > 0.06, "{theme:?} {name} hardly shows: {shows:.3}");
                let reads = contrast(tinted, ink);
                assert!(reads > 4.5, "{theme:?} ink on the {name}: {reads:.2}");
            }
            assert!(
                difference(over(paper, current), paper) > difference(over(paper, all), paper),
                "{theme:?}: the match shown is the stronger"
            );
        }
        assert_ne!(Theme::Dark.selection(), Theme::Light.selection());
        assert_ne!(Theme::Dark.find(), Theme::Light.find());
    }

    #[test]
    fn a_theme_saves_by_name_and_cycles_round() {
        assert_eq!(serde_json::to_string(&Theme::Sepia).unwrap(), "\"sepia\"");
        assert_eq!(serde_json::from_str::<Theme>("\"dark\"").unwrap(), Theme::Dark);
        assert_eq!(Theme::Light.next().next().next(), Theme::Light);
        assert_eq!(Theme::default(), Theme::Light);
    }
}
