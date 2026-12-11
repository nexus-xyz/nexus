//! The prompt box: one line with attach, the text, and dictation and send (or stop) on the right. The text grows
//! upward; the buttons stay on its last line. Send shows once there is something to send. Where the work runs and
//! who runs it (project, machine, model, effort, mode, usage) sit in a strip under the box (`composer_strip.rs`).
//! At rest the box is the board's plain surface, a hairline ring and a soft shadow; focused, a stronger neutral ring.
//! A suggested next prompt shows as the placeholder, and Tab takes it. Attached images and files wait over the text
//! as chips (`attachments.rs`): attach with the button, a paste, or a drop on the window.
//!
//! While its session works or waits on the person, the composer says so where the eye already is: a pill (a
//! breathing dot, what happens and for how long), in the line for a chat and at the strip's start for a Code session,
//! and an arc turning on Stop's ring while there is something to stop (`Activity`). The box itself stays neutral.

use crate::ui::format;
use crate::workspace::overlay::{Overlay, OverlaySlot};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, OutdentInline, Textarea};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::artifact_chip_menu::{ArtifactActions, OpenArtifact, SentArtifactChip};
use super::{PLACEHOLDER, View, Workspace};
use crate::artifact_refs::ArtifactRef;
use crate::attachments::{self, Draft, Target};
use crate::code::{self, Status};
use crate::i18n::tr;
use crate::motion;
use crate::palette::Palette;

/// The composer's corners (`--radius-composer`).
pub(super) const RADIUS: f32 = crate::tokens::radius::COMPOSER;

/// How far the composer's ring and near shadow reach outside its box, the room a scroll box leaves them.
pub(super) const HALO_WIDTH: f32 = 4.;

/// A scroll box that holds a composer as wide as itself: room for what lies outside the composer's box.
///
/// A scroll box clips what it holds to its own bounds. Around a composer as wide as itself, it cut what lies outside the
/// box down to the corners. The box takes that reach as padding and gives it back as a negative margin, so
/// its clip holds it and the composer keeps its place. Leave the box's width to its parent's stretch: a full width
/// would ignore the margins and narrow the composer.
///
/// The room holds the ring, not the whole soft shadow (`composer_shadow` reaches about 50px), so use a scroll box only
/// while the composer must scroll: the clip still cuts the shadow's far part into a square.
pub(super) fn halo_room(scroll: Stateful<Div>) -> Stateful<Div> {
    scroll.p(px(HALO_WIDTH)).m(px(-HALO_WIDTH))
}

/// The composer's fill: the board's Composer surface, white or
/// #323236, at the window's transparency (`frost::Look::surface`): 94% on Frost, see-through on Glass, solid on Opaque.
pub(super) fn composer_fill(palette: Palette) -> Hsla {
    crate::frost::Look::now(&palette).surface
}

/// The composer's soft shadow, the board's: a 1px drop and a 6px one.
pub(super) fn composer_shadow(palette: Palette) -> Vec<BoxShadow> {
    let (near, far) = if palette.dark { (0.15, 0.18) } else { (0.05, 0.06) };
    let drop = |alpha: f32, y: f32, blur: f32| BoxShadow {
        color: black().opacity(alpha),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    vec![drop(near, 1., 2.), drop(far, 6., 16.)]
}

/// The composer's ring: the board's hairline at rest; focused, or with files dragged over the window, a neutral ink a
/// few steps stronger. No hue and no glow: the toolbar's pill and Stop's arc say what the session does.
pub(super) fn composer_ring(focused: bool, palette: Palette) -> Hsla {
    let alpha = if focused { 0.2 } else { 0.06 };
    if palette.dark {
        white().opacity(alpha)
    } else {
        black().opacity(alpha)
    }
}

/// The composer's frame: the box (`composer_shell`), with its ring.
pub(super) fn composer_frame(box_: Div, focused: bool, palette: Palette) -> Div {
    div()
        .relative()
        .w_full()
        .child(box_.border_color(composer_ring(focused, palette)))
}

/// The top corners of the tray over the box.
const TRAY_RADIUS: f32 = 12.;

/// The tray over the composer's box: messages already sent that wait for the turn (a chat's queue, a Code session's
/// "On queue"). The message being written stays in the box, with its stacked replies. It sits 12px in from the box's sides on
/// the box's own surface, a shade darker, and its foot meets the box's top edge. It draws no ring of its own: a second
/// outline over the box's ring and shadow read as a stray border, so the shade alone sets it apart.
pub(super) fn composer_tray(frosted: bool, palette: Palette) -> Div {
    let fill = composer_fill(palette);
    let surface = if frosted {
        super::backdrop::frost(TRAY_RADIUS, fill, None).into_any_element()
    } else {
        super::glass::glass(TRAY_RADIUS, fill, None).into_any_element()
    };
    // The surface runs on under the tray's foot and is cut there, so its foot has square corners.
    let ground = div()
        .absolute()
        .inset_0()
        .rounded_t(px(TRAY_RADIUS))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom(px(-TRAY_RADIUS))
                .child(surface),
        )
        // The shade rounds its own top corners: GPUI clips children to a rectangle and ignores the ground's radii.
        .child(div().absolute().inset_0().rounded_t(px(TRAY_RADIUS)).bg(palette.hover));
    v_flex()
        .relative()
        .mx(px(12.))
        .pb(px(6.))
        .rounded_t(px(TRAY_RADIUS))
        .child(ground)
}

/// Whether the composer's session works or waits on the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActivityKind {
    Working,
    Waiting,
}

impl ActivityKind {
    fn tone(self, palette: Palette) -> Hsla {
        match self {
            ActivityKind::Working => palette.working(),
            ActivityKind::Waiting => palette.waiting(),
        }
    }
}

/// What the composer's session is doing now, as its pill says it: the kind, the words, and since when (the clock
/// shows only where the transcript keeps one, a Code turn's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Activity {
    pub kind: ActivityKind,
    pub label: &'static str,
    pub since: Option<Instant>,
}

/// Where a new Code session's start is: none in this view, under way, or failed (the view shows why, with Try again).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    None,
    Underway,
    Failed,
}

impl Start {
    fn of(pending: Option<&super::code_view::Pending>) -> Start {
        match pending {
            None => Start::None,
            Some(pending) if pending.failed.is_some() => Start::Failed,
            Some(_) => Start::Underway,
        }
    }
}

/// The composer's activity from the view's state. A wait outranks work: the turn holds until the person answers.
/// `approval`: a card has no answer yet. It counts only while the session runs or needs the person: an approval gets
/// its answer from a later event, and a stream that ended without one leaves the card unanswered on a session at rest.
/// `session`: the open Code session's state. `start`: a new Code session's start; a failed one shows nothing, since
/// the view already says why it failed. `asking`: a chat's answer is under way.
pub(super) fn activity_of(
    approval: bool,
    session: Option<Status>,
    start: Start,
    asking: bool,
    since: Option<Instant>,
) -> Option<Activity> {
    let activity = |kind, label, since| Some(Activity { kind, label, since });
    let live = matches!(session, Some(Status::Running | Status::NeedsYou));
    if (approval && live) || session == Some(Status::NeedsYou) {
        activity(ActivityKind::Waiting, "Waiting for you", None)
    } else if start == Start::Underway {
        activity(ActivityKind::Working, "Starting", None)
    } else if session == Some(Status::Running) {
        activity(ActivityKind::Working, "Working", since)
    } else if asking {
        activity(ActivityKind::Working, "Answering", None)
    } else {
        None
    }
}

/// The composer's activity in a sub-agent's view: the agent's own state, as its pill says it.
pub(super) fn agent_activity(status: nexus_workbench::crew_fold::AgentStatus) -> Option<Activity> {
    use nexus_workbench::crew_fold::AgentStatus;
    let activity = |kind, label| {
        Some(Activity {
            kind,
            label,
            since: None,
        })
    };
    match status {
        AgentStatus::Needs => activity(ActivityKind::Waiting, "Waiting for you"),
        status if status.is_live() => activity(ActivityKind::Working, "Working"),
        _ => None,
    }
}

/// Shared shell geometry, with the board's plain surface: its fill and its soft shadow. The surface is anchored
/// independently of content padding. On a new session's art (`frosted`) the fill lies on the art's frost
/// (`backdrop::frost`); elsewhere on a blur of what is under it (`glass.rs`).
pub(super) fn composer_shell(frosted: bool, palette: Palette) -> Div {
    let fill = composer_fill(palette);
    let surface = composer_surface().debug_selector(|| "composer-surface".into());
    let surface = if frosted {
        surface.child(super::backdrop::frost(RADIUS, fill, None))
    } else {
        surface.child(super::glass::glass(RADIUS, fill, None))
    };
    v_flex()
        .relative()
        .min_w_0()
        .w_full()
        .rounded(px(RADIUS))
        .border_1()
        .shadow(composer_shadow(palette))
        .child(surface)
}

/// Where the composer's glass or frost lies: over the shell's whole box, border included, with the shell's corners.
/// An absolute child is laid out in its parent's padding box, 1px inside the border, so `inset_0` would leave the
/// surface's 16px corners rounder than the border's 15px inner curve: at each corner a sliver of what lies under the
/// box (the art) showed between the two. The surface draws no ring of its own: the shell's border
/// (`composer_frame`) is the one ring, and GPUI paints it after the children, over the surface's edge.
pub(super) fn composer_surface() -> Div {
    div().absolute().inset(px(-1.))
}

/// How far the line's buttons sit over its foot: the text area keeps 8px under its last line, so a 28px button 5px up
/// shares that line's middle.
pub(super) const LINE_TOOL_LIFT: f32 = 5.;

/// The composer's one line: attach, the text, then the buttons that act on it. The text grows upward; the buttons
/// stay on its last line.
pub(super) fn composer_line() -> Div {
    h_flex()
        .debug_selector(|| "composer-line".into())
        .w_full()
        .items_end()
        .gap(px(4.))
        .py(px(3.))
        .px(px(8.))
}

/// The line's text: one line tall at rest (the text area's own 8px above and under a 21.75px line).
pub(super) fn composer_line_input(textarea: Textarea) -> Div {
    div()
        .debug_selector(|| "composer-input".into())
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        // The text gives way to the buttons in a narrow box: its own width never pushes them out.
        .overflow_hidden()
        .text_size(px(14.5))
        .line_height(relative(1.5))
        // The entire visible writing area must receive the textarea's mouse events.
        .child(textarea.flex_grow_1())
}

/// The line's buttons, beside the text's last line.
pub(super) fn composer_line_tools() -> Div {
    h_flex().flex_none().gap(px(4.)).pb(px(LINE_TOOL_LIFT))
}

/// The classic composer's text (Settings › Appearance › Minimal composer off): 16px in and 14px down, as the Nexus
/// app's, and 62px tall at least, so the toolbar under it sits where the Nexus app's does.
pub(super) fn classic_input(textarea: Textarea) -> Div {
    div()
        .debug_selector(|| "composer-input".into())
        .flex()
        .flex_col()
        .min_h(px(62.))
        .px(px(6.))
        .pt(px(6.))
        .text_size(px(14.5))
        .line_height(relative(1.5))
        // The entire visible writing area must receive the textarea's mouse events.
        .child(textarea.flex_grow_1())
}

