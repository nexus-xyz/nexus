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

/// How far apart the composer's height may round between its own layout and its place, and still count as the same.
const ROUNDING: Pixels = px(1.);

/// The composer's height as it last drew, and the height it was laid out at when it drew cached.
#[derive(Default)]
pub(super) struct Sizing {
    measured: Cell<Option<Pixels>>,
    cached_at: Cell<Option<Pixels>>,
    /// How each recent frame placed it, for a test's message.
    #[cfg(test)]
    trace: std::cell::RefCell<Vec<String>>,
}

impl Sizing {
    /// The composer drew at `height`. True when it drew cached at another height, so it must draw again to fit. A
    /// cached layout answers once: the composer also draws as a plain child (the new chat's screen), and a draw there
    /// must not ask again.
    ///
    /// Laid out on its own, its height may round a pixel apart from its height in place. Within that, the height it
    /// drew in place stays: taking the other would resize the cached layout, and the two would trade every frame.
    pub(super) fn measured(&self, height: Pixels) -> bool {
        #[cfg(test)]
        self.trace
            .borrow_mut()
            .push(format!("drew at {height:?} (cached at {:?})", self.cached_at.get()));
        match self.cached_at.take() {
            Some(at) if (at - height).abs() <= ROUNDING => false,
            Some(_) => {
                self.measured.set(Some(height));
                true
            }
            None => {
                self.measured.set(Some(height));
                false
            }
        }
    }

    /// The heights it drew at and was cached at, for a test's message.
    #[cfg(test)]
    pub(super) fn describe(&self) -> String {
        let trace = self.trace.borrow();
        let recent = &trace[trace.len().saturating_sub(8)..];
        format!(
            "measured {:?}, cached at {:?}, recent frames: {}",
            self.measured.get(),
            self.cached_at.get(),
            recent.join("; ")
        )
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
        let dirty = window.is_view_dirty(self.view.entity_id());
        let refreshing = window.is_refreshing();
        let as_placed = self.marks.drawn_as_placed();
        let changed = dirty || refreshing || !as_placed;
        #[cfg(test)]
        self.sizing.trace.borrow_mut().push(format!(
            "placed (dirty {dirty}, refreshing {refreshing}, as placed {as_placed}, height {:?})",
            self.sizing.height()
        ));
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
        sizing.cached_at.set(Some(px(140.)));
        assert!(
            !sizing.measured(px(140.5)),
            "half a pixel of rounding is the same height"
        );
        assert_eq!(sizing.height(), Some(px(140.)), "and keeps the height it drew in place");
    }
}
