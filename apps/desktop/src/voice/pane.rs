//! Voice mode's pane (Nexus UI's `voice-pane.tsx`): beside the thread, or over it in a narrow window.
//! The mark at 120 px with its voice ring, one word under it, then the last two turns as captions (You quiet, Nexus
//! larger), and Mute · Type · End at the foot: round buttons with their names under them, End the only filled one.
//! The mode pill at the top says voice is on and leaves it. Type opens a box under the captions.
//! The captions are live: the person's last two lines, and the newest six lines of what Nexus says. They fill the room
//! between the mark and the foot and are clipped there, so a long answer never moves the mark or covers the buttons.
//! The older lines fade out at the top of Nexus's caption instead of being cut through.
//! Esc or End leaves voice and keeps the conversation: the summary card and the writes the call asked for land in the
//! thread ([`VoiceEvent::Ended`]). While Nexus speaks, Space talks over it. The pane itself takes the focus when it
//! opens, not a button, so Space never presses End by accident.
//!
//! The pane runs the call (`call.rs`): it does each [`Command`] (the ears, the ask, the voice, the timers) and tells
//! the call what came of it. It redraws only when what it shows changed; the level goes to the mark, which draws
//! its own frames (`mark.rs`).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_core::agent::{self as rules, Message};

use super::ask::AskReading;
use super::call::{Call, Command, Timer, VoiceReply, VoiceState};
use super::ears::{Heard, Hearing};
use super::mark::VoiceMark;
use super::speaker::Speaker;
use super::spoken::{VoiceSummary, summarize};

/// How often the pane looks whether the voice still speaks.
const SPEAKING_POLL: Duration = Duration::from_millis(100);
/// Without word events the level pulses this often, slower than 3 Hz (`browser-voice.ts`'s `PULSE_MS`).
const PULSE: Duration = Duration::from_millis(350);
/// A voice may report silence for a moment after it starts: an end sooner than this is not trusted.
const SPEECH_GRACE: Duration = Duration::from_millis(300);
/// The pane's width beside the thread.
pub const WIDTH: f32 = 400.;
/// The mark's room (its ring's) and the word under it: the centre never gets less, so nothing overlaps the mark.
const CENTER_MIN: f32 = super::mark::SIZE * super::motion::RING_ROOM + 4. + 26.;
/// Nexus's caption: its line height, and the lines it shows at most (the web's six), the newest at the bottom.
const SAID_LINE: f32 = 23.;
const SAID_LINES: f32 = 6.;
/// The person's caption shows two lines at most, then an ellipsis.
const HEARD_LINES: usize = 2;
/// The captions' room: the person's two lines and Nexus's six, with their labels. It is fixed, so the mark does not move
/// while Nexus speaks; in a short pane it shrinks, and the captions are clipped, never the mark or the foot.
const CAPTIONS_ROOM: f32 = 18. + 2. * 19.6 + 10. + 18. + SAID_LINES * SAID_LINE;
/// The foot's discs, and the room between them (`.voice-pane-disc`, `.voice-pane-foot`).
const DISC: f32 = 52.;
const FOOT_GAP: f32 = 36.;
/// The pane's column is no wider than the web's, centred, when the pane covers a wide thread.
const COLUMN_MAX: f32 = 560.;

/// The ears and the agent the call uses: the Gateway backend in the app, fakes in the tests.
pub trait Senses {
    /// Open the microphone and the speech service.
    fn hear(&self) -> Hearing;
    /// One call to the agent API.
    fn ask(&self, call: crate::agent::Call) -> crate::agent::Stream;
}

/// The app's senses: the backend's ears, and the agent API the Assistant asks.
pub struct BackendSenses(pub(crate) crate::workspace::gateway_access::AccountGateway);

impl Senses for BackendSenses {
    fn hear(&self) -> Hearing {
        self.0.hear()
    }

    fn ask(&self, call: crate::agent::Call) -> crate::agent::Stream {
        // Read at each call, as the Assistant reads the setting.
        let base = rules::base_url(
            crate::desktop_settings::load().agents_api_url.as_deref(),
            &crate::gateway::app_gateway_url(),
        );
        self.0.agent(base, call)
    }
}