/// The classic composer's toolbar under its text: attach and the chips on the left, dictation and send on the right.
pub(super) fn classic_toolbar() -> Div {
    h_flex()
        .debug_selector(|| "composer-toolbar".into())
        .min_h(px(28.))
        .pt(px(14.))
        .pr(px(12.))
        .pb(px(10.))
        .pl(px(16.))
        .gap(px(8.))
}

/// Attach (`.composer-attach`): a 28px ring with a plus; filled while its menu is open.
pub(super) fn attach_ring(id: impl Into<ElementId>, open: bool, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(palette.control_ring(open))
        .text_color(if open { palette.foreground } else { palette.icon })
        .when(open, |button| button.bg(palette.control_fill(true)))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(palette.control_fill(false))
                .border_color(palette.control_ring(true))
                .text_color(palette.foreground)
        })
        .active(|style| style.bg(palette.control_fill(true)))
        .child(
            div()
                .debug_selector(|| "composer-attach-icon".into())
                .child(Icon::new(Lucide::Plus).size(px(16.))),
        )
}

/// Send (`.composer-send`): a 28px filled circle with an arrow, faded while there is nothing to send.
pub(super) fn send_circle(id: impl Into<ElementId>, enabled: bool, palette: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(28.))
        .ml(px(4.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.primary)
        .when(!enabled, |button| button.opacity(0.4))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.opacity(0.88))
                .active(|style| style.opacity(0.72))
        })
        .child(
            Icon::new(Lucide::ArrowUp)
                .size(px(16.))
                .text_color(palette.primary_foreground),
        )
}

/// A hairline 28px pill beside Send while a turn runs, with its glyph and label.
pub(super) fn queue_pill(
    id: impl Into<ElementId>,
    icon: Lucide,
    label: SharedString,
    palette: Palette,
) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h(px(28.))
        .ml(px(4.))
        .pl(px(10.))
        .pr(px(12.))
        .gap(px(6.))
        .flex_none()
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(palette.raised))
        .active(|style| style.opacity(0.72))
        .child(Icon::new(icon).size(px(14.)))
        .child(label)
}

/// Stop: a 28px ring with a square, and an arc in `tone` turning on it while the work goes on (still when `still`).
/// With `marks`, a turning arc is left to the chat dock's marks view (`composer_marks.rs`), and only its place drawn.
pub(super) fn stop_ring(
    id: &'static str,
    tone: Hsla,
    still: bool,
    marks: Option<&Rc<super::composer_marks::Marks>>,
    palette: Palette,
) -> Stateful<Div> {
    // The ring's own box (the border is drawn inside it), so the arc lies on the hairline, not beside it.
    let arc = svg()
        .path(crate::assets::STOP_ARC)
        .absolute()
        .top(px(-1.))
        .left(px(-1.))
        .size(px(28.))
        .text_color(tone);
    let arc = if still {
        arc.into_any_element()
    } else if let Some(marks) = marks {
        let place = div().absolute().top(px(-1.)).left(px(-1.)).size(px(28.));
        marks
            .place(super::composer_marks::Mark::Arc, tone, place)
            .into_any_element()
    } else {
        arc.with_animation(
            "stop-arc",
            Animation::new(super::composer_marks::ARC_TURN)
                .repeat()
                .with_max_fps(crate::motion::LOOP_FPS),
            |arc, delta| arc.with_transformation(Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
    };
    div()
        .id(id)
        .group(id)
        .relative()
        .size(px(28.))
        .ml(px(4.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(palette.control_ring(false))
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(palette.control_fill(false))
                .border_color(palette.control_ring(true))
        })
        .active(|style| style.bg(palette.control_fill(true)))
        .child(arc)
        .child(
            div()
                .size(px(9.))
                .rounded(px(2.))
                .bg(palette.foreground)
                .opacity(0.85)
                .group_hover(id, |style| style.opacity(1.)),
        )
}

/// What the composer asks of its window. The composer's own keys and buttons say what the person wants with one of
/// these, and the Workspace does it (`on_composer_event`) once the composer's update has ended.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum ComposerEvent {
    /// Enter, Send or a chat's Queue: send or queue as the open view does (`submit_now`). `now` is Ctrl+Enter or
    /// Cmd+Enter, which sends a chat's message at once.
    Send { now: bool },
    /// A running Code session's Send now (its bolt pill, Ctrl+Shift+Enter): into the turn under way (`send_now.rs`).
    SendNow,
    /// Stop the answer, the turn or the focused sub-agent.
    Stop,
    /// A row of the model panel: an agent and its model, for the open session or the new one.
    PickModel(super::new_code::LaunchRow),
    /// "Auto · any agent": Gateway picks the agent, its model and who pays.
    PickAnyAgent,
    /// The text changed. The composer already drew itself again; the window keeps the draft and wakes a sleeping
    /// cloud machine.
    Edited,
}

/// What the composer holds: whether its text is empty and focused, the note over it, its measured layout, the
/// conversation it serves, its placeholder, the attaches still being read and the model panel it opens. It is an
/// entity of its own (`ComposerFrame::model`): it changes through `ComposerFrame::edit`, and a change that only the
/// composer shows notifies it alone, which draws the composer and not the window.
pub(super) struct ComposerState {
    pub(super) empty: bool,
    /// Whether the text box has focus.
    pub(super) focused: bool,
    /// A line over the text: a failed send, a budget, a bad attachment, or what this build lacks.
    pub(super) note: Option<SharedString>,
    pub(super) layout: ComposerLayout,
    /// Which conversation the composer serves, by the times it changed hands (`reset_chat`): the id of the rows over
    /// its text, so each conversation's rows draw at rest when it opens and animate only for its own changes.
    pub(super) owner: u64,
    /// The placeholder as last set, to set it only when it changes.
    pub(super) placeholder: SharedString,
    /// How many attaches are still being read.
    pub(super) attaching: usize,
    /// The model panel the composer's model chip opens (`model_menu.rs`).
    pub(super) picker: super::model_menu::ModelPicker,
    /// Whether the strip's where line names its machine (`where_fit.rs`).
    pub(super) where_fit: super::where_fit::WhereFit,
    /// Hears the text box: Enter sends, and a change says so.
    _text: Subscription,
}

impl EventEmitter<ComposerEvent> for ComposerState {}

impl ComposerState {
    fn new(
        text: &Entity<gpui_kit::component::input::TextareaState>,
        search: Entity<gpui_kit::component::input::InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Enter sends; Shift+Enter is a new line. A change draws the composer again, not the window.
        let text_events = cx.subscribe_in(
            text,
            window,
            |this, state, event: &gpui_kit::component::input::InputEvent, _, cx| {
                use gpui_kit::component::input::InputEvent;
                match event {
                    InputEvent::PressEnter {
                        shift: false,
                        secondary,
                    } => cx.emit(ComposerEvent::Send { now: *secondary }),
                    InputEvent::Change => {
                        this.empty = state.read(cx).value().trim().is_empty();
                        cx.notify();
                        cx.emit(ComposerEvent::Edited);
                    }
                    _ => {}
                }
            },
        );
        ComposerState {
            empty: true,
            focused: false,
            note: None,
            layout: ComposerLayout::default(),
            owner: 0,
            placeholder: PLACEHOLDER.into(),
            attaching: 0,
            picker: super::model_menu::ModelPicker::new(search),
            where_fit: Default::default(),
            _text: text_events,
        }
    }
}

/// The composer as the window holds it: its state, its view and its text box. `Workspace` has one, `composer`.
pub(super) struct ComposerFrame {
    /// The one owner of the composer's state.
    pub(super) model: Entity<ComposerState>,
    /// The composer, drawn as a view of its own: what changes only in it draws only it.
    pub(super) view: Entity<ComposerView>,
    /// The text box. The composer's state hears it; the window reads and sets the text through it.
    pub(super) text: Entity<gpui_kit::component::input::TextareaState>,
    /// The composer's height as it last drew, so the chat can draw it cached (`composer_cache.rs`).
    sizing: Rc<super::composer_cache::Sizing>,
    /// Its looping marks, which the chat's dock paints in a view of their own (`composer_marks.rs`).
    pub(super) marks: Rc<super::composer_marks::Marks>,
    pub(super) marks_view: Entity<super::composer_marks::MarksView>,
}

impl ComposerFrame {
    pub(super) fn new(
        workspace: &Entity<Workspace>,
        text: Entity<gpui_kit::component::input::TextareaState>,
        search: Entity<gpui_kit::component::input::InputState>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let model = cx.new(|cx| ComposerState::new(&text, search, window, cx));
        let sizing = Rc::new(super::composer_cache::Sizing::default());
        let marks = Rc::new(super::composer_marks::Marks::default());
        let marks_view = cx.new(|_| super::composer_marks::MarksView::new(marks.clone()));
        let view = cx.new(|cx| ComposerView {
            workspace: workspace.downgrade(),
            sizing: sizing.clone(),
            marks: marks.clone(),
            _state: cx.observe(&model, |_, _, cx| cx.notify()),
            _workspace_changed: cx.observe(workspace, |_, _, cx| cx.notify()),
        });
        ComposerFrame {
            model,
            view,
            text,
            sizing,
            marks,
            marks_view,
        }
    }

    /// The composer's state, to read.
    pub(super) fn state<'a>(&self, cx: &'a App) -> &'a ComposerState {
        self.model.read(cx)
    }

    /// Change the composer's state. It draws again with the window; call `cx.notify()` on the context it gives to
    /// draw only the composer.
    pub(super) fn edit<R>(
        &self,
        cx: &mut App,
        change: impl FnOnce(&mut ComposerState, &mut Context<ComposerState>) -> R,
    ) -> R {
        self.model.update(cx, change)
    }

    /// Show `note` over the text, or no note.
    pub(super) fn set_note(&self, note: Option<SharedString>, cx: &mut App) {
        self.edit(cx, |composer, _| composer.note = note);
    }

    /// A handler that asks the window for `event`, for a button the composer draws.
    pub(super) fn ask<E: 'static>(&self, event: ComposerEvent) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let model = self.model.downgrade();
        move |_, _, cx| {
            if let Err(error) = model.update(cx, |_, cx| cx.emit(event.clone())) {
                eprintln!("nexus-desktop-gpui: the composer had no window: {error}");
            }
        }
    }

    /// The composer where a view puts it.
    pub(super) fn element(&self) -> AnyElement {
        super::composer_cache::PlainComposer::new(self.view.clone().into(), self.marks.clone()).into_any_element()
    }

    /// The composer where a view puts it, cached on a frame where it did not change (`composer_cache.rs`): a streamed
    /// token then draws the transcript and not the composer. Place `marks_element` beside it, after it.
    pub(super) fn cached_element(&self) -> AnyElement {
        super::composer_cache::CachedComposer::new(self.view.clone().into(), self.sizing.clone(), self.marks.clone())
            .into_any_element()
    }

    /// The view that paints a cached composer's looping marks over it (`composer_marks.rs`). It takes no room.
    pub(super) fn marks_element(&self) -> AnyElement {
        self.marks_view.clone().into_any_element()
    }
}

