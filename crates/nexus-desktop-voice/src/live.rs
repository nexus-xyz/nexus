//! A live voice call: the entity that runs the call (`call.rs`) behind a composer. It draws nothing itself. The
//! composer it belongs to shows it: the state word in place of the placeholder, the mute toggle, the End call pill
//! with its dots, the hint, and the notices above the box (`composer_view.rs`). The thread is the transcript.
//!
//! It does each [`Command`] (the ears, the ask, the voice, the timers) and tells the call what came of it. It notifies
//! only when what the composer shows changed; the level goes to the dots, which draw their own frames (`dots.rs`).
//!
//! The answer is said as it streams: each sentence goes to the voice as soon as it is whole. The Assistant's ask streams
//! it here; a relayed turn's place feeds its answer as it grows ([`VoiceCall::relayed`]), through the same cut
//! (`stream.rs`), voice and echo filter. While Nexus speaks, the call looks at the voice each frame: the words it has
//! begun are revealed in the thread ([`VoiceCall::reveal`]), and the dots follow its loudness.
//!
//! In the Assistant each turn the person says lands in the thread as soon as it is final ([`VoiceEvent::Heard`]), and
//! each answer once its voice is done with it ([`VoiceEvent::Answered`]), so the words never run ahead of the voice.
//! Esc or End call leaves voice: the end-of-call card lands in the thread ([`VoiceEvent::Ended`]). While Nexus
//! speaks, Space talks over it ([`VoiceCall::key`]).

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui_kit::*;
use nexus_desktop_core::agent::{self as rules, Message};

use super::ask::{AskReading, Read};
use super::call::{Call, Command, Timer, VoiceReply, VoiceState};
use super::composer::{self, Notice, ShownWord, Word, WordHold};
use super::dots::CallDots;
use super::ears::{Heard, Hearing};
use super::latency::Latency;
use super::notes::{Notes, Reply};
use super::progress::Progress;
use super::speaker::Speaker;
use super::spoken::{VoiceSummary, summarize};
use super::stream::{Answer, AnswerStream};

/// How often the call looks how far the voice got, and whether it still speaks: each frame, at 30 fps.
const SPEAKING_POLL: Duration = Duration::from_millis(33);
/// Without word events the level pulses this often, slower than 3 Hz (`browser-voice.ts`'s `PULSE_MS`).
const PULSE: Duration = Duration::from_millis(350);
/// A voice may report silence for a moment after it starts: an end sooner than this is not trusted.
const SPEECH_GRACE: Duration = Duration::from_millis(300);

/// The ears and the agent the call uses: the signed-in account's gateway in the app (`AccountGateway`, in
/// `workspace/gateway_access.rs`), fakes in the tests.
pub trait Senses {
    /// Open the microphone and the speech service.
    fn hear(&self) -> Hearing;
    /// One call to the agent API.
    fn ask(&self, call: nexus_desktop_models::agent::Call) -> nexus_desktop_models::agent::Stream;
}

/// Who answers the call's turns: the Assistant's conversation, asked here, or a place's own agent (a Code session's,
/// a chat's, the side chat's), which the view that started the call relays to ([`VoiceEvent::Relay`]). `place` is
/// what the voice calls it.
#[derive(Clone, Debug, PartialEq)]
enum Target {
    Assistant { conversation: Option<String> },
    Relay { place: &'static str },
}

/// What the call tells the Assistant, or the place it relays to.
#[derive(Clone, Debug, PartialEq)]
pub enum VoiceEvent {
    /// The call asked in this conversation, or started it.
    Kept(String),
    /// The Assistant: a turn the person said or typed is final, and asked. It lands in the thread as their message.
    Heard { words: String, spoken: bool },
    /// The Assistant: an answer's messages, once the voice is done with it (said, talked over, or the call ended).
    Answered(Vec<Message>),
    /// A relayed call: send `words` to the place's agent as the person's message, feed its answer to `turn` with
    /// [`VoiceCall::relayed`] as it streams, or end the turn with [`VoiceCall::answered`] when it never went out.
    Relay { turn: u64, words: String },
    /// The call ended and nothing is still coming: its card, if anything was said. `used_up`: the voice minutes ran
    /// out, which ended it.
    Ended {
        summary: Option<VoiceSummary>,
        used_up: bool,
    },
    /// Switch to text: the call ends and the caret goes to the composer.
    SwitchToText,
    /// A relayed call answered the card `request_id` waits on, in `turn`'s place ("Answer cards by voice"). The place
    /// sends it as a click on the card would, only while that card still waits.
    Card {
        turn: u64,
        request_id: String,
        answer: super::cards::CardAnswer,
    },
}

/// What the composer shows of the call, to tell whether it must redraw.
#[derive(Clone, PartialEq)]
struct Shown {
    word: Word,
    previous: Option<Word>,
    state: VoiceState,
    muted: bool,
    problem: Option<String>,
    said: String,
}

/// What Nexus's answer shows in the thread while its voice says it: the words begun, and when each began.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reveal {
    pub text: String,
    /// When each word of `text` began, on this computer's clock: a word fades in from then.
    pub began: Vec<Instant>,
}