/// Who answers the call's turns: the Assistant's conversation, asked here, or a Code session's agent, which the
/// window that opened the pane relays to ([`VoiceEvent::Relay`]).
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Assistant { conversation: Option<String> },
    Session,
}

/// What the pane tells the Assistant, or the Code session it relays to.
#[derive(Clone, Debug, PartialEq)]
pub enum VoiceEvent {
    /// The call asked in this conversation, or started it.
    Kept(String),
    /// A Code session's call: send `words` to the session's agent as the person's message, and answer `turn` with
    /// [`VoicePane::answered`] once the agent's turn ends.
    Relay { turn: u64, words: String },
    /// The call ended and nothing is still coming: its card, if anything was said, and the writes it asked for.
    Ended {
        summary: Option<VoiceSummary>,
        writes: Vec<Message>,
    },
    /// Switch to text: the call ends and the caret goes to the composer.
    SwitchToText,
}

/// What the pane shows, to tell whether it must redraw.
#[derive(Clone, PartialEq)]
struct Shown {
    state: VoiceState,
    heard: String,
    said: String,
    problem: Option<String>,
    muted: bool,
}

pub struct VoicePane {
    call: Call,
    senses: Rc<dyn Senses>,
    speaker: Box<dyn Speaker>,
    mark: Entity<VoiceMark>,
    level: Rc<Cell<f32>>,
    target: Target,
    focus: FocusHandle,
    typing: Option<Entity<InputState>>,
    /// Nexus's caption starts above its room, as the last frame laid it out: its top fades out.
    said_cut: Rc<Cell<bool>>,
    /// The executor's clock and the wall clock when the call started: the call's times are epoch ms.
    origin: (Instant, i64),
    landed: bool,
    _hearing: Option<Task<()>>,
    _asking: Option<Task<()>>,
    _speaking: Option<Task<()>>,
    _yield: Option<Task<()>>,
    _retry: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<VoiceEvent> for VoicePane {}

impl VoicePane {
    /// Open the pane and start the call in `conversation`. The microphone is asked for now, and only now.
    pub fn new(
        senses: Rc<dyn Senses>,
        speaker: Box<dyn Speaker>,
        conversation: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> VoicePane {
        Self::open(senses, speaker, Target::Assistant { conversation }, window, cx)
    }

    /// Open the pane for a Code session: each turn goes out as [`VoiceEvent::Relay`], not to the agent API.
    pub fn for_session(
        senses: Rc<dyn Senses>,
        speaker: Box<dyn Speaker>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> VoicePane {
        Self::open(senses, speaker, Target::Session, window, cx)
    }

    fn open(
        senses: Rc<dyn Senses>,
        speaker: Box<dyn Speaker>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> VoicePane {
        let level = Rc::new(Cell::new(0.));
        let mark = cx.new(|cx| VoiceMark::new(level.clone(), cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let wall = chrono::Utc::now().timestamp_millis();
        let mut pane = VoicePane {
            call: Call::new(wall),
            senses,
            speaker,
            mark,
            level,
            target,
            focus,
            typing: None,
            said_cut: Rc::new(Cell::new(false)),
            origin: (cx.background_executor().now(), wall),
            landed: false,
            _hearing: None,
            _asking: None,
            _speaking: None,
            _yield: None,
            _retry: None,
            _subscriptions: Vec::new(),
        };
        pane.act(cx, |call, _| call.start());
        pane
    }

    /// Epoch ms now, on the executor's clock so the tests can move it.
    fn now(&self, cx: &App) -> i64 {
        let (instant, wall) = self.origin;
        wall + cx
            .background_executor()
            .now()
            .saturating_duration_since(instant)
            .as_millis() as i64
    }

    #[cfg(test)]
    pub fn state(&self) -> VoiceState {
        self.call.state()
    }

    /// Whether the focus is in the pane: on it, or in its Type box.
    pub fn contains_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
            || self
                .typing
                .as_ref()
                .is_some_and(|field| field.focus_handle(cx).is_focused(window))
    }

    /// The call is over: the pane no longer shows, though an answer still coming may land.
    pub fn ended(&self) -> bool {
        self.call.ended()
    }

    fn shown(&self) -> Shown {
        Shown {
            state: self.call.state(),
            heard: self.call.heard.clone(),
            said: self.call.said.clone(),
            problem: self.call.problem.clone(),
            muted: self.call.muted(),
        }
    }

    /// Change the call, do what it asks, and redraw what changed.
    fn act(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Call, i64)) {
        let before = self.shown();
        let now = self.now(cx);
        change(&mut self.call, now);
        loop {
            let commands = self.call.take_commands();
            if commands.is_empty() {
                break;
            }
            for command in commands {
                self.run(command, cx);
            }
        }
        if let Some(level) = self.call.take_level() {
            self.level.set(level);
        }
        let state = self.call.state();
        self.mark.update(cx, |mark, cx| mark.set_state(state, cx));
        if self.shown() != before {
            cx.notify();
        }
        if !self.landed
            && let Some(record) = self.call.record()
        {
            self.landed = true;
            let writes = record
                .messages
                .iter()
                .filter(|message| matches!(message, Message::PendingAction { .. }))
                .cloned()
                .collect();
            cx.emit(VoiceEvent::Ended {
                summary: summarize(&record),
                writes,
            });
        }
    }

    fn run(&mut self, command: Command, cx: &mut Context<Self>) {
        match command {
            Command::Open { opening } => {
                let Hearing { mut events, _stop } = self.senses.hear();
                self._hearing = Some(cx.spawn(async move |this, cx| {
                    // Held while the ears are open: dropping this task closes the microphone.
                    let _stop = _stop;
                    while let Some(heard) = events.next().await {
                        if this.update(cx, |pane, cx| pane.heard(opening, heard, cx)).is_err() {
                            break;
                        }
                    }
                }));
            }
            Command::Close => self._hearing = None,
            Command::Ask { turn, words } => {
                let conversation = match &self.target {
                    Target::Assistant { conversation } => conversation.as_deref(),
                    Target::Session => return cx.emit(VoiceEvent::Relay { turn, words }),
                };
                let body = rules::ask_body(&words, conversation);
                let crate::agent::Stream { mut chunks, _stop } = self.senses.ask(crate::agent::Call::Ask { body });
                self._asking = Some(cx.spawn(async move |this, cx| {
                    let _stop = _stop;
                    let mut reading = AskReading::default();
                    while let Some(chunk) = chunks.next().await {
                        let last = matches!(chunk, crate::agent::Chunk::End | crate::agent::Chunk::Broken);
                        if let Some(conversation) = reading.chunk(chunk)
                            && this.update(cx, |pane, cx| pane.keep(conversation, cx)).is_err()
                        {
                            return;
                        }
                        if last {
                            break;
                        }
                    }
                    let reply = reading.finish();
                    if let Err(error) = this.update(cx, |pane, cx| pane.answered(turn, reply, cx)) {
                        eprintln!("nexus-desktop-gpui: voice: the answer came after the pane closed: {error}");
                    }
                }));
            }
            Command::Speak { turn, text } => {
                if !self.speaker.speak(&text) {
                    self._speaking = None;
                    let now = self.now(cx);
                    self.call.spoken(turn, now);
                    return;
                }
                self.call.word(turn);
                self._speaking = Some(cx.spawn(async move |this, cx| {
                    let started = cx.background_executor().now();
                    let mut pulsed = started;
                    loop {
                        cx.background_executor().timer(SPEAKING_POLL).await;
                        let now = cx.background_executor().now();
                        let go = this.update(cx, |pane, cx| {
                            let speaking = pane.speaker.speaking() || now.duration_since(started) < SPEECH_GRACE;
                            if !speaking {
                                pane.act(cx, |call, now| call.spoken(turn, now));
                                return false;
                            }
                            if now.duration_since(pulsed) >= PULSE {
                                pulsed = now;
                                pane.act(cx, |call, _| call.word(turn));
                            }
                            true
                        });
                        if !go.unwrap_or(false) {
                            break;
                        }
                    }
                }));
            }
            Command::Hush => {
                self.speaker.stop();
                self._speaking = None;
            }
            Command::Later { timer, ms } => {
                let task = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(ms)).await;
                    this.update(cx, |pane, cx| pane.act(cx, |call, now| call.fired(timer, now)))
                        .ok();
                });
                match timer {
                    Timer::Yield(_) => self._yield = Some(task),
                    Timer::Retry(_) => self._retry = Some(task),
                }
            }
        }
    }