/// The composer's view: it draws the box, its rows, its toolbar and its menus from the Workspace's data and the
/// composer's state (`Workspace::render_composer`). Typing notifies the text box and the composer's state, so it draws
/// this view and not the Workspace.
pub(super) struct ComposerView {
    workspace: WeakEntity<Workspace>,
    /// Its height as it last drew (`composer_cache.rs`).
    sizing: Rc<super::composer_cache::Sizing>,
    /// Where it left its looping marks, when the chat's dock paints them (`composer_marks.rs`).
    marks: Rc<super::composer_marks::Marks>,
    _state: Subscription,
    /// It draws from the Workspace's data, and a cached composer draws again only when told: any change to the
    /// Workspace tells it.
    _workspace_changed: Subscription,
}

impl Render for ComposerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        super::pane::drawn::record(super::pane::Region::Composer);
        let _timed = crate::measure::renders::composer();
        let Some(workspace) = self.workspace.upgrade() else {
            return div().into_any_element();
        };
        self.marks.begin();
        let composer = workspace.update(cx, |workspace, cx| {
            let palette = Palette::for_choice(workspace.theme, window.appearance());
            workspace.render_composer(palette, cx).into_any_element()
        });
        // Its height as drawn, for the next cached frame. Drawn cached at another height (its text wrapped to a new
        // width), it draws once more to fit.
        let sizing = self.sizing.clone();
        let view = cx.weak_entity();
        v_flex()
            .w_full()
            .child(composer)
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if sizing.measured(bounds.size.height) {
                            let view = view.clone();
                            cx.defer(move |cx| {
                                if let Err(error) = view.update(cx, |_, cx| cx.notify()) {
                                    eprintln!("nexus-desktop-gpui: the composer had no view to fit: {error}");
                                }
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }
}

impl Workspace {
    /// What the composer asked for (`ComposerEvent`): the window does it, as the composer's own update has ended.
    pub(super) fn on_composer_event(&mut self, event: &ComposerEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            ComposerEvent::Send { now } => self.submit_now(*now, window, cx),
            ComposerEvent::SendNow => {
                self.submit_forced(window, cx);
            }
            ComposerEvent::Stop => self.stop(window, cx),
            ComposerEvent::PickModel(row) => self.pick_model_row(row.clone(), window, cx),
            ComposerEvent::PickAnyAgent => self.pick_auto_any(window, cx),
            // The window's subscription keeps the draft first (`Workspace::new`).
            ComposerEvent::Edited => {
                self.chat_skills_typed(cx);
                self.slash_recent_typed(cx);
                // A sleeping cloud machine starts waking at the first key, before the message is sent.
                let typed = !self.composer.state(cx).empty;
                self.wake_on_typing(typed, cx);
            }
        }
    }

    /// "Can't reach the machine. Retrying in N s" and "Try now" over an open session's composer. The working tick
    /// counts it down (`retry_waiting_machine`); "Try now" tries at once ([`crate::machines::Machines::reconnect`]).
    fn render_machine_retry(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(self.view, View::Code(_)) {
            return None;
        }
        let (machine, left) = self.machine_retry_in()?;
        Some(
            h_flex()
                .debug_selector(|| "machine-retry".into())
                .px(px(14.))
                .py(px(10.))
                .gap(px(12.))
                .text_size(px(12.))
                .text_color(palette.muted)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .child(super::machine_retry::retry_line(left)),
                )
                .child(
                    div()
                        .flex_none()
                        .id("machine-retry-now")
                        .text_color(palette.foreground)
                        .cursor_pointer()
                        .child("Try now")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Err(error) = this.machine_source.reconnect(&machine) {
                                this.composer.edit(cx, |composer, _| composer.note = Some(error.into()));
                            }
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }
}

/// Container breakpoints, based on this composer's measured width.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ComposerLayout {
    pub control_icons: bool,
    pub chat_icons: bool,
    pub wrap: bool,
    /// What the strip under the box shows at this width (`composer_strip.rs`).
    pub strip: super::composer_strip::StripTier,
}

impl ComposerLayout {
    fn at(width: Pixels) -> Self {
        Self {
            control_icons: width <= px(520.),
            chat_icons: width <= px(600.),
            wrap: width <= px(320.),
            strip: super::composer_strip::strip_tier(f32::from(width)),
        }
    }
}

/// The note under the composer's field (a failed send, a budget, a bad attachment), with the link that may end it
/// (dictation's). A person can select and copy the note, to paste into a report or a search.
pub(super) fn composer_note_line(note: SharedString, link: Option<impl IntoElement>, palette: Palette) -> Div {
    h_flex()
        .flex_wrap()
        .gap(px(6.))
        .pt(px(10.))
        .px(px(16.))
        .text_size(px(13.5))
        .text_color(palette.muted)
        .child(super::message_text::MessageText::new("composer-note", note))
        .children(link)
}

