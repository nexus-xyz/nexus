//! The pieces every page is drawn with. They live in `nexus-desktop-settings` (`kit.rs`), which the browser app draws
//! with too; this path keeps their names where the pages and the app look for them.

use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::palette::Palette;
pub use nexus_desktop_settings::kit::*;

/// A page's account-independent presentation for Settings opened without an account.
pub(super) fn locked_page(cx: &mut App, render: impl Fn(Palette) -> AnyElement + 'static) -> AnyView {
    struct Locked<F>(F);

    impl<F: Fn(Palette) -> AnyElement + 'static> Render for Locked<F> {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            (self.0)(super::palette(cx))
        }
    }

    cx.new(|_| Locked(render)).into()
}