    fn heard(&mut self, opening: u64, heard: Heard, cx: &mut Context<Self>) {
        self.act(cx, |call, now| match heard {
            Heard::Opened => call.ears_opened(opening, now),
            Heard::Failed(problem) => call.ears_failed(opening, problem),
            Heard::Words(words) => call.heard_words(&words, now),
            Heard::Turn(said) => call.heard_turn(&said, now),
            Heard::Level(value) => call.heard_level(value, now),
            Heard::Lost => call.heard_lost(),
        });
    }

    /// The answer to `turn`: the agent API's, or the Code session's that a [`VoiceEvent::Relay`] went to. A late or
    /// stale one changes nothing.
    pub fn answered(&mut self, turn: u64, reply: VoiceReply, cx: &mut Context<Self>) {
        self.act(cx, |call, now| call.answered(turn, reply, now));
    }

    fn keep(&mut self, conversation: String, cx: &mut Context<Self>) {
        let Target::Assistant { conversation: kept } = &mut self.target else {
            return;
        };
        if kept.as_deref() != Some(conversation.as_str()) {
            *kept = Some(conversation.clone());
            cx.emit(VoiceEvent::Kept(conversation));
        }
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.act(cx, |call, now| call.toggle_mute(now));
    }

    /// Talk over Nexus (Space).
    pub fn interrupt(&mut self, cx: &mut Context<Self>) {
        self.act(cx, |call, _| call.interrupt());
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.act(cx, |call, _| call.retry());
    }