impl Workspace {
    pub(super) fn render_composer(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        // Dragged files go to the side chat while it shows: its composer draws the outline then (`show_file_drag`).
        let dragging = self.file_drag && !self.side_chat_takes_drop();
        let focused = self.composer.state(cx).focused || dragging;
        // Focused, or with files dragged over the window, the ring turns from the hairline to a neutral ink.
        let note = self
            .composer_mic_note()
            .or_else(|| self.composer.state(cx).note.clone())
            .or_else(|| self.draft_problem(cx));
        // A Code session's agent and model are the session's own: no attach or chat model chip, but the session's own
        // model and effort chips (`code_dock.rs`), and Stop while it runs. Enter still queues a message then.
        let code = matches!(self.view, View::Code(_) | View::NewCode);
        let session = matches!(self.view, View::Code(_)) && self.runner.is_some();
        let workspace = cx.weak_entity();
        let paste = {
            let workspace = workspace.clone();
            move |item: &ClipboardItem, _: &mut Window, cx: &mut App| {
                let pasted = attachments::pasted(item);
                if !pasted.files.is_empty() {
                    let _ = workspace.update(cx, |this, cx| this.attach(pasted.files, cx));
                }
                pasted.take
                    || workspace
                        .update(cx, |this, cx| this.paste_large_text(item, cx))
                        .unwrap_or(false)
            }
        };
        let open: Rc<dyn Fn(usize, &mut Window, &mut App)> = {
            let workspace = workspace.clone();
            Rc::new(move |index, _, cx| {
                let _ = workspace.update(cx, |this, cx| {
                    let images = this.draft.images.clone();
                    this.open_image(&images, index, cx);
                });
            })
        };
        let open_artifact = ArtifactActions::open_only(self.artifact_opener(cx));
        let remove: Rc<dyn Fn(u64, &mut Window, &mut App)> = Rc::new(move |id, _, cx| {
            let _ = workspace.update(cx, |this, cx| {
                this.draft.remove(id);
                this.composer.edit(cx, |composer, _| composer.note = None);
                cx.notify();
            });
        });
        // In a sub-agent's view, Stop is that agent's: it shows while the agent may be stopped from here.
        let agent_view = self.focused_agent().is_some();
        let busy = match agent_view {
            true => self.focused_agent_stop().is_some(),
            false => self.chat_turns.asking.is_some() || self.code_running(),
        };
        let activity = self.composer_activity();
        // A queued message rewritten here: Save takes the place of Stop, Send now and Send (`toolbar_slot`), so the box
        // has one primary.
        let editing = self.queued_editing();
        // Any open session, run here or on another computer, or a chat: a queued message can be rewritten in each.
        let open_session = matches!(self.view, View::Code(_) | View::Chat);
        let home = matches!(self.view, View::NewCode);
        // A session just started trades the home's toolbar chips for its own on the start's clock (`launch_motion.rs`):
        // the home's fade out over the first quarter, then the session's fade in, so the box keeps its size.
        let launch = self.launch_frame();
        let trading = launch.is_some_and(|frame| frame.trading);
        let fade = |opacity: f32, element: AnyElement| -> AnyElement {
            h_flex().min_w_0().opacity(opacity).child(element).into_any_element()
        };
        let leaving = |element: AnyElement| match launch {
            Some(frame) if !home => fade(frame.home, element),
            _ => element,
        };
        let arriving = |element: AnyElement| match launch {
            Some(frame) => fade(frame.arriving, element),
            None => element,
        };
        // On a new session's background the box is frosted glass over the art (`backdrop.rs`).
        let frosted = self.frosted(cx);
        let layout = self.composer.state(cx).layout;
        // The activity pill. The Code now line already says what the agent is doing and for how long
        // (`render_working`), so the pill stays for a wait and for chat: one timer on screen, not two. A sub-agent's
        // view has no working line: its pill says it works. In a chat it sits in the line, before the mic; in a Code
        // session it leads the strip under the box. It opens and closes in width (`motion::reveal_width`).
        let code_view = matches!(self.view, View::Code(_));
        let pill_slot = {
            let pill = activity
                .filter(|activity| !trading && (!code_view || agent_view || activity.kind == ActivityKind::Waiting));
            let shown = pill.is_some();
            let pill = motion::presence_of("composer-activity", pill, cx)
                .map(|(_, pill)| arriving(self.render_activity(pill, palette, cx).into_any_element()));
            motion::reveal_width("composer-activity-slot", shown, pill).into_any_element()
        };
        // Settings › Appearance › Minimal composer: off, the classic box holds the chips in a toolbar under its text,
        // and what waits to go in rows over it; no strip under the box, no tray over it.
        let minimal = crate::paths::minimal_composer();
        let (mut line_pill, strip_pill) = match code_view && minimal {
            true => (None, Some(pill_slot)),
            false => (Some(pill_slot), None),
        };
        // The stacked replies are part of the message being written: they stay in the box. What is already sent and
        // waits for the turn (the queues) sits in the tray over a minimal box, in the rows of a classic one.
        let replies = self.render_reply_chips(palette, cx);
        let mut chat_queue = self.render_chat_queue(palette, cx);
        let mut on_queue = self.render_code_on_queue(palette, cx);
        let in_box = |rows: &mut Option<AnyElement>| if minimal { None } else { rows.take() };
        let classic_chat_queue = in_box(&mut chat_queue);
        let classic_on_queue = in_box(&mut on_queue);
        let measured_workspace = cx.weak_entity();
        let box_ = composer_shell(frosted, palette)
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let next = ComposerLayout::at(bounds.size.width);
                        if next != layout {
                            let workspace = measured_workspace.clone();
                            cx.defer(move |cx| {
                                let _ = workspace.update(cx, |this, cx| {
                                    if this.composer.state(cx).layout != next {
                                        this.composer.edit(cx, |composer, _| composer.layout = next);
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            // Esc closes the "+" or microphone menu before anything else hears it.
            .when(self.overlay.attach_menu() || self.overlay.mic_menu(), |shell| {
                shell.on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.overlay.close_attach_menu();
                        this.close_mic_menu();
                        cx.notify();
                    }
                }))
            })
            // Each row over the text opens and closes in height (`motion::reveal`), so the box grows and shrinks
            // instead of jumping. Their motion is the conversation's own: under an id that changes when the composer
            // passes to another one, a session opens with its rows at rest, not opening or closing from the last one's.
            .child(
                v_flex()
                    .id(ElementId::NamedInteger(
                        "composer-rows".into(),
                        self.composer.state(cx).owner,
                    ))
                    .w_full()
                    // A queued message rewritten here: what the box holds and how to leave it (`queued_edit.rs`).
                    .child(section(
                        "composer-queued-edit",
                        self.render_queued_edit_head(palette, cx),
                    ))
                    .child(section("composer-plans-off", self.render_plans_off(palette, cx)))
                    .child(section(
                        "composer-blockers",
                        self.render_start_blockers(palette, cx)
                            .or_else(|| self.render_machine_retry(palette, cx))
                            .or_else(|| self.render_limit_line(palette, cx)),
                    ))
                    // Passages of answers with their replies, sent ahead of the text (`stacked_replies.rs`).
                    .child(section("composer-replies", replies))
                    .child({
                        // The note's words stay while it closes. Dictation's note may end with a link (`mic.rs`).
                        let shown = note.is_some();
                        let link = self
                            .render_mic_note_link(palette, cx)
                            .or_else(|| self.render_pick_project_link(note.as_ref(), palette, cx));
                        let note = motion::presence_of("composer-note", note, cx)
                            .map(|(_, note)| composer_note_line(note, link, palette).into_any_element());
                        motion::reveal("composer-note", shown, note)
                    })
                    // Classic: a chat's follow-ups queued behind its answer (`chat_queue.rs`), and a Code session's
                    // messages the agent has not read yet (`code_dock.rs`), at the box's top as the Nexus app's.
                    .child(section("composer-chat-queue", classic_chat_queue))
                    .child(section("composer-on-queue", classic_on_queue))
                    // A cloud session's machine holds commits on no remote: "Archive anyway" or "Delete anyway".
                    .child(section(
                        "composer-cloud-question",
                        self.render_cloud_question(palette, cx),
                    ))
                    // A sent message's files while they go up in pieces, then what waits for the next message.
                    .child(section("composer-uploading", self.render_uploading(palette, cx)))
                    .child(section(
                        "composer-diff-comments",
                        self.render_diff_comments(palette, cx),
                    ))
                    .child(section(
                        "composer-attachments",
                        (!self.draft.is_empty()).then(|| {
                            div()
                                .pt(px(14.))
                                .pr(px(12.))
                                .pl(px(16.))
                                .child(artifact_chips(
                                    "composer",
                                    &self.draft,
                                    palette,
                                    Some(remove),
                                    None,
                                    Some(open),
                                    Some(open_artifact),
                                ))
                                .into_any_element()
                        }),
                    ))
                    .child(motion::reveal(
                        "composer-attaching",
                        self.composer.state(cx).attaching > 0,
                        Some(
                            div()
                                .pt(px(10.))
                                .px(px(16.))
                                .text_size(px(13.))
                                .text_color(palette.muted)
                                .child(tr("Preparing attachments…"))
                                .into_any_element(),
                        ),
                    )),
            )
            // Classic: the text, then the toolbar with the chips, as before the minimal composer.
            .map(|shell| {
                if minimal {
                    return shell;
                }
                let text = classic_input(Workspace::pill_textarea(
                    Textarea::new(&self.composer.text)
                        .appearance(false)
                        .on_paste(paste.clone()),
                    cx.weak_entity(),
                ))
                .id("composer-text")
                .when_some(
                    match &self.view {
                        View::Code(_) => Some((self.code_pane.height() * 0.25).clamp(62., 240.)),
                        _ => None,
                    },
                    |area, height| area.max_h(px(height)).overflow_y_scroll(),
                );
                let enabled = self.composer_send_enabled(cx);
                let send = !busy || (code && enabled);
                // A session just started keeps the home's Send while the home's chips leave.
                let send_button = if send {
                    self.render_send(palette, cx).into_any_element()
                } else {
                    leaving(self.render_send(palette, cx).into_any_element())
                };
                let toolbar = classic_toolbar()
                    .gap(px(if code { 3. } else { 8. }))
                    .when(layout.wrap, |bar| bar.flex_wrap())
                    .when(!code || session || home, |bar| {
                        bar.child(self.render_attach(palette, cx))
                    })
                    // A session with no project: the one model picker's chip (`session_picker.rs`).
                    .when(!code, |bar| bar.child(self.render_chat_model_chip(palette, cx)))
                    .when(!code, |bar| bar.children(self.render_chat_team_chip(palette, cx)))
                    .when(session && !trading, |bar| {
                        bar.child(arriving(self.session_chips(palette, cx)))
                    })
                    // The plan's 5-hour limit, after the effort; on Home, the plan chip with the account
                    // (`account_chip.rs`).
                    .when(code, |bar| bar.children(self.render_usage_donut(home, palette, cx)))
                    // Once something is stashed (`stash.rs`), after the chips, as the Nexus app's.
                    .children(self.render_stash(palette, cx))
                    .child(div().flex_1())
                    // Home: who runs it (agent and model) sits right, before the mic.
                    .when(home || code && trading, |bar| {
                        bar.child(leaving(self.render_launch_right(palette, cx)))
                    })
                    .children(line_pill.take())
                    .child(self.render_mic(palette, cx))
                    .when(!trading && super::session_voice::available(self), |bar| {
                        bar.child(super::session_voice::button(self, palette, cx))
                    })
                    .when(super::chat_voice::available(self), |bar| {
                        bar.child(super::chat_voice::button(self, palette, cx))
                    })
                    .child(toolbar_slot(
                        "stop-slot",
                        busy && !trading && !editing,
                        arriving(self.render_stop(activity, palette, cx).into_any_element()),
                    ))
                    // While a chat answers, the primary becomes Queue, which Enter presses.
                    .when(!code, |bar| {
                        bar.child(toolbar_slot(
                            "queue-slot",
                            busy && !trading,
                            arriving(self.render_queue(palette, cx).into_any_element()),
                        ))
                    })
                    // A Code turn takes a message while it runs: Send now (into the turn) and Send (queued) by Stop.
                    .when(session, |bar| {
                        bar.child(toolbar_slot(
                            "code-queue-slot",
                            busy && enabled && !trading && !editing,
                            arriving(self.render_code_queue(palette).into_any_element()),
                        ))
                    })
                    .child(toolbar_slot("send-slot", (send || trading) && !editing, send_button))
                    .when(open_session, |bar| {
                        bar.child(toolbar_slot(
                            "queued-save-slot",
                            editing,
                            self.render_queued_save(palette, cx),
                        ))
                    });
                shell.child(text).child(toolbar)
            })
            // One line: attach, the text, then the buttons that act on it. Model, effort, mode, usage and stash moved
            // to the strip under the box (`composer_strip.rs`).
            .when(minimal, |shell| {
                shell.child(
                    composer_line()
                        .when(!code || session || home, |line| {
                            line.child(
                                div()
                                    .flex_none()
                                    .pb(px(LINE_TOOL_LIFT))
                                    .child(self.render_attach(palette, cx)),
                            )
                        })
                        .child(
                            composer_line_input(Workspace::pill_textarea(
                                Textarea::new(&self.composer.text).appearance(false).on_paste(paste),
                                cx.weak_entity(),
                            ))
                            .id("composer-text")
                            .when_some(
                                match &self.view {
                                    View::Code(_) => Some((self.code_pane.height() * 0.25).clamp(38., 240.)),
                                    _ => None,
                                },
                                |area, height| area.max_h(px(height)).overflow_y_scroll(),
                            ),
                        )
                        .child(
                            composer_line_tools()
                                // A chat's pill stays in the line, before the mic; a Code session's goes to the strip.
                                .children(line_pill)
                                .child(self.render_mic(palette, cx))
                                // Voice mode (`session_voice.rs`): before the send circle, as the Assistant's, wherever
                                // this composer can send: New session, a session, or the main chat.
                                .when(!trading && super::session_voice::available(self), |tools| {
                                    tools.child(super::session_voice::button(self, palette, cx))
                                })
                                // The panel's chat has it too (`chat_voice.rs`).
                                .when(super::chat_voice::available(self), |tools| {
                                    tools.child(super::chat_voice::button(self, palette, cx))
                                })
                                .child(toolbar_slot(
                                    "stop-slot",
                                    busy && !trading && !editing,
                                    arriving(self.render_stop(activity, palette, cx).into_any_element()),
                                ))
                                // While a chat answers, the primary becomes Queue, which Enter presses.
                                .when(!code, |tools| {
                                    tools.child(toolbar_slot(
                                        "queue-slot",
                                        busy && !trading,
                                        arriving(self.render_queue(palette, cx).into_any_element()),
                                    ))
                                })
                                // A Code turn takes a message while it runs: once there is one, Send now (into the turn)
                                // and Send (queued for after it) stand beside Stop.
                                .when(session, |tools| {
                                    tools.child(toolbar_slot(
                                        "code-queue-slot",
                                        busy && self.composer_send_enabled(cx) && !trading && !editing,
                                        arriving(self.render_code_queue(palette).into_any_element()),
                                    ))
                                })
                                .map(|tools| {
                                    let enabled = self.composer_send_enabled(cx);
                                    let send = !busy || (code && enabled);
                                    // A session just started keeps the home's Send while the home's chips leave.
                                    let button = if send {
                                        self.render_send(palette, cx).into_any_element()
                                    } else {
                                        leaving(self.render_send(palette, cx).into_any_element())
                                    };
                                    let shown = super::composer_strip::send_shown(
                                        self.composer_has_draft(cx),
                                        busy,
                                        code,
                                        enabled,
                                        trading,
                                    );
                                    tools.child(toolbar_slot("send-slot", shown && !editing, button))
                                })
                                .when(open_session, |tools| {
                                    tools.child(toolbar_slot(
                                        "queued-save-slot",
                                        editing,
                                        self.render_queued_save(palette, cx),
                                    ))
                                }),
                        ),
                )
            });
        // The slash menu over the composer, or below a new session's (as the Nexus app's `.wb-new .wb-slash`).
        let below = matches!(self.view, View::NewCode);
        let slash = self.render_slash_menu(below, palette, cx);
        // The "@" and "#" menu (`mention.rs`), in the same place; it stays closed while the slash menu is open.
        let mention = self.render_mention_menu(below, palette, cx);
        let composer = composer_frame(box_, focused, palette)
            // Send now (Ctrl+Enter) in a Code session: the message goes next and stops the turn (`send_now.rs`).
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if super::send_now::is_force(&event.keystroke) && this.submit_forced(window, cx) {
                    cx.stop_propagation();
                }
            }))
            // Up, Down, Enter, Tab and Esc go to the slash or mention menu while one is open, before the text takes them.
            // With no menu open, they walk through the session's sent messages (`prompt_history.rs`).
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.chat_skill_move(false, cx)
                    || this.slash_move(false, cx)
                    || this.mention_move(false, cx)
                    || this.recall_sent(false, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.chat_skill_move(true, cx)
                    || this.slash_move(true, cx)
                    || this.mention_move(true, cx)
                    || this.recall_sent(true, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, action: &Enter, window, cx| {
                if action.shift && !action.secondary && matches!(this.view, View::Code(_) | View::NewCode) {
                    let composer = this.composer.text.read(cx);
                    let range = composer.selected_range();
                    let at = if range.is_empty() {
                        composer.cursor()..composer.cursor()
                    } else {
                        range
                    };
                    if let Some(edit) =
                        nexus_workbench::markdown_newline::markdown_newline(&composer.value(), at.start, at.end)
                    {
                        this.composer.text.update(cx, |state, cx| {
                            state.set_selected_range(edit.range, cx);
                            state.replace(edit.insert, window, cx);
                            state.set_selected_range(edit.caret..edit.caret, cx);
                        });
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                }
                if !action.shift
                    && !action.secondary
                    && (this.chat_skill_complete(window, cx)
                        || this.slash_complete_active(true, window, cx)
                        || this.mention_pick_active(false, window, cx))
                {
                    cx.stop_propagation();
                }
            }))
            // Tab takes a menu's pick first; otherwise it nests a list item, and Shift+Tab lifts one.
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.chat_skill_complete(window, cx)
                    || this.slash_complete_active(false, window, cx)
                    || this.mention_pick_active(true, window, cx)
                    || this.indent_list_item(false, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            // Shift+Tab lifts a list item; at the start of a Code prompt it cycles the permission mode (`code_dock.rs`).
            .capture_action(cx.listener(|this, _: &OutdentInline, window, cx| {
                if this.indent_list_item(true, window, cx) || this.cycle_mode_at_prompt(cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.chat_skill_dismiss(cx)
                    || this.slash_dismiss(cx)
                    || this.mention_dismiss(cx)
                    || this.cancel_queued_edit(window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .children(self.render_chat_skills(palette, cx))
            .children(slash)
            .children(mention)
            .when(dragging, |frame| {
                let chat = matches!(self.view, View::Chat);
                frame.child(drop_overlay(
                    if chat {
                        tr("Drop images or files to attach them")
                    } else {
                        tr("Drop files to attach them")
                    },
                    drop_hint(if chat { Target::Chat } else { Target::Code }),
                    palette,
                ))
            });
        // Chat only, above the box: whether Nexus can pay the next call. A Code session runs on its agent's
        // own plan.
        let pay = if code {
            None
        } else {
            self.render_pay_notice(palette, cx)
        };
        // The 8px under the notice is its own, so it opens and closes with it.
        let pay = pay.map(|pay| div().pb(px(8.)).child(pay).into_any_element());
        // Under the box: where it runs and who runs it (`composer_strip.rs`). It travels with the box when a session
        // starts.
        // The classic box has none: its chips are in its toolbar, and the where line under it (`new_code.rs`).
        let strip = minimal
            .then(|| self.render_composer_strip(strip_pill, palette, cx))
            .flatten();
        // Over the box: what waits to go (`composer_tray`). Its rows open and close in height as the box's do, under
        // the conversation's own id. The classic box holds them in its rows, so it shows no tray.
        let tray_shown = chat_queue.is_some() || on_queue.is_some();
        let tray = composer_tray(frosted, palette)
            // A chat's follow-ups queued behind its answer (`chat_queue.rs`).
            .child(section("composer-chat-queue", chat_queue))
            // A Code session's messages the agent has not read yet, "On queue" (`code_dock.rs`).
            .child(section("composer-on-queue", on_queue))
            .into_any_element();
        // Under an id that changes with the conversation, as the box's rows: a session opens with its tray at rest.
        let tray = div()
            .id(ElementId::NamedInteger(
                "composer-tray".into(),
                self.composer.state(cx).owner,
            ))
            .w_full()
            .child(motion::reveal("composer-tray", tray_shown, Some(tray)));
        self.move_launch_composer(
            v_flex()
                .debug_selector(|| "composer-stack".into())
                .w_full()
                .child(motion::reveal("composer-pay", pay.is_some(), pay))
                .child(tray)
                .child(composer)
                .children(strip),
            cx,
        )
    }

    /// What the composer's session is doing now (`activity_of`): the open Code session's state and its pending
    /// approval, or the open chat's answer.
    pub(super) fn composer_activity(&self) -> Option<Activity> {
        // In a sub-agent's view, that agent's state, not the lead's.
        if let Some(node) = self.focused_agent() {
            return agent_activity(node.status);
        }
        match &self.view {
            View::Code(view) => activity_of(
                code::pending_approval(&view.blocks).is_some(),
                self.code_session().map(|session| session.status),
                Start::of(view.pending.as_ref()),
                false,
                view.working_since,
            ),
            View::Chat => activity_of(false, None, Start::None, self.chat_turns.asking.is_some(), None),
            _ => None,
        }
    }

    /// Whether the composer's activity marks (the pill's dot, Stop's arc) hold still: while the person asked for less
    /// motion, and on a wait, where nothing works.
    fn activity_still(&self, activity: Activity, cx: &App) -> bool {
        cx.reduce_motion() || activity.kind == ActivityKind::Waiting
    }

    /// The activity status (`Activity`), before dictation and Stop: quiet text as the toolbar's chips, no fill. The
    /// dot in the state's color, the words, and the turn's clock in tabular figures, so it does not jitter as it
    /// counts. The dot breathes as the brand's calm working mark (`motion::BREATHE`), not a blink. It holds still while
    /// the person asked for less motion, or on a wait.
    /// A narrow composer keeps the dot and the clock; the words move to the tooltip. Its slot opens and closes with
    /// the turn (`render_composer`).
    fn render_activity(&self, activity: Activity, palette: Palette, cx: &Context<Self>) -> AnyElement {
        let tone = activity.kind.tone(palette);
        let still = self.activity_still(activity, cx);
        let dot = div().size(px(6.)).flex_none().rounded_full().bg(tone);
        let dot = if still {
            dot.into_any_element()
        } else if self.composer.marks.overlaid() {
            // In the chat's dock the dot breathes in a view of its own, so its ticks keep the composer cached.
            let place = div().size(px(6.)).flex_none();
            self.composer
                .marks
                .place(super::composer_marks::Mark::Dot, tone, place)
                .into_any_element()
        } else {
            dot.with_animation(
                "composer-activity-dot",
                Animation::new(motion::BREATHE)
                    .repeat()
                    .with_max_fps(crate::motion::LOOP_FPS)
                    .with_easing(pulsating_between(0.62, 1.0)),
                |dot, delta| dot.opacity(delta),
            )
            .into_any_element()
        };
        let narrow = self.composer.state(cx).layout.control_icons;
        // The label stays English in `Activity` (it is `Copy`, and tests read it); it is translated here, where shown.
        let label = tr(activity.label);
        let tip = label.clone();
        let status = h_flex()
            .id("composer-activity")
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .h(px(28.))
            .px(px(6.))
            .gap(px(7.))
            .flex_none()
            .text_size(px(13.))
            .text_color(palette.muted)
            .child(dot)
            .when(!narrow, |pill| pill.child(label))
            .when_some(activity.since, |pill, since| {
                pill.child(
                    div()
                        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                        .text_color(palette.faint)
                        .child(format::elapsed_clock(since.elapsed())),
                )
            });
        status.into_any_element()
    }

    /// Whether a composer is on screen to take files: a chat or a Code session, the Workbench not over it.
    pub(super) fn composer_shown(&self) -> bool {
        self.workspace_open()
            && matches!(self.view, View::Chat | View::Code(_) | View::NewCode)
            && !(self.side.open && self.side.maximized)
    }

    /// Ask for files to attach (`.composer-attach`, the file picker).
    fn pick_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| this.attach_paths(paths, cx));
            }
        })
        .detach();
    }

    /// Files dropped on the window or picked: they attach to the composer on screen, or to the message being edited,
    /// which is then the one place to type.
    pub(super) fn attach_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let files = paths.iter().map(|path| attachments::from_path(path)).collect();
        let edit: Option<super::message_editor::Slot<Self>> = match self.view {
            View::Code(_) => Some(super::code_view::edit_attachments),
            View::Chat => Some(super::chat_rewind::edit_attachments),
            _ => None,
        };
        match edit {
            Some(slot) if slot(self).is_some() => super::message_editor::attach(self, files, slot, cx),
            _ => self.attach(files, cx),
        }
    }

