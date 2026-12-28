//! A press on a button that allows something, only once the person can have aimed at it. A card can come up under a
//! pointer that was about to press what was there before; for the first [`AIMING`] such a press does nothing. The
//! keyboard and assistive technology do not come through here: the cards have their own rules for keys.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Bounds, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, Pixels, Window,
};
use web_time::Instant;

/// How long a button is up before a press on it counts.
const AIMING: Duration = Duration::from_millis(350);

/// `button`, deaf to the mouse until it has been up for [`AIMING`]. `request` names what it allows: the same button
/// for another request waits again.
pub fn aimed(name: &str, request: &str, button: impl IntoElement) -> Aimed {
    Aimed {
        id: ElementId::Name(format!("aimed-{name}-{request}").into()),
        button: button.into_any_element(),
        early: None,
    }
}

type Early = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct Aimed {
    id: ElementId,
    button: AnyElement,
    early: Option<Early>,
}

impl Aimed {
    /// Runs `heard` for a single press that came too early, so the card can say to click again.
    pub fn on_early(mut self, heard: impl Fn(&mut Window, &mut App) + 'static) -> Aimed {
        self.early = Some(Rc::new(heard));
        self
    }
}

impl Element for Aimed {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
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
    ) -> (LayoutId, ()) {
        (self.button.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        self.button.prepaint(window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let now = cx.background_executor().now();
        // Kept while the button is drawn frame after frame, so a button that goes and comes back waits again.
        let since = window.with_element_state(id.expect("it has an id"), |since: Option<Instant>, _| {
            let since = since.unwrap_or(now);
            (since, since)
        });
        self.button.paint(window, cx);
        if now.saturating_duration_since(since) >= AIMING {
            return;
        }
        let hitbox = hitbox.clone();
        let early = self.early.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            // The time of the press: no frame may have been drawn since the button came up.
            let up = cx.background_executor().now().saturating_duration_since(since);
            if phase == DispatchPhase::Capture
                && event.button == MouseButton::Left
                && up < AIMING
                && hitbox.is_hovered(window)
            {
                cx.stop_propagation();
                if let Some(early) = early.as_ref().filter(|_| event.click_count == 1) {
                    early(window, cx);
                }
            }
        });
    }
}