    /// Leave voice (Esc or End). What was said lands in the thread once an answer still coming has landed.
    pub fn end(&mut self, cx: &mut Context<Self>) {
        self.typing = None;
        self.act(cx, |call, now| call.end(now));
        cx.notify();
    }

    /// Type: a box under the captions, its words asked as a turn.
    fn toggle_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.take().is_some() {
            self._subscriptions.clear();
            window.focus(&self.focus, cx);
            cx.notify();
            return;
        }
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Type to Nexus"));
        field.update(cx, |state, cx| state.focus(window, cx));
        self._subscriptions = vec![
            cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.send_typed(window, cx);
                }
            }),
        ];
        self.typing = Some(field);
        cx.notify();
    }

    fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = &self.typing else { return };
        let words = field.read(cx).value().trim().to_string();
        if words.is_empty() {
            return;
        }
        field.update(cx, |state, cx| state.set_value("", window, cx));
        self.act(cx, |call, now| call.type_words(&words, now));
    }

    /// Type, as the tests type it.
    #[cfg(test)]
    pub fn type_words(&mut self, words: &str, cx: &mut Context<Self>) {
        self.act(cx, |call, now| call.type_words(words, now));
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }
        match keystroke.key.as_str() {
            "escape" => {
                if self
                    .typing
                    .as_ref()
                    .is_some_and(|field| field.focus_handle(cx).is_focused(window))
                {
                    self.toggle_typing(window, cx);
                } else {
                    self.end(cx);
                }
                cx.stop_propagation();
            }
            // Space talks over Nexus, only with the pane itself focused: in the box or on a button it is theirs.
            "space" if self.focus.is_focused(window) && self.call.state() == VoiceState::Speaking => {
                self.interrupt(cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

/// The composer's voice button (A18), before the send circle: quiet until hovered, as Nexus UI's `composer-voice`;
/// dimmed while a call is open. The Assistant's composer and a Code session's place it; each adds its own click.
pub fn button(id: &'static str, in_call: bool, palette: crate::palette::Palette) -> Stateful<Div> {
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .size(px(30.))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .when(in_call, |button| button.opacity(0.4))
        .when(!in_call, |button| {
            button.cursor_pointer().hover(|style| style.bg(palette.hover))
        })
        .tooltip(|window, cx| gpui_kit::component::tooltip::Tooltip::new("Talk to Nexus").build(window, cx))
        .child(Icon::new(Lucide::AudioLines).size(px(15.)).text_color(palette.muted))
}

/// One of Mute · Type · End at the foot (`.voice-pane-button`): a round disc with its icon and a hairline, its name
/// under it. End's disc is filled, the only filled button (A18). `on` shades the disc while it holds (muted, the box
/// open).
fn foot_button(
    id: &'static str,
    icon: Lucide,
    name: &'static str,
    filled: bool,
    on: bool,
    palette: crate::palette::Palette,
) -> Stateful<Div> {
    let disc = div()
        .debug_selector(move || format!("{id}-disc"))
        .size(px(DISC))
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .map(|disc| {
            if filled {
                disc.bg(palette.primary)
                    .group_hover(id, |style| style.opacity(0.9))
                    .child(Icon::new(icon).size(px(18.)).text_color(palette.primary_foreground))
            } else {
                disc.border_1()
                    .border_color(palette.border)
                    .when(on, |disc| disc.bg(palette.hover))
                    .group_hover(id, |style| style.bg(palette.hover))
                    .child(Icon::new(icon).size(px(18.)).text_color(palette.strong))
            }
        });
    v_flex()
        .id(id)
        .debug_selector(move || id.to_string())
        .group(id)
        .flex_none()
        .items_center()
        .gap(px(8.))
        .text_size(px(13.))
        .text_color(palette.muted)
        .cursor_pointer()
        .child(disc)
        .child(div().debug_selector(move || format!("{id}-name")).child(name))
}

/// Send, in the Type box: a small pill with a hairline (`.voice-type .voice-pane-button`).
fn send_pill(palette: crate::palette::Palette) -> Stateful<Div> {
    h_flex()
        .id("voice-type-send")
        .debug_selector(|| "voice-type-send".into())
        .flex_none()
        .h(px(36.))
        .px(px(16.))
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.strong)
        .cursor_pointer()
        .hover(|style| style.bg(palette.hover))
}

/// The fade over the top of Nexus's caption: the pane's ground to clear, one line tall, drawn only while older lines
/// are cut above (`.voice-caption-words`' mask). The words under it fade out instead of being cut through.
fn caption_fade(cut: bool, ground: Hsla) -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(SAID_LINE))
        .when(cut, |fade| {
            fade.debug_selector(|| "voice-caption-fade".into()).bg(linear_gradient(
                180.,
                linear_color_stop(ground, 0.),
                linear_color_stop(ground.opacity(0.), 1.),
            ))
        })
}