    /// Read and prepare `files` off the UI thread, then add what fits to the draft and say what did not, as the
    /// Nexus app does (`attachments::take`, `prepare`, `merge`).
    pub(super) fn attach(&mut self, files: Vec<attachments::Incoming>, cx: &mut Context<Self>) {
        if !self.composer_shown() || files.is_empty() {
            return;
        }
        let target = if matches!(self.view, View::Chat) {
            Target::Chat
        } else {
            Target::Code
        };
        let (taken, after, folders) = attachments::take(target, files);
        // The draft they were dropped on, even if another session is open when they are read.
        let owner = self.draft_owner(cx);
        self.composer.edit(cx, |composer, _| composer.attaching += 1);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut prepared = cx
                .background_executor()
                .spawn(async move { attachments::prepare(taken) })
                .await;
            prepared.errors.extend(folders);
            let _ = this.update(cx, |this, cx| {
                this.composer.edit(cx, |composer, _| composer.attaching -= 1);
                let problem = this.merge_attachments(owner, prepared, cx).or(after);
                this.composer
                    .edit(cx, |composer, _| composer.note = problem.map(Into::into));
                cx.notify();
            });
        })
        .detach();
    }

    /// Show the suggestion as the composer's placeholder, or the usual one without it.
    pub(super) fn sync_placeholder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder: SharedString = self.suggestion.clone().unwrap_or_else(|| {
            if matches!(self.view, View::NewCode) {
                PLACEHOLDER.into()
            } else if matches!(self.view, View::Code(_)) {
                if self.code_running() {
                    tr("Enter queues for after this turn · {now} sends now")
                        .replace("{now}", super::send_now::force_keys())
                        .into()
                } else {
                    tr("Reply to the agent")
                }
            } else if self.chat_turns.asking.is_some() {
                tr("Queue a follow-up while this answers")
            } else if self.open_chat.head(cx).id().is_some() {
                tr("Reply")
            } else if self.panel {
                tr("Ask Nexus")
            } else {
                PLACEHOLDER.into()
            }
        });
        if self.composer.state(cx).placeholder != placeholder {
            self.composer
                .edit(cx, |composer, _| composer.placeholder = placeholder.clone());
            self.composer
                .text
                .update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
        }
    }

    /// Attach (`.composer-attach`): a 28px ring with a plus, opening a small menu of the ways in this app to add to
    /// the prompt. Nexus UI's "+" opens the file picker straight away; the menu keeps that one click away and names
    /// the clipboard too, which otherwise only Ctrl+V knew about.
    fn render_attach(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.overlay.attach_menu();
        let button = attach_ring("attach", open, palette)
            .debug_selector(|| "composer-attach".into())
            .when(!open, |button| {
                button.tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(tr("Add files and more")).build(window, cx)
                })
            })
            // This press only opens the menu. While it is open, the window's menu backdrop covers this button, so a
            // second press closes the menu there, and `motion::presence` plays its exit.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_overlay(Overlay::AttachMenu);
                    cx.notify();
                }),
            );
        div()
            .relative()
            .child(button)
            .when_some(motion::presence("attach-menu", open, cx), |frame, phase| {
                let menu = phase.menu("attach-menu", 4., self.render_attach_menu(palette, cx));
                frame.child(super::code_dock::menu_layer(menu, Anchor::BottomLeft))
            })
    }

    /// The "+" menu: the app's menu box (`.wb-pop`) with the chat menu's icon rows.
    fn render_attach_menu(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, icon: Lucide, label: SharedString, keys: Option<&'static str>| {
            h_flex()
                .id(id)
                .h(px(30.))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(|style| style.bg(palette.menu_hover))
                .child(super::glyph(icon, palette.icon).size(px(15.)))
                .child(div().flex_1().child(label))
                .when_some(keys, |row, keys| {
                    row.child(div().text_size(px(12.)).text_color(palette.faint).child(keys))
                })
        };
        let paste_keys = if cfg!(target_os = "macos") { "⌘V" } else { "Ctrl+V" };
        super::code_dock::menu_box("attach-menu", 232., palette)
            .text_size(px(13.))
            .child(
                item("attach-files", Lucide::Paperclip, tr("Attach images or files"), None).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.overlay.close_attach_menu();
                        this.pick_files(cx);
                    },
                )),
            )
            .child(
                item("attach-artifacts", Lucide::Layers, tr("Add artifacts…"), None).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.overlay.close_attach_menu();
                        this.open_artifact_picker(window, cx);
                    },
                )),
            )
            .child(
                item(
                    "attach-paste",
                    Lucide::Clipboard,
                    tr("Paste from clipboard"),
                    Some(paste_keys),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.overlay.close_attach_menu();
                    this.attach_clipboard(cx);
                })),
            )
    }

    /// The clipboard's images and files, as a paste in the prompt would take them.
    fn attach_clipboard(&mut self, cx: &mut Context<Self>) {
        let files = cx
            .read_from_clipboard()
            .map(|item| attachments::pasted(&item).files)
            .unwrap_or_default();
        if files.is_empty() {
            self.composer.edit(cx, |composer, _| {
                composer.note = Some(tr("The clipboard has no images or files to attach"))
            });
            cx.notify();
        } else {
            self.attach(files, cx);
        }
    }

    /// Whether the composer holds something to send: text, a file, a diff comment or a reply.
    pub(super) fn composer_has_draft(&self, cx: &App) -> bool {
        !self.composer.state(cx).empty
            || !self.draft.is_empty()
            || !self.pending_diff_comments().is_empty()
            || !self.pending_replies().is_empty()
    }

    pub(super) fn composer_send_enabled(&self, cx: &App) -> bool {
        self.composer_has_draft(cx)
            && self.composer.state(cx).attaching == 0
            && !self.start_blocked(cx)
            && self.budget_line(cx).is_none()
    }

    /// Send (`.composer-send`): a 28px filled circle with an arrow, faded while there is nothing to send.
    fn render_send(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = self.composer_send_enabled(cx);
        let title: SharedString = self
            .budget_line(cx)
            .unwrap_or_else(|| {
                if self.code_running() {
                    tr("Queue: sent when this turn ends ({keys})").replace("{keys}", "Enter")
                } else {
                    tr("Send").to_string()
                }
            })
            .into();
        send_circle("send", enabled, palette)
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .on_click(self.composer.ask(ComposerEvent::Send { now: false }))
    }

    /// A running Code session's Send now: a hairline 28px pill with the bolt glyph, beside Send (which queues). The
    /// message goes into the turn under way, and the agent reads it at its next step (`send_now.rs`).
    fn render_code_queue(&self, palette: Palette) -> impl IntoElement {
        let title: SharedString = tr("Send now: the agent reads it at its next step ({keys})")
            .replace("{keys}", super::send_now::force_keys())
            .into();
        queue_pill("code-queue", Lucide::Zap, tr("Send now"), palette)
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .on_click(self.composer.ask(ComposerEvent::SendNow))
    }

    /// Queue (`.wb-composer-queue`): a filled 28px pill with the list glyph, faded while there is nothing to queue.
    fn render_queue(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = (!self.composer.state(cx).empty || !self.draft.is_empty())
            && self.composer.state(cx).attaching == 0
            && self.budget_line(cx).is_none();
        let now = if cfg!(target_os = "macos") {
            "⌘↩"
        } else {
            "Ctrl+Enter"
        };
        let title: SharedString = self
            .budget_line(cx)
            .unwrap_or_else(|| tr("Queue: sent when this answer ends (Enter). Send now: {keys}").replace("{keys}", now))
            .into();
        h_flex()
            .id("queue")
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .h(px(28.))
            .ml(px(4.))
            .pl(px(10.))
            .pr(px(12.))
            .gap(px(6.))
            .flex_none()
            .rounded_full()
            .bg(palette.primary)
            .text_color(palette.primary_foreground)
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(!enabled, |button| button.opacity(0.4))
            .when(enabled, |button| {
                button
                    .cursor_pointer()
                    .hover(|style| style.opacity(0.88))
                    .active(|style| style.opacity(0.72))
            })
            .on_click(self.composer.ask(ComposerEvent::Send { now: false }))
            .child(
                Icon::new(Lucide::ListOrdered)
                    .size(px(14.))
                    .text_color(palette.primary_foreground),
            )
            .child(tr("Queue"))
    }

    /// Stop (`.wb-composer-stop`): a 28px hairline ring around a filled 9px square (`.wb-stop-square`). In a Code
    /// session it interrupts the turn, and says what that does to the agent's sub-agents (`interrupt.ts`). While the
    /// turn runs, a 1.5px arc in the activity's color turns on the ring itself (`assets::STOP_ARC`), so the one button
    /// that ends the work also shows it is under way. It holds still where the pill's dot does: less motion, a wait.
    fn render_stop(&self, activity: Option<Activity>, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let title: SharedString = match self.focused_agent() {
            Some(_) => tr("Stop this agent"),
            None => self
                .code_session()
                .map(|session| super::code_dock::interrupt_title(session.agent).into())
                .unwrap_or_else(|| tr("Stop (Esc)")),
        };
        // The arc wears the activity's color and holds still when the pill's dot does (`activity_still`).
        let (tone, still) = match activity {
            Some(activity) => (activity.kind.tone(palette), self.activity_still(activity, cx)),
            None => (palette.working(), cx.reduce_motion()),
        };
        let marks = self.composer.marks.overlaid().then_some(&self.composer.marks);
        stop_ring("stop", tone, still, marks, palette)
            .tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            .on_click(self.composer.ask(ComposerEvent::Stop))
            .into_any_element()
    }
}