pub struct VoiceCall {
    call: Call,
    senses: Rc<dyn Senses>,
    speaker: Box<dyn Speaker>,
    dots: Entity<CallDots>,
    level: Rc<Cell<f32>>,
    target: Target,
    /// The state word, held a moment so quick flips never flicker.
    word: WordHold,
    /// When the word on screen last changed, on the frame clock, and how many changes came before.
    word_changed: (Instant, u64),
    /// The answer's words begun, for the thread.
    reveal: Reveal,
    /// The Assistant's answers, until their voice is done with them: turn and messages.
    unlanded: Vec<(u64, Vec<Message>)>,
    /// The voice minutes ran out: the call ended for it.
    used_up: bool,
    /// The last change came from the keyboard (⇧⌘V, Esc): the composer switches without motion.
    keyed: bool,
    /// The executor's clock and the wall clock when the call started: the call's times are epoch ms.
    origin: (Instant, i64),
    landed: bool,
    /// The last ask's turn and its waits, for the debug log.
    latency: Option<(u64, Latency)>,
    /// The words the voice had begun at the last look.
    words: Option<usize>,
    /// The relayed turn whose answer streams, and its cut.
    relaying: Option<(u64, AnswerStream)>,
    /// What a relayed call says besides the answers: the rest of a brief, the agent's step, progress notes.
    notes: Notes,
    /// The session's steps, read from its transcript ([`VoiceCall::session_moved`]).
    progress: Progress,
    _hearing: Option<Task<()>>,
    /// The asks in flight, by turn: one the person talked over still lands its answer in the thread.
    _asking: Vec<(u64, Task<()>)>,
    _speaking: Option<Task<()>>,
    _yield: Option<Task<()>>,
    _retry: Option<Task<()>>,
    _word: Option<Task<()>>,
}

impl EventEmitter<VoiceEvent> for VoiceCall {}

impl VoiceCall {
    /// Start a call in the Assistant's `conversation`. The microphone is asked for now, and only now.
    pub fn new(
        senses: Rc<dyn Senses>,
        speaker: Box<dyn Speaker>,
        conversation: Option<String>,
        cx: &mut Context<Self>,
    ) -> VoiceCall {
        Self::open(senses, speaker, Target::Assistant { conversation }, cx)
    }

    /// Start a call for a place with its own agent, which the voice calls `place` ("session", "chat", "side chat"):
    /// each turn goes out as [`VoiceEvent::Relay`], not to the agent API.
    pub fn for_place(
        senses: Rc<dyn Senses>,
        speaker: Box<dyn Speaker>,
        place: &'static str,
        cx: &mut Context<Self>,
    ) -> VoiceCall {
        Self::open(senses, speaker, Target::Relay { place }, cx)
    }