/// Whether Nexus's caption starts above its room: `text` is the caption's bounds, `room_top` the top of its room.
pub(crate) fn cut_above(text: Bounds<Pixels>, room_top: Pixels) -> bool {
    text.top() < room_top - px(0.5)
}

impl Render for VoicePane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = crate::pages::palette(cx);
        let state = self.call.state();
        let label = |text: &'static str| div().text_size(px(11.)).text_color(palette.faint).child(text);
        let link = |id: &'static str, text: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .text_color(palette.muted)
                .underline()
                .cursor_pointer()
                .hover(|style| style.text_color(palette.strong))
                .child(text)
        };
        let problem = self.call.problem.clone().map(|problem| {
            // The system refused the microphone: the way there, as dictation's note has it (`workspace/mic.rs`).
            let denied = problem == super::call::DENIED;
            h_flex()
                .id("voice-problem")
                .debug_selector(|| "voice-problem".into())
                .flex_wrap()
                .gap_x(px(8.))
                .gap_y(px(4.))
                .text_size(px(13.))
                .text_color(palette.faint)
                .child(problem)
                .when(denied, |line| {
                    line.child(
                        crate::setup::quiet::link("voice-open-privacy", "Open System Settings", palette)
                            .debug_selector(|| "voice-open-privacy".into())
                            .on_click(cx.listener(|this, _, _, cx| {
                                if !crate::microphones::open_privacy_settings() {
                                    this.call.problem = Some("Nexus couldn't open the system settings.".into());
                                }
                                cx.notify();
                            })),
                    )
                })
                .when(state == VoiceState::PoorConnection, |line| {
                    line.child(link("voice-switch-to-text", "Switch to text?").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.end(cx);
                            cx.emit(VoiceEvent::SwitchToText);
                        },
                    )))
                })
                .when(state == VoiceState::CantHear, |line| {
                    line.child(
                        link("voice-try-again", "Try again").on_click(cx.listener(|this, _, _, cx| this.retry(cx))),
                    )
                })
                .when(denied, |line| {
                    line.child(
                        link("voice-type-instead", "Type instead").on_click(cx.listener(|this, _, _, cx| {
                            this.end(cx);
                            cx.emit(VoiceEvent::SwitchToText);
                        })),
                    )
                })
        });
        let muted = self.call.muted();
        let ground = crate::frost::cover(&palette);
        let cut = self.said_cut.get();
        // The caption's layout says whether its top is cut; the next frame draws the fade (or drops it).
        let watch_cut = {
            let said_cut = self.said_cut.clone();
            let pane = cx.entity().downgrade();
            move |children: Vec<Bounds<Pixels>>, _: &mut Window, cx: &mut App| {
                let [said, room_top, ..] = children.as_slice() else {
                    return;
                };
                let now = cut_above(*said, room_top.top());
                if said_cut.replace(now) != now {
                    let pane = pane.clone();
                    cx.defer(move |cx| {
                        pane.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            }
        };
        let column = v_flex()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .max_w(px(COLUMN_MAX))
            .pt(px(12.))
            .px(px(24.))
            .pb(px(20.))
            .child(
                // The mode pill, as the web's: voice is on, and a click (or Esc) leaves it.
                h_flex()
                    .id("voice-head")
                    .debug_selector(|| "voice-head".into())
                    .flex_none()
                    .min_h(px(32.))
                    .justify_end()
                    .child(
                        h_flex()
                            .id("voice-mode")
                            .debug_selector(|| "voice-mode".into())
                            .h(px(28.))
                            .px(px(10.))
                            .gap(px(6.))
                            .rounded_full()
                            .bg(palette.hover)
                            .text_size(px(13.))
                            .text_color(palette.strong)
                            .cursor_pointer()
                            .hover(|style| style.bg(palette.selected))
                            .tooltip(|window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(
                                    "Leave voice and keep the conversation (Esc)",
                                )
                                .build(window, cx)
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.end(cx)))
                            .child(Icon::new(Lucide::Mic).size(px(14.)).text_color(palette.strong))
                            .child("Voice")
                            .child(div().text_size(px(12.)).text_color(palette.faint).child("esc")),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h(px(CENTER_MIN))
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .child(self.mark.clone())
                    .child(
                        div()
                            .id("voice-word")
                            .debug_selector(|| "voice-word".into())
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.strong)
                            .child(state.word()),
                    ),
            )
            .child(
                v_flex()
                    .id("voice-captions")
                    .debug_selector(|| "voice-captions".into())
                    .flex_basis(px(CAPTIONS_ROOM))
                    .flex_grow_0()
                    .flex_shrink(1.)
                    .min_h(px(0.))
                    .overflow_hidden()
                    .gap(px(10.))
                    .when(!self.call.heard.is_empty(), |captions| {
                        captions.child(
                            v_flex()
                                .id("voice-caption-you")
                                .debug_selector(|| "voice-caption-you".into())
                                .flex_none()
                                .child(label("You"))
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .line_height(relative(1.45))
                                        .text_color(palette.muted)
                                        .line_clamp(HEARD_LINES)
                                        .text_ellipsis()
                                        .child(self.call.heard.clone()),
                                ),
                        )
                    })
                    .when(!self.call.said.is_empty(), |captions| {
                        captions.child(
                            v_flex()
                                .id("voice-caption-nexus")
                                .debug_selector(|| "voice-caption-nexus".into())
                                .flex_shrink(1.)
                                .min_h(px(0.))
                                .child(label("Nexus"))
                                // Live captions: the newest lines, as the voice says them. The box is bottom-aligned and
                                // clips the older lines above, which fade out at its top; the whole answer is in the
                                // thread and the call's card.
                                .child(
                                    v_flex()
                                        .on_children_prepainted(watch_cut)
                                        .id("voice-caption-said-room")
                                        .debug_selector(|| "voice-caption-said-room".into())
                                        .relative()
                                        .flex_shrink(1.)
                                        .min_h(px(0.))
                                        .max_h(px(SAID_LINES * SAID_LINE))
                                        .overflow_hidden()
                                        .justify_end()
                                        .child(
                                            div()
                                                .id("voice-caption-said")
                                                .debug_selector(|| "voice-caption-said".into())
                                                .flex_none()
                                                .text_size(px(16.))
                                                .line_height(px(SAID_LINE))
                                                .text_color(palette.strong)
                                                .child(self.call.said.clone()),
                                        )
                                        .child(caption_fade(cut, ground)),
                                ),
                        )
                    })
                    .children(problem.map(|line| line.flex_none()))
                    .when(muted && self.call.problem.is_none(), |captions| {
                        captions.child(
                            div()
                                .flex_none()
                                .text_size(px(13.))
                                .text_color(palette.faint)
                                .child("Muted. Unmute to talk."),
                        )
                    })
                    .children(self.typing.clone().map(|field| {
                        h_flex()
                            .id("voice-type-box")
                            .flex_none()
                            .debug_selector(|| "voice-type-box".into())
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .h(px(36.))
                                    .px(px(12.))
                                    .flex()
                                    .items_center()
                                    .rounded_full()
                                    .bg(palette.raised)
                                    .border_1()
                                    .border_color(palette.border)
                                    .text_size(px(14.))
                                    .child(Input::new(&field).appearance(false)),
                            )
                            .child(
                                send_pill(palette)
                                    .on_click(cx.listener(|this, _, window, cx| this.send_typed(window, cx)))
                                    .child("Send"),
                            )
                    })),
            )
            .child(
                h_flex()
                    .id("voice-foot")
                    .debug_selector(|| "voice-foot".into())
                    .flex_none()
                    .pt(px(28.))
                    .items_start()
                    .justify_center()
                    .gap(px(FOOT_GAP))
                    .child(
                        foot_button(
                            "voice-mute",
                            if muted { Lucide::MicOff } else { Lucide::Mic },
                            if muted { "Unmute" } else { "Mute" },
                            false,
                            muted,
                            palette,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_mute(cx))),
                    )
                    .child(
                        foot_button(
                            "voice-type",
                            Lucide::Keyboard,
                            "Type",
                            false,
                            self.typing.is_some(),
                            palette,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_typing(window, cx))),
                    )
                    .child(
                        foot_button("voice-end", Lucide::X, "End", true, false, palette)
                            .on_click(cx.listener(|this, _, _, cx| this.end(cx))),
                    ),
            )
            .child(
                div()
                    .id("voice-hint")
                    .debug_selector(|| "voice-hint".into())
                    .flex_none()
                    .mt(px(14.))
                    .text_center()
                    .text_size(px(12.5))
                    .text_color(palette.faint)
                    .child(if muted {
                        "Muted · Unmute to talk"
                    } else {
                        "Open mic · Space talks over Nexus"
                    }),
            );
        v_flex()
            .id("voice-pane")
            .debug_selector(|| "voice-pane".into())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .size_full()
            .overflow_hidden()
            .items_center()
            .bg(ground)
            .text_color(palette.foreground)
            .child(column)
    }
}

#[cfg(test)]
#[path = "pane_tests.rs"]
mod tests;