/// `.composer-drop`: what a drop does, over a composer's box while files are dragged over the window, and what it
/// takes ([`drop_hint`]). It fades in (`motion::fade_in`). The session's and the side chat's composers draw the same one.
pub(super) fn drop_overlay(label: impl Into<SharedString>, hint: SharedString, palette: Palette) -> impl IntoElement {
    let overlay = v_flex()
        .absolute()
        .inset_0()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(palette.foreground)
        .bg(palette.raised.opacity(0.92))
        .items_center()
        .justify_center()
        .gap(px(2.))
        .child(
            div()
                .text_size(px(13.5))
                .text_color(palette.foreground)
                .child(label.into()),
        )
        .child(div().text_size(px(12.)).text_color(palette.muted).child(hint));
    motion::fade_in(overlay, "composer-drop")
}

/// What a drop takes, under its label: a chat images and data files; a session any file, within its limits.
pub(super) fn drop_hint(target: Target) -> SharedString {
    match target {
        Target::Chat => tr("Images, CSV, JSON, text and Excel files"),
        Target::Code => tr("Up to {count} files · {size} each")
            .replace("{count}", &nexus_workbench::attachments::MAX_FILES.to_string())
            .replace(
                "{size}",
                &format::attachment_size(nexus_workbench::attachments::MAX_FILE_BYTES),
            )
            .into(),
    }
}

/// A row over the composer's text (a note, the queue, the attachments): it opens and closes in height
/// (`motion::reveal`). Its content is gone as it closes, so it closes as space.
fn section(id: &'static str, content: Option<AnyElement>) -> impl IntoElement {
    motion::reveal(id, content.is_some(), content)
}

/// A button that comes and goes in a composer's toolbar (Stop, Queue, Send): it opens and closes in width
/// (`motion::reveal_width`), so Stop slides in where Send slides out. While it leaves it takes no clicks.
pub(super) fn toolbar_slot(id: &'static str, shown: bool, button: impl IntoElement) -> impl IntoElement {
    let button = if shown {
        button.into_any_element()
    } else {
        div()
            .relative()
            .child(button)
            .child(div().id("leaving").absolute().inset_0().occlude())
            .into_any_element()
    };
    motion::reveal_width(id, shown, Some(button))
}

/// Attachment cards (`file_card.rs`): an image's thumbnail or the file's kind ("PDF") on a tile, the name, the kind and
/// size, and a remove button when `on_remove` is given (the composer's, not a sent question's). While the draft's files
/// go up in pieces (`Draft::upload`), such a file's card says how much has gone, with a 2 px bar along its foot, and
/// its ✕ calls `on_cancel`. A click on an image's card calls `on_open` with its place among the draft's images, to show
/// it full size (`image_viewer.rs`).
pub(super) fn attachment_chips(
    id: impl Into<SharedString>,
    draft: &Draft,
    palette: Palette,
    on_remove: Option<Rc<dyn Fn(u64, &mut Window, &mut App)>>,
    on_cancel: Option<Rc<dyn Fn(u64, &mut Window, &mut App)>>,
    on_open: Option<Rc<dyn Fn(usize, &mut Window, &mut App)>>,
) -> Div {
    artifact_chips(id, draft, palette, on_remove, on_cancel, on_open, None)
}

