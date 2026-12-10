//! The chat's composer drawn cached, at the height it last measured. GPUI draws every view on the path from a changed
//! view up to the window, so a streamed token draws the main area again around the transcript. Without this, the
//! composer laid out and painted again on every token, about half of such a frame.
//!
//! A cached view's size cannot follow its content: GPUI lays it out from a fixed style, before it draws. So the
//! composer measures its own height each time it draws (`Sizing`), and `CachedComposer` draws it:
//! - cached at that height on a frame where the composer did not change (a token, the title, the sidebar);
//! - as a plain child on a frame where it, or a view inside it, changed (a key, a caret blink, an animation, a change
//!   to the Workspace, which it observes), or where the window draws every view again (a resize), or before it was
//!   ever measured. Its height then follows its content in the same frame, as before.
//!
//! Only the main area's width can change under a cached composer with nothing in it told (a pane that opens without
//! a Workspace change). If its text wraps to a new height then, the composer asks for one more frame to fit it.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::*;

/// The composer's height as it last drew, and the height it was laid out at when it drew cached.
#[derive(Default)]
pub(super) struct Sizing {
    measured: Cell<Option<Pixels>>,
    cached_at: Cell<Option<Pixels>>,
}

impl Sizing {
    /// The composer drew at `height`. True when it drew cached at another height, so it must draw again to fit. A
    /// cached layout answers once: the composer also draws as a plain child (the new chat's screen), and a draw there
    /// must not ask again.
    pub(super) fn measured(&self, height: Pixels) -> bool {
        self.measured.set(Some(height));
        self.cached_at.take().is_some_and(|at| at != height)
    }

    /// The height to draw it cached at, if it has drawn.
    fn height(&self) -> Option<Pixels> {
        self.measured.get()
    }
}

/// The composer's view, cached when it did not change (see the module's note).
pub(super) struct CachedComposer {
    view: AnyView,
    sizing: Rc<Sizing>,
    marks: Rc<super::composer_marks::Marks>,
}

impl CachedComposer {
    pub(super) fn new(view: AnyView, sizing: Rc<Sizing>, marks: Rc<super::composer_marks::Marks>) -> Self {
        CachedComposer { view, sizing, marks }
    }
}

/// The composer drawn as a plain child, where it draws its own looping marks (`composer_marks.rs`). It says so as it
/// lays out, just before the composer draws: a view that only builds it and drops it changes nothing.
pub(super) struct PlainComposer {
    view: AnyView,
    marks: Rc<super::composer_marks::Marks>,
}

impl PlainComposer {
    pub(super) fn new(view: AnyView, marks: Rc<super::composer_marks::Marks>) -> Self {
        PlainComposer { view, marks }
    }
}

impl IntoElement for PlainComposer {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for PlainComposer {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        self.marks.set_overlaid(false);
        let mut element = self.view.clone().into_any_element();
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

/// The style a cached composer lays out with: the full width, at its last height.
fn cached_style(height: Pixels) -> StyleRefinement {
    let mut style = StyleRefinement::default();
    style.size.width = Some(relative(1.).into());
    style.size.height = Some(height.into());
    style.flex_shrink = Some(0.);
    style
}

impl IntoElement for CachedComposer {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for CachedComposer {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        // A composer last drawn elsewhere drew its looping marks itself; here it leaves them to their view.
        self.marks.set_overlaid(true);
        let changed =
            window.is_view_dirty(self.view.entity_id()) || window.is_refreshing() || !self.marks.drawn_as_placed();
        let mut element = match self.sizing.height() {
            Some(height) if !changed => {
                self.sizing.cached_at.set(Some(height));
                self.view.clone().cached(cached_style(height)).into_any_element()
            }
            _ => {
                self.sizing.cached_at.set(None);
                self.view.clone().into_any_element()
            }
        };
        (element.request_layout(window, cx), element)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        element.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        element: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        element.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_composer_drawn_cached_at_another_height_asks_for_one_frame() {
        let sizing = Sizing::default();
        assert!(!sizing.measured(px(120.)), "drawn as a plain child: nothing to fit");
        sizing.cached_at.set(Some(px(120.)));
        assert!(!sizing.measured(px(120.)), "cached at the height it drew");
        sizing.cached_at.set(Some(px(120.)));
        assert!(
            sizing.measured(px(140.)),
            "its text wrapped under a cached layout: one more frame"
        );
        assert_eq!(sizing.height(), Some(px(140.)));
        assert!(
            !sizing.measured(px(140.)),
            "that frame draws it as a plain child: it does not ask again"
        );
    }
}