    fn open(senses: Rc<dyn Senses>, speaker: Box<dyn Speaker>, target: Target, cx: &mut Context<Self>) -> VoiceCall {
        let level = Rc::new(Cell::new(0.));
        let dots = cx.new(|_| CallDots::new(level.clone()));
        let wall = chrono::Utc::now().timestamp_millis();
        let call = match target {
            Target::Assistant { .. } => Call::new(wall),
            Target::Relay { .. } => Call::relayed(wall),
        };
        let mut live = VoiceCall {
            word: WordHold::new(composer::word(call.state(), false, false), wall),
            word_changed: (Instant::now(), 0),
            call,
            senses,
            speaker,
            dots,
            level,
            target,
            reveal: Reveal::default(),
            unlanded: Vec::new(),
            used_up: false,
            keyed: false,
            origin: (cx.background_executor().now(), wall),
            landed: false,
            latency: None,
            words: None,
            relaying: None,
            notes: Notes::default(),
            progress: Progress::default(),
            _hearing: None,
            _asking: Vec::new(),
            _speaking: None,
            _yield: None,
            _retry: None,
            _word: None,
        };
        super::in_composer::set_used_up(false);
        live.act(cx, |call, _| call.start());
        live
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

    pub fn state(&self) -> VoiceState {
        self.call.state()
    }

    pub fn muted(&self) -> bool {
        self.call.muted()
    }

    /// The call is over: the composer no longer shows it, though an answer still coming may land.
    pub fn ended(&self) -> bool {
        self.call.ended()
    }

    /// The last turn was typed, not spoken.
    pub fn typed(&self) -> bool {
        self.call.typed()
    }

    /// The state word on screen, as the composer draws it.
    pub fn word(&self) -> ShownWord {
        ShownWord {
            word: self.word.shown(),
            previous: self.word.previous(),
            changed: self.word_changed.0,
            epoch: self.word_changed.1,
        }
    }

    /// The End call pill's dots.
    pub fn dots(&self) -> Entity<CallDots> {
        self.dots.clone()
    }

    /// The notice above the composer, if the call has one.
    pub fn notice(&self) -> Option<Notice> {
        composer::notice(self.call.state(), self.call.problem.as_deref())
    }

    /// Whether the hint shows under the composer.
    pub fn hint(&self) -> bool {
        composer::hint(self.call.state())
    }

    /// The last change came from the keyboard: the composer switches at once.
    pub fn keyed(&self) -> bool {
        self.keyed
    }

    /// The call was started from the keyboard (⇧⌘V).
    pub fn mark_keyed(&mut self) {
        self.keyed = true;
        super::in_composer::mark_keyed();
    }

    /// The Assistant's answer under way, as the thread shows it: None when no answer waits to land.
    pub fn reveal(&self) -> Option<&Reveal> {
        let waiting = matches!(self.target, Target::Assistant { .. })
            && !self.call.ended()
            && matches!(self.call.state(), VoiceState::Thinking | VoiceState::Speaking);
        waiting.then_some(&self.reveal)
    }

    fn working(&self) -> bool {
        self.notes.has_steps() && self.call.working_turn().is_some()
    }

    fn shown(&self) -> Shown {
        Shown {
            word: self.word.shown(),
            previous: self.word.previous(),
            state: self.call.state(),
            muted: self.call.muted(),
            problem: self.call.problem.clone(),
            said: self.call.caption().0.to_string(),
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
        if before.state == VoiceState::Speaking || state == VoiceState::Speaking {
            self.notes.voiced(now);
        }
        let muted = self.call.muted();
        self.dots.update(cx, |dots, cx| dots.set(state, muted, cx));
        self.follow_word(cx);
        self.follow_reveal();
        self.land_answers(cx);
        if self.shown() != before {
            cx.notify();
        }
        if !self.landed
            && let Some(record) = self.call.record()
        {
            self.landed = true;
            cx.emit(VoiceEvent::Ended {
                summary: summarize(&record),
                used_up: self.used_up,
            });
        }
    }

    /// Offer the call's state word now: shown at once, or after the word on screen has held long enough. A change
    /// made from the keyboard (Space) shows at once.
    fn follow_word(&mut self, cx: &mut Context<Self>) {
        let want = composer::word(self.call.state(), self.call.muted(), self.working());
        let before = self.word.shown();
        let now = self.now(cx);
        let wait = if super::in_composer::keyed() {
            self.word.force(want, now);
            None
        } else {
            self.word.offer(want, now)
        };
        match wait {
            Some(wait) => {
                self._word = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(wait as u64)).await;
                    this.update(cx, |live, cx| {
                        live.follow_word(cx);
                        cx.notify();
                    })
                    .ok();
                }));
            }
            None => {
                self._word = None;
                if self.word.shown() != before {
                    self.word_changed = (Instant::now(), self.word_changed.1 + 1);
                }
            }
        }
    }

    /// Keep each word of the answer begun with the time it began.
    fn follow_reveal(&mut self) {
        let said = self.call.caption().0;
        if !said.starts_with(self.reveal.text.as_str()) || said.is_empty() {
            self.reveal = Reveal::default();
        }
        let words = super::reveal::word_count(said);
        let now = Instant::now();
        self.reveal.began.truncate(words);
        while self.reveal.began.len() < words {
            self.reveal.began.push(now);
        }
        self.reveal.text = said.to_string();
    }

    /// Land the Assistant's answers whose voice is done: its turn is no longer said or waited on.
    fn land_answers(&mut self, cx: &mut Context<Self>) {
        let speaking = matches!(self.call.state(), VoiceState::Speaking | VoiceState::Thinking) && !self.call.ended();
        let current = self.call.current_turn();
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.unlanded)
            .into_iter()
            .partition(|(turn, _)| !speaking || *turn != current);
        self.unlanded = later;
        for (_, messages) in now {
            cx.emit(VoiceEvent::Answered(messages));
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
                        if this.update(cx, |live, cx| live.heard(opening, heard, cx)).is_err() {
                            break;
                        }
                    }
                }));
            }
            Command::Close => self._hearing = None,
            Command::Ask { turn, words } => {
                let conversation = match &self.target {
                    Target::Assistant { conversation } => conversation.clone(),
                    Target::Relay { place } => {
                        // "Say more" or "status": the call answers it, and the agent never hears it.
                        let now = self.now(cx);
                        if let Reply::Say(lines) = self.notes.asked(&words, now) {
                            return self.call.answer_here(turn, &lines, now);
                        }
                        self.relaying = Some((turn, AnswerStream::brief(place)));
                        self.latency = Some((turn, Latency::asked(Instant::now())));
                        return cx.emit(VoiceEvent::Relay { turn, words });
                    }
                };
                cx.emit(VoiceEvent::Heard {
                    words: words.clone(),
                    spoken: !self.call.typed(),
                });
                let body = rules::voice_ask_body(&words, conversation.as_deref());
                let nexus_desktop_models::agent::Stream { mut chunks, _stop } =
                    self.senses.ask(nexus_desktop_models::agent::Call::Ask { body });
                self.latency = Some((turn, Latency::asked(Instant::now())));
                let task = cx.spawn(async move |this, cx| {
                    let _stop = _stop;
                    let mut reading = AskReading::default();
                    while let Some(chunk) = chunks.next().await {
                        let last = matches!(
                            chunk,
                            nexus_desktop_models::agent::Chunk::End | nexus_desktop_models::agent::Chunk::Broken
                        );
                        let read = reading.chunk(chunk);
                        if this.update(cx, |live, cx| live.read(turn, read, cx)).is_err() {
                            return;
                        }
                        if last {
                            break;
                        }
                    }
                    let reply = reading.finish();
                    if let Err(error) = this.update(cx, |live, cx| live.answered(turn, reply, cx)) {
                        eprintln!("nexus-desktop-gpui: voice: the answer came after the call closed: {error}");
                    }
                });
                let call = &self.call;
                self._asking.retain(|(asked, _)| call.waits_for(*asked));
                self._asking.push((turn, task));
            }
            Command::Speak { turn, text } => {
                self.words = None;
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
                        let go = this.update(cx, |live, cx| {
                            let speaking = live.speaker.speaking() || now.duration_since(started) < SPEECH_GRACE;
                            let pulse = live.follow_voice(turn, cx);
                            if live.speaker.used_up() {
                                live.used_up = true;
                                super::in_composer::set_used_up(true);
                                live.end(cx);
                                return false;
                            }
                            if !speaking {
                                live.act(cx, |call, now| call.spoken(turn, now));
                                return false;
                            }
                            // A voice with no meter and no words pulses the level on its own.
                            if pulse && now.duration_since(pulsed) >= PULSE {
                                pulsed = now;
                                live.act(cx, |call, _| call.word(turn));
                            }
                            true
                        });
                        if !go.unwrap_or(false) {
                            break;
                        }
                    }
                }));
            }
            Command::More { text, .. } => self.speaker.more(&text),
            Command::Finish { .. } => self.speaker.close(),
            Command::Hush => {
                self.speaker.stop();
                self._speaking = None;
            }
            Command::Card {
                turn,
                request_id,
                answer,
            } => cx.emit(VoiceEvent::Card {
                turn,
                request_id,
                answer,
            }),
            Command::Later { timer, ms } => {
                let task = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(ms)).await;
                    this.update(cx, |live, cx| live.act(cx, |call, now| call.fired(timer, now)))
                        .ok();
                });
                match timer {
                    Timer::Yield(_) => self._yield = Some(task),
                    Timer::Retry(_) => self._retry = Some(task),
                }
            }
        }
    }

    /// The debug log's waits: `turn`'s answer gave text, and maybe whole sentences.
    fn note_latency(&mut self, turn: u64, text: bool, sentences: bool) {
        if let Some((asked, latency)) = self.latency.as_mut()
            && *asked == turn
        {
            let now = Instant::now();
            if text {
                latency.text(now);
            }
            if sentences {
                latency.sentence(now);
            }
        }
    }

    /// What one chunk of `turn`'s answer gave: its conversation, and the sentences the voice says now.
    fn read(&mut self, turn: u64, read: Read, cx: &mut Context<Self>) {
        self.note_latency(turn, read.text, !read.sentences.is_empty());
        if let Some(conversation) = read.kept {
            self.keep(conversation, cx);
        }
        if !read.sentences.is_empty() {
            self.act(cx, |call, _| {
                for sentence in &read.sentences {
                    call.streamed(turn, sentence);
                }
            });
        }
    }

    /// Follow the voice of `turn` for one frame: the words it began go to the thread, its loudness to the dots.
    /// Whether it gives neither, so the level must pulse on its own.
    fn follow_voice(&mut self, turn: u64, cx: &mut Context<Self>) -> bool {
        let progress = self.speaker.progress();
        if let Some((asked, latency)) = self.latency.as_mut()
            && *asked == turn
        {
            latency.voice(progress.first_bytes, progress.first_sound);
            if let Some(line) = latency.take_line() {
                log::debug!("{line}");
            }
        }
        if let Some(loudness) = progress.loudness {
            self.level.set(loudness);
        }
        if let Some(words) = progress.words
            && self.words != Some(words)
        {
            let pulse = progress.loudness.is_none() && self.words.is_some_and(|before| words > before);
            self.words = Some(words);
            self.act(cx, |call, _| {
                call.progress(turn, words);
                // The system voice has no meter: each word it starts pulses the dots.
                if pulse {
                    call.word(turn);
                }
            });
        }
        progress.words.is_none() && progress.loudness.is_none()
    }

    fn heard(&mut self, opening: u64, heard: Heard, cx: &mut Context<Self>) {
        match &heard {
            Heard::Words(words) => self.notes.heard(!words.trim().is_empty()),
            Heard::Turn(said) => {
                self.notes.heard(false);
                if !self.call.muted() && (self.aside_beside_card(said, cx) || self.status_now(said, cx)) {
                    return;
                }
                // "Read the rest" shares words with the closing line just said: it is the person's, not its echo.
                if !self.call.muted() && self.notes.offers_more(said) {
                    let said = said.clone();
                    return self.act(cx, |call, now| call.type_words(&said, now));
                }
            }
            Heard::Opened | Heard::Failed(_) | Heard::Level(_) | Heard::Lost => {}
        }
        self.act(cx, |call, now| match heard {
            Heard::Opened => call.ears_opened(opening, now),
            Heard::Failed(problem) => call.ears_failed(opening, problem),
            Heard::Words(words) => call.heard_words(&words, now),
            Heard::Turn(said) => call.heard_turn(&said, now),
            Heard::Level(value) => call.heard_level(value, now),
            Heard::Lost => call.heard_lost(),
        });
    }

    /// The answer to `turn`: the agent API's, or, for a relayed turn, why it ends without its place's answer (it was
    /// not sent, or is no longer followed). A late or stale one changes nothing.
    pub fn answered(&mut self, turn: u64, reply: VoiceReply, cx: &mut Context<Self>) {
        if matches!(self.target, Target::Assistant { .. }) {
            if let VoiceReply::Said { messages, .. } = &reply
                && self.call.waits_for(turn)
            {
                self.unlanded.push((turn, messages.clone()));
            }
            return self.act(cx, |call, now| call.answered(turn, reply, now));
        }
        self.relaying.take_if(|(relayed, _)| *relayed == turn);
        self.act(cx, |call, now| call.relay_ended(turn, reply, now));
    }

    /// What `turn`'s place shows of its answer now, as it streams: its prose is said sentence by sentence within the
    /// brief's budget, a pause lets the call think, a card is said once, and the end says the last line.
    pub fn relayed(&mut self, turn: u64, answer: Answer, cx: &mut Context<Self>) {
        let Some((_, stream)) = self.relaying.as_mut().filter(|(relayed, _)| *relayed == turn) else {
            return;
        };
        let said = stream.read(answer);
        if said.end.is_some() {
            self.notes.brief_ended(stream.take_rest());
            self.relaying = None;
        }
        self.note_latency(turn, said.text, !said.sentences.is_empty());
        self.act(cx, |call, now| {
            for sentence in &said.sentences {
                call.streamed(turn, sentence);
            }
            // With "Answer cards by voice" on, the card is read back and answered; off, its line is said once.
            if call.answers_cards() {
                call.card(turn, said.card.as_ref());
            } else if let Some(line) = &said.waiting {
                call.waits(turn, line);
            }
            if said.paused {
                call.paused(turn);
            }
            if let Some(reply) = said.end {
                call.relay_ended(turn, reply, now);
            }
        });
    }

    /// A Code session's transcript moved: its step is ready for "status", and a milestone may be said as a note.
    pub fn session_moved(&mut self, blocks: &[nexus_desktop_models::code_blocks::Block], cx: &mut Context<Self>) {
        let reading = self.progress.read(blocks);
        self.notes.read(reading);
        let now = self.now(cx);
        let working = self.call.working_turn();
        if let Some(note) = self.notes.due(working.is_some(), now)
            && let Some(turn) = working
        {
            self.act(cx, |call, _| {
                call.note(turn, &note);
            });
        } else {
            // The place now has steps: the state word may read as work.
            self.act(cx, |_, _| {});
        }
    }

    /// Spoken progress notes on or off (Settings › App). Off when the call starts.
    pub fn speak_progress_notes(&mut self, on: bool) {
        self.notes.set_auto(on);
    }

    /// Words that ask for the agent's step while it works on the call's turn: said now, and the agent is not
    /// disturbed. Whether they were.
    fn status_now(&mut self, words: &str, cx: &mut Context<Self>) -> bool {
        let Some(turn) = self.call.working_turn() else {
            return false;
        };
        let Some(line) = self.notes.during_work(words) else {
            return false;
        };
        self.act(cx, |call, _| {
            call.note(turn, &line);
        });
        true
    }

    /// "Status" or "say more" while a card waits on its spoken answer: said beside the card, never taken as its
    /// answer. Whether they were.
    fn aside_beside_card(&mut self, words: &str, cx: &mut Context<Self>) -> bool {
        if !self.call.card_waits() {
            return false;
        }
        let Some(lines) = self.notes.beside_card(words) else {
            return false;
        };
        self.act(cx, |call, _| {
            call.beside_card(&lines);
        });
        true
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

    /// "Answer cards by voice": the call reads cards back and takes their answers.
    pub fn set_answers_cards(&mut self, on: bool) {
        self.call.set_answers_cards(on);
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        self.keyed = false;
        self.act(cx, |call, now| call.toggle_mute(now));
    }

    /// Talk over Nexus (Space).
    pub fn interrupt(&mut self, cx: &mut Context<Self>) {
        self.act(cx, |call, _| call.interrupt());
    }

    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.act(cx, |call, _| call.retry());
    }

    /// Leave voice (Esc or End call). What was said lands in the thread once an answer still coming has landed.
    pub fn end(&mut self, cx: &mut Context<Self>) {
        self.act(cx, |call, now| call.end(now));
        cx.notify();
    }

    /// "Switch to text": the call ends and the caret goes to the composer.
    pub fn switch_to_text(&mut self, cx: &mut Context<Self>) {
        self.end(cx);
        cx.emit(VoiceEvent::SwitchToText);
    }

    /// Words the person typed in the composer during the call, sent with Enter: asked as a turn of the same
    /// conversation.
    pub fn type_words(&mut self, words: &str, cx: &mut Context<Self>) {
        let words = words.trim();
        if words.is_empty() || self.status_now(words, cx) {
            return;
        }
        self.act(cx, |call, now| call.type_words(words, now));
    }

    /// A key in the composer during the call: Esc ends it; Space talks over Nexus while it speaks and the box is
    /// empty. Whether the call took the key.
    pub fn key(&mut self, keystroke: &Keystroke, box_empty: bool, cx: &mut Context<Self>) -> bool {
        if keystroke.modifiers.modified() {
            return false;
        }
        match keystroke.key.as_str() {
            "escape" => {
                self.mark_keyed();
                self.end(cx);
                true
            }
            "space" if box_empty && self.call.state() == VoiceState::Speaking => {
                self.mark_keyed();
                self.interrupt(cx);
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