/// [`attachment_chips`], and a referenced artifact's chip (`artifact_refs.rs`): its kind's icon, its title and the
/// version it was added at, with a hairline ring that sets it apart from a file. A click calls `on_artifact`'s open, to
/// open it beside the chat; a sent message's chip also has a ⋯ menu when `on_artifact` gives one
/// (`artifact_chip_menu.rs`). In the composer (`on_remove` given) a new chip slides 8 px in from the right as it fades
/// in (brand v5's attaching motion, 200 ms); a sent message's chips load still.
pub(super) fn artifact_chips(
    id: impl Into<SharedString>,
    draft: &Draft,
    palette: Palette,
    on_remove: Option<Rc<dyn Fn(u64, &mut Window, &mut App)>>,
    on_cancel: Option<Rc<dyn Fn(u64, &mut Window, &mut App)>>,
    on_open: Option<Rc<dyn Fn(usize, &mut Window, &mut App)>>,
    on_artifact: Option<ArtifactActions>,
) -> Div {
    let id: SharedString = id.into();
    let images = draft.images.len();
    let arriving = on_remove.is_some();
    h_flex()
        .flex_wrap()
        .gap(px(6.))
        .children(draft.all().enumerate().map(|(index, attachment)| {
            if let Some(reference) = attachment.artifact.clone() {
                let open = on_artifact.as_ref().map(|actions| actions.open.clone());
                // A sent chip has the ⋯ menu; the composer's keeps its ✕.
                if let Some(menu) = on_artifact.as_ref().and_then(|actions| actions.menu.clone())
                    && on_remove.is_none()
                {
                    let (chip_id, attachment_id, chip_ref) = (id.clone(), attachment.id, reference.clone());
                    return SentArtifactChip {
                        key: format!("{id}-artifact-{attachment_id}").into(),
                        reference,
                        palette,
                        menu,
                        chip: Box::new(move |slot| {
                            artifact_chip(&chip_id, attachment_id, &chip_ref, palette, None, open, Some(slot))
                        }),
                    }
                    .into_any_element();
                }
                let chip = artifact_chip(&id, attachment.id, &reference, palette, on_remove.clone(), open, None);
                return if arriving {
                    chip.with_animation(
                        ElementId::NamedInteger("artifact-arrive".into(), attachment.id),
                        Animation::new(motion::UI_LONG).with_easing(motion::ease_out),
                        |chip, t| chip.opacity(t).left(px(8. * (1. - t))),
                    )
                    .into_any_element()
                } else {
                    chip.into_any_element()
                };
            }
            let attachment_id = attachment.id;
            let open = on_open.clone().filter(|_| index < images);
            let share = draft.upload.as_ref().and_then(|run| run.share(attachment_id));
            // A file going up in pieces cancels its send; any other card removes itself, or has no button while a send runs.
            let action = match share {
                Some(_) => on_cancel
                    .clone()
                    .map(|on_cancel| ("cancel-attachment", tr("Cancel"), on_cancel)),
                None => on_remove
                    .clone()
                    .map(|on_remove| ("remove-attachment", tr("Remove"), on_remove)),
            };
            let button = action.map(|(button, label, action)| {
                div()
                    .id(ElementId::NamedInteger(button.into(), attachment_id))
                    .size(px(20.))
                    .flex_none()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette.muted)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
                    .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
                    .on_click(move |_, window, cx| action(attachment_id, window, cx))
                    .child(Icon::new(Lucide::X).size(px(12.)))
                    .into_any_element()
            });
            let kind = super::attached_files::kind(&attachment.name);
            let word = if attachment.media_type.is_some() {
                tr("Image")
            } else {
                tr(kind.word)
            };
            let detail: SharedString = match share {
                Some(share) => format!("{} · {}%", tr("Uploading"), format::percent_floor(share)).into(),
                None => super::file_card::detail(&word, attachment.size()).into(),
            };
            let card = super::file_card::file_card(
                super::file_card::FileCard {
                    id: ElementId::NamedInteger(id.clone(), attachment_id),
                    name: attachment.name.clone().into(),
                    label: kind.label.into(),
                    detail,
                    thumbnail: attachment.thumbnail.clone(),
                    progress: share,
                },
                button,
                palette,
            )
            .when_some(open, |card, open| {
                card.cursor_pointer()
                    .tooltip(|window, cx| Tooltip::new(tr("Open full size")).build(window, cx))
                    .on_click(move |_, window, cx| open(index, window, cx))
            });
            // A card dropped in the composer slides in as an artifact's chip does; a sent message's loads still.
            if arriving {
                card.with_animation(
                    ElementId::NamedInteger("file-arrive".into(), attachment_id),
                    Animation::new(motion::UI_LONG).with_easing(motion::ease_out),
                    |card, t| card.opacity(t).left(px(8. * (1. - t))),
                )
                .into_any_element()
            } else {
                card.into_any_element()
            }
        }))
}

/// One referenced artifact's chip ([`artifact_chips`]). `slot` is a sent chip's end, its version with the ⋯ over it
/// (`artifact_chip_menu.rs`); without it the version sits after the title.
fn artifact_chip(
    id: &SharedString,
    attachment_id: u64,
    reference: &Arc<ArtifactRef>,
    palette: Palette,
    on_remove: Option<Rc<dyn Fn(u64, &mut Window, &mut App)>>,
    on_artifact: Option<OpenArtifact>,
    slot: Option<AnyElement>,
) -> Stateful<Div> {
    let tip: SharedString = format!("{} · {}", reference.kind, reference.version_label()).into();
    let has_slot = slot.is_some();
    h_flex()
        .id(ElementId::NamedInteger(format!("{id}-artifact").into(), attachment_id))
        .debug_selector(|| "artifact-chip".into())
        .relative()
        .h(px(26.))
        .max_w(px(280.))
        .pl(px(8.))
        .pr(px(if on_remove.is_some() || has_slot { 4. } else { 8. }))
        .gap(px(6.))
        .rounded(px(6.))
        .bg(palette.selected)
        .border_1()
        .border_color(palette.border)
        .text_size(px(12.))
        // A sent chip answers the pointer as a row does: the hover fill over its own.
        .when(has_slot, |chip| {
            chip.hover(move |style| style.bg(palette.selected.blend(palette.hover)))
        })
        .child(
            h_flex()
                .id(ElementId::NamedInteger("open-artifact".into(), attachment_id))
                .h_full()
                .min_w(px(0.))
                .gap(px(6.))
                .child(
                    Icon::new(super::artifact_picker::kind_icon(reference.kind()))
                        .size(px(14.))
                        .text_color(palette.foreground),
                )
                .child(div().min_w(px(0.)).truncate().child(reference.title.clone()))
                .when(!has_slot, |name| {
                    name.child(
                        div()
                            .flex_none()
                            .text_color(palette.muted)
                            .child(reference.version_label()),
                    )
                })
                .when_some(on_artifact, |name, open| {
                    let reference = reference.clone();
                    name.cursor_pointer()
                        .tooltip(move |window, cx| {
                            Tooltip::new(tr("Open · {name}").replace("{name}", &tip)).build(window, cx)
                        })
                        .on_click(move |_, window, cx| open((*reference).clone(), window, cx))
                }),
        )
        .children(slot)
        .when_some(on_remove, |chip, remove| {
            chip.child(
                div()
                    .id(ElementId::NamedInteger("remove-artifact".into(), attachment_id))
                    .size(px(18.))
                    .flex_none()
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette.muted)
                    .cursor_pointer()
                    .hover(|style| style.bg(palette.hover).text_color(palette.foreground))
                    .tooltip(|window, cx| Tooltip::new(tr("Remove")).build(window, cx))
                    .on_click(move |_, window, cx| remove(attachment_id, window, cx))
                    .child(Icon::new(Lucide::X).size(px(12.))),
            )
        })
}

/// The strip under the box (`composer_strip.rs` decides which).
impl Workspace {
    fn strip_facts(&self, cx: &App) -> super::composer_strip::StripFacts {
        use super::composer_strip::{StripFacts, StripView};
        let view = match self.view {
            View::NewCode => StripView::Home,
            View::Chat => StripView::Chat,
            View::Code(_) => StripView::Code,
            _ => StripView::Other,
        };
        StripFacts {
            view,
            // The IDE's project chat always has its project (`render_new_code`).
            plain: self.code_form.plain && !self.ide_active(),
            empty_chat: self.open_chat.entries(cx).is_empty() && !self.chat_open.loading,
            panel: self.panel,
        }
    }

    /// The strip under the composer's box. `pill` is the activity pill's slot, for a Code session's strip.
    /// A session just started shows the home's strip leaving, then its own arriving, on the start's clock
    /// (`launch_motion.rs`). The arriving strip holds its place from the start, under the leaving one, so the dock keeps
    /// one height and the window does not draw again when they trade (`floating_dock.rs`).
    pub(super) fn render_composer_strip(
        &self,
        pill: Option<AnyElement>,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use super::composer_strip::{StripKind, leaving_kind, strip_kind};
        let kind = strip_kind(self.strip_facts(cx));
        let frame = self.launch_frame().filter(|_| !matches!(kind, StripKind::Home { .. }));
        let Some(frame) = frame else {
            return self.strip(kind, pill, true, palette, cx);
        };
        let arriving = self.strip(kind, pill, true, palette, cx);
        if !frame.trading {
            return arriving.map(|strip| div().w_full().opacity(frame.arriving).child(strip).into_any_element());
        }
        // Only the arriving strip fits its where line: two would name and unname the machine in turn.
        let leaving = self.strip(leaving_kind(kind, self.code_form.plain), None, false, palette, cx);
        Some(
            div()
                .w_full()
                .relative()
                // Each layer has an id of its own: the two strips share chips (a chat's model chip), so their ids
                // differ by the layer.
                .child(
                    div()
                        .id("composer-strip-arriving")
                        .w_full()
                        .opacity(0.)
                        .children(arriving),
                )
                .children(leaving.map(|strip| {
                    div()
                        .id("composer-strip-leaving-layer")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .opacity(frame.home)
                        .child(strip)
                        // It leaves: it takes no clicks.
                        .child(div().id("composer-strip-leaving").absolute().inset_0().occlude())
                }))
                .into_any_element(),
        )
    }

