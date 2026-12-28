//! GPUI Kit's own theme, kept on the app's palette: what the kit's inputs, scrollbars, tooltips and Markdown views read.
//! Every window of the desktop app and the browser app's window call [`apply`] when they draw.

use std::sync::Arc;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Window, transparent_black};

use crate::palette::Palette;
use crate::tokens;

/// Set the kit's theme (gpui-component's global `Theme`, which its inputs, scrollbars and every Markdown view read) to
/// light or dark, with the interface font. It is one global, shared by every window, and other code can switch its mode
/// (`Theme::change`, which also loads the stock font back): so this asks the kit what it holds now rather than
/// remembering what it set last.
pub fn apply(dark: bool, window: &mut Window, cx: &mut App) {
    if !is_ours(Theme::global(cx), dark) {
        Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, Some(window), cx);
        Theme::update(cx, |theme| {
            theme.font_family = tokens::UI_FONT.into();
            theme.mono_font_family = tokens::CODE_FONT.into();
            // No hairline under the title bar: the bar and the page share one background.
            theme.title_bar_border = transparent_black();
        });
    }
    // The kit's own floating things (tooltips, context menus) wear the app's floating tier and hairline, so they follow
    // the Transparency setting with the app's menus (`frost::Tiers`).
    let solid = Palette::solid_for(dark);
    let palette = solid.frosted(crate::frost::shown());
    let theme = Theme::global(cx);
    // Both the line numbers and the code sit on the file pane's fill. The active line adds the same ink over both.
    let gutter = Some(transparent_black());
    let active_line = Some(palette.hover);
    let editor_style = &theme.highlight_theme.style;
    let editor_changed =
        editor_style.editor_gutter_background != gutter || editor_style.editor_active_line != active_line;
    if theme.popover != palette.menu
        || theme.border != palette.border
        || theme.popover_foreground != palette.foreground
        || theme.table_head_foreground != palette.muted
        || editor_changed
    {
        Theme::update(cx, |theme| {
            theme.popover = palette.menu;
            theme.popover_foreground = palette.foreground;
            theme.border = palette.border;
            // The kit's own dark header text is about 2:1 on the header's fill, too faint to read.
            theme.table_head_foreground = palette.muted;
            if editor_changed {
                let style = &mut Arc::make_mut(&mut theme.highlight_theme).style;
                style.editor_gutter_background = gutter;
                style.editor_active_line = active_line;
            }
        });
    }
    // The kit fills the clipped corners of scrolling Markdown tables with its Base background.
    // Use the transcript's pane color so the fill follows the rounded border on the window's ground.
    let pane = crate::frost::Look::now(&solid).veil.alpha(1.);
    if cx.global::<gpui_kit::base::Theme>().tokens.colors.background != pane {
        gpui_kit::base::Theme::global_mut(cx).tokens.colors.background = pane;
    }
}

/// Whether the kit's theme already is the one [`apply`] would set: the mode, and the font it sets after.
fn is_ours(theme: &Theme, dark: bool) -> bool {
    theme.mode.is_dark() == dark
        && holds_interface_font(theme.font_family.as_ref(), tokens::UI_FONT)
        && theme.mono_font_family.as_ref() == tokens::CODE_FONT
}

