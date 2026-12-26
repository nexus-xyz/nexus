//! What keyboard focus paints on a control.
use super::{button, focusable, ghost_button, permission_button, primary_button};
use crate::palette::Palette;
// GPUI's prelude has a `test` attribute of its own; `#[gpui_kit::test]` expands to the standard one.
use core::prelude::v1::test;
use gpui_kit::*;

/// GPUI paints a shadow that is not inset behind the whole box, so without a solid fill over it the ring is a dark
/// block that hides the control's text.
#[gpui_kit::test]
fn a_focus_ring_never_shows_through_a_control(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let focus = cx.update(|window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        focus
    });
    cx.simulate_keystrokes("tab");
    // GPUI resolves a style only while it draws.
    let check = canvas(|_, _, _| (), move |_, (), window, cx| check_rings(&focus, window, cx));
    cx.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| check);
}

fn check_rings(focus: &FocusHandle, window: &mut Window, cx: &mut App) {
    for palette in [Palette::nexus(false), Palette::nexus(true)] {
        let controls = [
            ("bare", focusable(div().id("bare"), palette)),
            ("ghost", ghost_button("ghost", "Cancel", palette)),
            ("soft", button("soft", "Edit", palette)),
            ("primary", primary_button("primary", "Save", palette)),
            ("allow", permission_button("allow", "Allow", true, true, palette)),
        ];
        for (name, control) in controls {
            let mut control = control.track_focus(focus);
            let style = control.interactivity().compute_style(None, None, window, cx);
            let fill = style.background.as_ref().and_then(Fill::color);
            let solid = fill.is_some_and(|fill| fill.as_solid().is_some_and(|color| color.a >= 1.));
            assert!(!style.box_shadow.is_empty(), "{name} shows the focus");
            assert!(
                solid || style.box_shadow.iter().all(|ring| ring.inset),
                "{name}'s ring shows through it (dark: {})",
                palette.dark
            );
        }
    }
}