    /// `fits`: this strip measures its where line's room (`where_fit.rs`).
    fn strip(
        &self,
        kind: super::composer_strip::StripKind,
        pill: Option<AnyElement>,
        fits: bool,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use super::composer_strip::StripKind;
        let fits = fits && matches!(kind, StripKind::Home { .. } | StripKind::NewChat);
        let (left, right): (Option<AnyElement>, Vec<AnyElement>) = match kind {
            StripKind::None => return None,
            StripKind::Home { plain } => {
                let left = self.render_where_line(plain, true, palette, cx).into_any_element();
                let mut right = vec![self.render_launch_right(palette, cx)];
                right.extend(self.render_usage_donut(true, palette, cx));
                right.extend(self.render_stash(palette, cx));
                (Some(left), right)
            }
            StripKind::NewChat | StripKind::Chat => {
                let left = matches!(kind, StripKind::NewChat)
                    .then(|| self.render_where_line(true, true, palette, cx).into_any_element());
                let mut right = vec![self.render_chat_model_chip(palette, cx)];
                right.extend(self.render_chat_team_chip(palette, cx));
                right.extend(self.render_stash(palette, cx));
                (left, right)
            }
            StripKind::Session => {
                let mut right = Vec::new();
                if self.runner.is_some() {
                    right.push(self.session_chips(palette, cx));
                }
                right.extend(self.render_usage_donut(false, palette, cx));
                right.extend(self.render_stash(palette, cx));
                (pill, right)
            }
        };
        // The tier (`composer_strip::StripTier`) has the right half step down by width, and the left half truncate
        // in what is left, so the halves never overlap. Under 360px each takes a row.
        let two_rows = self.composer.state(cx).layout.strip.two_rows;
        // Stacked, the spacer no longer sits beside the where line, so its room says nothing about it.
        let fits = fits && !two_rows;
        Some(
            h_flex()
                .debug_selector(|| "composer-strip".into())
                .w_full()
                .min_h(px(28.))
                .pt(px(6.))
                .px(px(4.))
                .gap(px(2.))
                .when(two_rows, |strip| strip.flex_wrap())
                // The left half stays in the tree when it is empty, so the chips keep their place as a new chat
                // becomes an open one.
                .child(
                    h_flex()
                        .debug_selector(|| "composer-strip-where".into())
                        .min_w_0()
                        .flex_shrink(1.)
                        .when(two_rows, |half| half.w_full())
                        .children(left),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w(px(super::where_fit::SPACER_MIN))
                        .when(fits, |spacer| {
                            spacer.child(self.composer.state(cx).where_fit.clone().measure_spare(cx))
                        }),
                )
                .child(
                    h_flex()
                        .debug_selector(|| "composer-strip-who".into())
                        .flex_none()
                        .gap(px(2.))
                        .children(right),
                )
                .into_any_element(),
        )
    }

    /// The session's model, effort and mode chips. In a sub-agent's view they are the lead's: shown, not changed from
    /// here.
    fn session_chips(&self, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let chips = self.render_code_chips(palette, cx);
        if self.focused_agent().is_none() {
            return chips;
        }
        div()
            .id("lead-code-chips")
            .relative()
            .opacity(0.6)
            .tooltip(|window, cx| Tooltip::new(tr("The lead's model and effort")).build(window, cx))
            .child(chips)
            .child(div().absolute().inset_0().occlude())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's prelude has a `test` attribute of its own.
    use gpui_kit::{
        Context, FocusHandle, InteractiveElement, IntoElement, Modifiers, MouseButton, ParentElement, Render,
        StatefulInteractiveElement, Styled, TestAppContext, Window, div, px,
    };

    use super::composer_frame;
    use crate::palette::{Palette, ThemeChoice};

    /// A composer in small: a focusable text area and a button in the frame, and the workspace's focus counter.
    struct Probe {
        text: FocusHandle,
        focused: bool,
        focus_changes: usize,
        clicks: usize,
    }

    impl Render for Probe {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            // As `Workspace::render` counts the composer's focus changes.
            let focused = self.text.is_focused(window);
            if focused != self.focused {
                self.focused = focused;
                self.focus_changes += 1;
            }
            let palette = Palette::for_choice(ThemeChoice::Dark, gpui_kit::WindowAppearance::Dark);
            let box_ = div()
                .flex()
                .child(div().id("text").track_focus(&self.text).size(px(100.)))
                .child(
                    div()
                        .id("send")
                        .debug_selector(|| "send".into())
                        .size(px(30.))
                        // The text area loses the focus on the mouse down, as on a click on the send button.
                        .on_mouse_down(MouseButton::Left, |_, window, cx| window.blur(cx))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.clicks += 1;
                            cx.notify();
                        })),
                );
            composer_frame(box_, self.focused, palette)
        }
    }

    /// One click runs a composer button while the text area has the focus.
    #[gpui_kit::test]
    fn one_click_runs_a_button_while_the_text_has_the_focus(cx: &mut TestAppContext) {
        let (probe, cx) = cx.add_window_view(|_, cx| Probe {
            text: cx.focus_handle(),
            focused: false,
            focus_changes: 0,
            clicks: 0,
        });
        cx.update(|window, cx| {
            let text = probe.read(cx).text.clone();
            window.focus(&text, cx);
            window.refresh();
            window.draw(cx).clear(cx);
        });
        assert_eq!(probe.read_with(cx, |probe, _| probe.focus_changes), 1);
        let send = cx.debug_bounds("send").expect("the send button is drawn").center();
        cx.simulate_mouse_down(send, MouseButton::Left, Modifiers::none());
        // A frame between mouse down and mouse up, as on screen: it sees the focus change.
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        assert_eq!(probe.read_with(cx, |probe, _| probe.focus_changes), 2);
        cx.simulate_mouse_up(send, MouseButton::Left, Modifiers::none());
        assert_eq!(probe.read_with(cx, |probe, _| probe.clicks), 1);
    }
}

#[cfg(test)]
mod activity_tests {
    use std::time::Instant;

    use super::{ActivityKind, Start, activity_of};
    use crate::code::Status;

    #[test]
    fn a_wait_on_the_person_outranks_work() {
        let since = Some(Instant::now());
        let approval = activity_of(true, Some(Status::Running), Start::None, false, since).unwrap();
        assert_eq!(approval.kind, ActivityKind::Waiting);
        assert_eq!(approval.since, None);
        let needs = activity_of(false, Some(Status::NeedsYou), Start::Underway, false, since).unwrap();
        assert_eq!(needs.kind, ActivityKind::Waiting);
    }

    #[test]
    fn work_shows_its_clock_only_for_a_code_turn() {
        let since = Some(Instant::now());
        let code = activity_of(false, Some(Status::Running), Start::None, false, since).unwrap();
        assert_eq!(
            (code.kind, code.label, code.since),
            (ActivityKind::Working, "Working", since)
        );
        let chat = activity_of(false, None, Start::None, true, None).unwrap();
        assert_eq!(
            (chat.kind, chat.label, chat.since),
            (ActivityKind::Working, "Answering", None)
        );
        let starting = activity_of(false, Some(Status::Idle), Start::Underway, false, since).unwrap();
        assert_eq!((starting.label, starting.since), ("Starting", None));
    }

    #[test]
    fn a_session_at_rest_or_failed_shows_nothing() {
        assert_eq!(activity_of(false, Some(Status::Idle), Start::None, false, None), None);
        assert_eq!(activity_of(false, Some(Status::Failed), Start::None, false, None), None);
        assert_eq!(activity_of(false, None, Start::None, false, None), None);
    }

    #[test]
    fn a_failed_start_shows_nothing() {
        // The view says why the start failed, with Try again: the composer does not go on saying "Starting".
        assert_eq!(activity_of(false, None, Start::Failed, false, None), None);
        assert_eq!(
            activity_of(false, Some(Status::Failed), Start::Failed, false, None),
            None
        );
    }

    #[test]
    fn an_unanswered_card_on_a_session_at_rest_is_not_a_wait() {
        // A stream that ended without the approval's answer leaves the card open: the session no longer waits.
        assert_eq!(activity_of(true, Some(Status::Idle), Start::None, false, None), None);
        assert_eq!(activity_of(true, Some(Status::Failed), Start::None, false, None), None);
        assert_eq!(activity_of(true, None, Start::None, false, None), None);
        let live = activity_of(true, Some(Status::NeedsYou), Start::None, false, None).unwrap();
        assert_eq!(live.kind, ActivityKind::Waiting);
    }

    /// The pill shows `tr(activity.label)`, which the scan for literals passed to `tr` cannot see: every label is checked here.
    #[test]
    fn every_activity_label_has_both_translations() {
        let since = Some(Instant::now());
        let activities = [
            activity_of(true, Some(Status::Running), Start::None, false, since),
            activity_of(false, None, Start::Underway, false, None),
            activity_of(false, Some(Status::Running), Start::None, false, since),
            activity_of(false, None, Start::None, true, None),
        ];
        let labels: Vec<&str> = activities
            .iter()
            .map(|activity| activity.expect("an activity").label)
            .collect();
        assert_eq!(labels, ["Waiting for you", "Starting", "Working", "Answering"]);
        for label in labels {
            for code in ["es", "pt-BR"] {
                assert!(
                    crate::i18n::_rust_i18n_try_translate(code, label).is_some(),
                    "{code}: {label}"
                );
            }
        }
    }
}

/// Cmd+Enter: the keys that send a Code session's message into its running turn (and a chat's next message now).
pub(super) fn queue_keys() -> &'static str {
    if cfg!(target_os = "macos") {
        "⌘↩"
    } else {
        "Ctrl+Enter"
    }
}

#[cfg(test)]
mod note_tests {
    use gpui_kit::prelude::*;
    use gpui_kit::{
        Context, Div, IntoElement, Modifiers, MouseButton, Render, TestAppContext, VisualTestContext, Window,
        WindowAppearance, div, point, px,
    };

    use super::composer_note_line;
    use crate::palette::{Palette, ThemeChoice};

    struct Probe;

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let palette = Palette::for_choice(ThemeChoice::Light, WindowAppearance::Light);
            div().w(px(400.)).child(composer_note_line(
                "Budget used up. Ask an owner to raise it.".into(),
                None::<Div>,
                palette,
            ))
        }
    }

    /// A person copies the note's text into a report: a drag over it selects it.
    #[gpui_kit::test]
    fn the_composer_note_can_be_selected(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.add_window(|window, cx| {
            let probe = cx.new(|_| Probe);
            gpui_kit::base::Root::new(probe, window, cx)
        });
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.simulate_mouse_down(point(px(17.), px(18.)), MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(point(px(380.), px(18.)), Some(MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(point(px(380.), px(18.)), MouseButton::Left, Modifiers::none());
        let selected = cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            gpui_kit::base::TextSelection::selected_text(window, cx)
        });
        assert!(selected.starts_with("Budget"), "{selected:?}");
    }
}

#[cfg(all(test, target_os = "linux"))]
mod context_paste_tests {
    use super::*;
    use core::prelude::v1::test;
    use gpui_kit::component::input::TextareaState;

    struct Probe(Entity<TextareaState>);

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            composer_line_input(Textarea::new(&self.0).appearance(false)).w(px(400.))
        }
    }

    #[gpui_kit::test]
    fn right_click_paste_works_below_the_first_line_of_an_empty_composer(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let window = cx.add_window(|window, cx| {
            let probe = cx.new(|cx| Probe(cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 6))));
            gpui_kit::base::Root::new(probe, window, cx)
        });
        let input = window
            .update(cx, |root, _, cx| {
                root.view().clone().downcast::<Probe>().unwrap().read(cx).0.clone()
            })
            .unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        cx.write_to_clipboard(ClipboardItem::new_string("paste fixture".into()));
        let writing_area = cx.debug_bounds("composer-input").expect("the writing area is drawn");
        let press = point(writing_area.left() + px(35.), writing_area.bottom() - px(12.));
        cx.simulate_mouse_down(press, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(press, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        // Paste is the third row in the Linux context menu, after Cut and Copy.
        let paste = press + point(px(32.), px(73.));
        cx.simulate_click(paste, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(input.read_with(cx, |input, _| input.value()), "paste fixture");
    }
}

#[cfg(test)]
#[path = "placeholder_tests.rs"]
mod placeholder_tests;