/// Whether `held`, the family on the kit's theme, is the interface font `ours`.
///
/// The kit names the installed family over the virtual `.SystemUIFont` when that font falls back. Setting the virtual
/// name again on the next draw would have the kit replace it again, and refresh every window each time, without end.
/// `.SystemUIFont` is also the kit's stock font, so nothing else needs to put it back.
fn holds_interface_font(held: &str, ours: &str) -> bool {
    held == ours || ours == ".SystemUIFont"
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use gpui_kit::Hsla;
    use gpui_kit::component::{Theme, ThemeMode};

    use super::{holds_interface_font, is_ours};
    use crate::tokens;

    #[gpui_kit::test]
    fn editor_gutter_and_active_line_share_the_file_pane_surface(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.add_empty_window().update(|window, cx| {
            for dark in [true, false] {
                super::apply(dark, window, cx);
                let palette = crate::palette::Palette::solid_for(dark).frosted(crate::frost::shown());
                let style = &Theme::global(cx).highlight_theme.style;
                assert_eq!(style.editor_gutter_background, Some(gpui_kit::transparent_black()));
                assert_eq!(style.editor_active_line, Some(palette.hover));
            }
        });
    }

    #[gpui_kit::test]
    fn markdown_table_corner_fill_uses_the_pane_color(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.add_empty_window().update(|window, cx| {
            for dark in [true, false, true] {
                super::apply(dark, window, cx);
                let palette = crate::palette::Palette::solid_for(dark);
                let pane = crate::frost::Look::now(&palette).veil.alpha(1.);
                assert_eq!(gpui_kit::base::Theme::global(cx).tokens.colors.background, pane);
            }
        });
    }

    /// WCAG's contrast of `text` on `fill`, itself over `page`.
    fn contrast(text: Hsla, fill: Hsla, page: Hsla) -> f64 {
        let opaque = |color: Hsla| {
            let color = color.to_rgb();
            let [r, g, b, a] = [color.r, color.g, color.b, color.a].map(f64::from);
            nexus_theme_rules::Rgba { r, g, b, a }
        };
        let fill = page.blend(fill);
        nexus_theme_rules::colour::contrast(opaque(fill.blend(text)), opaque(fill))
    }

    #[gpui_kit::test]
    fn table_header_text_is_readable_in_light_and_dark(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.add_empty_window().update(|window, cx| {
            for dark in [true, false] {
                super::apply(dark, window, cx);
                let page = gpui_kit::base::Theme::global(cx).tokens.colors.background;
                let theme = Theme::global(cx);
                let ratio = contrast(theme.table_head_foreground, theme.table_head, page);
                assert!(
                    ratio >= nexus_theme_rules::colour::MIN_CONTRAST,
                    "dark {dark}: {ratio:.2}"
                );
            }
        });
    }

    /// Started in Light on a dark system, the kit was switched back to dark after the first frame while the
    /// workspace remembered having applied Light, so Markdown kept the dark theme's white text on the light page.
    #[test]
    fn the_kit_theme_is_applied_again_when_its_mode_moved_underneath() {
        let mut theme = Theme::default();
        theme.font_family = tokens::UI_FONT.into();
        theme.mono_font_family = tokens::CODE_FONT.into();
        theme.mode = ThemeMode::Light;
        assert!(is_ours(&theme, false));
        theme.mode = ThemeMode::Dark;
        assert!(!is_ours(&theme, false));
        assert!(is_ours(&theme, true));
        // `Theme::change` loads the stock fonts back: ours are set again.
        theme.mono_font_family = "Menlo".into();
        assert!(!is_ours(&theme, true));
    }

    #[test]
    fn a_family_the_kit_named_for_the_system_font_is_kept() {
        assert!(holds_interface_font(".SystemUIFont", ".SystemUIFont"));
        assert!(holds_interface_font("Noto Sans", ".SystemUIFont"));
        // A bundled font that the kit replaced is set again.
        assert!(holds_interface_font("DM Sans", "DM Sans"));
        assert!(!holds_interface_font(".SystemUIFont", "DM Sans"));
    }

    /// On macOS and Windows the kit swaps `.SystemUIFont` for an installed family after the update. Setting it back on
    /// every draw refreshed the windows without end.
    #[gpui_kit::test]
    fn the_kit_theme_settles_after_one_apply(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        let cx = cx.add_empty_window();
        for dark in [true, false] {
            cx.update(|window, cx| super::apply(dark, window, cx));
            cx.run_until_parked();
            cx.update(|_, cx| assert!(is_ours(Theme::global(cx), dark)));
        }
    }
}
