//! The Assistant's conversation in the browser: the person asks, and the answer comes word by word. The rules and the
//! drawing are Desktop's (`nexus-assistant`, `nexus-desktop-assistant`); this view holds one conversation and makes its
//! calls. `assistant_place.rs` puts it in the window.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_assistant::agent::{self as rules, Message};
use nexus_assistant::agent_cards::{self as cards, Decision, Intro};
use nexus_assistant::agent_compaction::MARKER_LABEL;
use nexus_assistant::decisions::Decisions;
use nexus_assistant::gather::{self, Reply};
use nexus_assistant::pane::{Asks, Call, Chunk, Compaction, Draft, Entry, Pane, Sent, placeholder};
use nexus_assistant::thread_layout::{self, Item};
use nexus_desktop_assistant::thread::{self, ROW_GAP, header, notice_error, quiet_ink, time_line};
use nexus_desktop_assistant::thread_brief::{self, BriefState, Briefed};
use nexus_desktop_assistant::thread_cards::{Decides, EditBoxes, first_open, starters};
use nexus_desktop_assistant::thread_composer::{ComposerBox, Composes};
use nexus_desktop_assistant::thread_links::{Links, StepLine, TurningArc, quick_replies};
use nexus_desktop_assistant::thread_message::{self, Key, Thread};
use nexus_desktop_assistant::thread_watch::{Watches, Watching};
use nexus_desktop_ui::buttons::{self, focusable};
use nexus_desktop_ui::motion::TypingDots;
use nexus_desktop_ui::palette::{self, Palette};
use nexus_desktop_ui::short_links::short_links;
use nexus_desktop_ui::tooltip::Tip as _;
use nexus_desktop_values::chat_width::STANDARD_PX;
use web_time::Instant;

use crate::app::narrow;
use crate::composer::{self, Stop};

/// While the service does not answer, a message not sent is tried again this often, as the page says.
const RESEND_EVERY: Duration = Duration::from_secs(15);
/// How near its end the thread still follows an answer.
const NEAR_END: f32 = 48.;

/// The conversation changed: another one is open, or a new one has its id now.
pub struct Moved;

impl EventEmitter<Moved> for AssistantPage {}

/// Which call an answer belongs to.
#[derive(Clone)]
enum Kind {
    Ask,
    Read,
    Intro,
    /// Its answer changes nothing.
    Seen,
    Compact,
    Decide(String),
    Edit(String),
}

pub struct AssistantPage {
    asks: Rc<dyn Asks>,
    name: SharedString,
    /// "Personal", or the organization's name.
    scope: SharedString,
    /// The person's first name and whether this is their own account, for the first open.
    person: (Option<String>, bool),
    pane: Pane,
    decisions: Decisions,
    edit_boxes: EditBoxes,
    /// What the thread shows, read when it changes.
    items: Vec<Item>,
    links: Links,
    arcs: HashMap<String, Entity<TurningArc>>,
    answers: HashMap<Key, Entity<TextViewState>>,
    /// The answer being written.
    draft: Option<Entity<TextViewState>>,
    step: Entity<StepLine>,
    typing: Entity<TypingDots>,
    composer: Entity<TextareaState>,
    /// The model's chip, the `@` and `/` menus and the chips they leave in the box.
    boxed: ComposerBox,
    /// Today's morning brief, above the thread.
    brief: BriefState,
    /// Where each watch that Nexus proposed stands.
    watches: Watches,
    scroll: ScrollHandle,
    asking: Option<Task<()>>,
    reading: Option<Task<()>>,
    /// The first open's read, its receipt, and Try again on a failed summary.
    side: Vec<Task<()>>,
    deciding: HashMap<String, Task<()>>,
    resend: Option<Task<()>>,
    _composer: [Subscription; 2],
}

impl AssistantPage {
    pub fn new(
        asks: Rc<dyn Asks>,
        scope: SharedString,
        person: (Option<String>, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mut pane, _) = Pane::new(None);
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(placeholder(&pane))
                .submit_on_enter(true)
                .auto_grow(1, 10)
        });
        let events = cx.subscribe_in(&composer, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.send(window, cx),
            InputEvent::Change => this.composer_changed(window, cx),
            _ => {}
        });
        // The menus' keys and the chips' Backspace come before the field's own.
        let this = cx.entity().downgrade();
        let window_id = window.window_handle().window_id();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle().window_id() != window_id || event.keystroke.modifiers.modified() {
                return;
            }
            let key = event.keystroke.key.as_str();
            let took = this.update(cx, |this, cx| {
                let focused = this.composer.read(cx).focus_handle(cx).is_focused(window);
                let took = focused && this.composer_wants(key, this.typed(cx).trim().is_empty());
                if took {
                    this.composer_key(key, window, cx);
                }
                took
            });
            if took.unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        let intro = pane.intro_call();
        let mut page = AssistantPage {
            asks,
            name: "Nexus".into(),
            scope,
            person,
            pane,
            decisions: Decisions::default(),
            edit_boxes: EditBoxes::default(),
            items: Vec::new(),
            links: Links::default(),
            arcs: HashMap::new(),
            answers: HashMap::new(),
            draft: None,
            step: cx.new(|_| StepLine::default()),
            typing: cx.new(|_| TypingDots),
            composer,
            boxed: ComposerBox::default(),
            brief: BriefState::default(),
            watches: Watches::default(),
            scroll: ScrollHandle::new(),
            asking: None,
            reading: None,
            side: Vec::new(),
            deciding: HashMap::new(),
            resend: None,
            _composer: [events, keys],
        };
        page.read_brief(window, cx);
        page.load_model(window, cx);
        if let Some(call) = intro {
            let task = page.run(call, Kind::Intro, window, cx);
            page.side.push(task);
        }
        page
    }

    /// Who this is, once Gateway has said.
    pub fn set_person(&mut self, scope: SharedString, person: (Option<String>, bool)) {
        self.scope = scope;
        self.person = person;
    }

    pub fn conversation(&self) -> Option<&str> {
        self.pane.conversation.as_deref()
    }

    pub fn busy(&self) -> bool {
        self.pane.busy()
    }

    /// Whether there is a conversation to leave for a new one.
    pub fn can_start_over(&self) -> bool {
        !self.pane.entries.is_empty() && !self.pane.busy()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.composer.update(cx, |composer, cx| composer.focus(window, cx));
    }

    /// Opens `conversation`, or a new one. While an answer is written the open one stays.
    pub fn open(&mut self, conversation: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane.busy() || self.pane.conversation.as_deref() == conversation {
            return;
        }
        let (pane, read) = Pane::new(conversation);
        self.pane = pane;
        self.answers.clear();
        self.draft = None;
        self.asking = None;
        self.decisions.clear();
        self.watches.clear();
        self.edit_boxes = EditBoxes::default();
        self.deciding.clear();
        self.resend = None;
        self.relayout(cx);
        self.reading = read.map(|call| self.run(call, Kind::Read, window, cx));
        cx.emit(Moved);
        cx.notify();
    }

    fn run(&self, call: Call, kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let nexus_assistant::pane::Stream { mut chunks, _stop } = self.asks.ask(call);
        cx.spawn_in(window, async move |this, cx| {
            // Held until the page drops this task: then the call stops.
            let _stop = _stop;
            while let Some(chunk) = chunks.next().await {
                let took = this.update_in(cx, |this, window, cx| this.take(&kind, chunk, window, cx));
                if took.is_err() {
                    break;
                }
            }
        })
    }

    fn take(&mut self, kind: &Kind, chunk: Chunk, window: &mut Window, cx: &mut Context<Self>) {
        match kind {
            Kind::Ask => self.ask_chunk(chunk, window, cx),
            Kind::Read => self.read_chunk(chunk, cx),
            Kind::Intro => {
                if let Some(seen) = self.pane.intro_chunk(chunk) {
                    let task = self.run(seen, Kind::Seen, window, cx);
                    self.side.push(task);
                }
            }
            Kind::Seen => return,
            Kind::Compact => {
                if self.pane.compact_chunk(chunk)
                    && let Some(id) = self.pane.conversation.clone()
                {
                    // The server's turns, with the summary's marker, in place of the ones on screen.
                    self.pane.conversation = None;
                    self.open(Some(&id), window, cx);
                }
            }
            Kind::Decide(card) => self.decisions.chunk(card, chunk),
            Kind::Edit(card) => {
                self.decisions.edit_chunk(card, chunk);
                if self.decisions.editing(card).is_none() {
                    self.edit_boxes.close(card);
                }
            }
        }
        cx.notify();
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        let Some((shown, wire)) = self.boxed.wire(&text) else {
            return;
        };
        if let Some(call) = self.pane.ask_with(&shown, wire, Instant::now()) {
            self.boxed.clear();
            self.composer.update(cx, |state, cx| state.set_value("", window, cx));
            self.start(call, window, cx);
        }
    }

    /// Sends a starter or a quick reply. What the person typed stays.
    fn send_line(&mut self, line: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(call) = self.pane.ask(line, Instant::now()) {
            self.start(call, window, cx);
        }
    }

    fn sends(&self, cx: &Context<Self>) -> impl Fn(&String, &mut Window, &mut App) + 'static {
        cx.listener(|this, line: &String, window, cx| this.send_line(line, window, cx))
    }

    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(call) = self.pane.retry(Instant::now()) {
            self.start(call, window, cx);
        }
    }

    fn start(&mut self, call: Call, window: &mut Window, cx: &mut Context<Self>) {
        self.resend = None;
        self.draft = Some(cx.new(|cx| TextViewState::markdown("", cx)));
        self.step.update(cx, |step, cx| step.set("Thinking", cx));
        self.asking = Some(self.run(call, Kind::Ask, window, cx));
        self.relayout(cx);
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.pane.stop() {
            self.asking = None;
            self.draft = None;
            cx.notify();
        }
    }

    fn compact_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(call) = self.pane.compact() {
            let task = self.run(call, Kind::Compact, window, cx);
            self.side.push(task);
            cx.notify();
        }
    }

    fn ask_chunk(&mut self, chunk: Chunk, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.pane.entries.len();
        let conversation = self.pane.conversation.clone();
        let follows = self.near_end();
        // A tab in the background says nothing yet: the effects are Desktop's notifications.
        self.pane.ask_chunk(chunk, Instant::now());
        if self.pane.entries.len() != entries {
            self.relayout(cx);
        }
        if self.pane.conversation != conversation {
            cx.emit(Moved);
        }
        if let Some(line) = self.pane.draft.as_ref().and_then(Draft::thinking_line) {
            let line = line.to_string();
            self.step.update(cx, |step, cx| step.set(&line, cx));
        }
        match (&self.pane.draft, &self.draft) {
            (Some(draft), Some(view)) => {
                let text = short_links(&draft.text);
                view.update(cx, |state, cx| state.set_text(&text, cx));
            }
            (None, _) => {
                self.draft = None;
                self.asking = None;
            }
            _ => {}
        }
        if self.pane.offline && self.pane.sent == Some(Sent::NotSent) && self.resend.is_none() {
            self.resend = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(RESEND_EVERY).await;
                this.update_in(cx, |this, window, cx| {
                    this.resend = None;
                    if this.pane.offline {
                        this.retry(window, cx);
                    }
                })
                .ok();
            }));
        }
        if follows {
            self.scroll.scroll_to_bottom();
        }
    }

    fn read_chunk(&mut self, chunk: Chunk, cx: &mut Context<Self>) {
        let before = self.pane.entries.len();
        let conversation = self.pane.conversation.clone();
        self.pane.read_chunk(chunk);
        if self.pane.entries.len() != before {
            self.answers.clear();
            self.relayout(cx);
            self.scroll.scroll_to_bottom();
        }
        if self.pane.conversation != conversation {
            cx.emit(Moved);
        }
    }

    /// Whether the thread shows its end, so it goes on following it.
    fn near_end(&self) -> bool {
        f32::from(self.scroll.max_offset().y + self.scroll.offset().y) < NEAR_END
    }

    fn relayout(&mut self, cx: &mut Context<Self>) {
        self.items = thread_layout::of(&self.pane);
        self.links = Links::of(&self.pane.entries);
        let turning = self.links.turning();
        self.arcs.retain(|key, _| turning.contains(key));
        for key in turning {
            self.arcs.entry(key).or_insert_with(|| cx.new(|_| TurningArc));
        }
    }

    /// The thread's words, for the accessibility copy: whether the person said them, and what.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub fn spoken(&self) -> Vec<(bool, String)> {
        let mut said = Vec::new();
        if let Some(brief) = &self.brief.shown {
            said.push((false, brief.head.clone()));
            said.extend(brief.lines.iter().map(|line| (false, line.clone())));
        }
        for entry in &self.pane.entries {
            match entry {
                Entry::User(text) => said.push((true, text.clone())),
                Entry::Agent(messages) => said.extend(
                    messages
                        .iter()
                        .map(|message| (false, words(self.decisions.resolve(message)))),
                ),
                Entry::Compaction => said.push((false, MARKER_LABEL.into())),
                Entry::Voice(_) => {}
            }
        }
        if let Some(intro) = self.pane.first_open() {
            said.push((false, self.headline(intro)));
        }
        said.retain(|(_, text)| !text.is_empty());
        said
    }

    /// What is wrong now, in a sentence.
    pub fn trouble(&self) -> Option<String> {
        if self.pane.offline {
            return Some(thread::OFFLINE.into());
        }
        let problem = self.pane.problem.as_ref()?;
        Some(format!("{}. {}", problem.title, problem.detail))
    }

    fn headline(&self, intro: &Intro) -> String {
        cards::intro_headline(intro, self.person.0.as_deref(), &self.name)
    }

    fn question(&self, text: String, sent: Option<Sent>, palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .w_full()
            .items_end()
            .gap(px(4.))
            .child(thread::person_bubble(text, palette))
            .children(sent.and_then(|sent| sent.line()).map(|line| {
                focusable(div().id("agent-retry"), palette)
                    .debug_selector(|| "agent-retry".into())
                    .text_size(px(11.5))
                    .text_color(quiet_ink(palette))
                    .cursor_pointer()
                    .hover(|style| style.text_color(palette.foreground))
                    .on_click(cx.listener(|this, _, window, cx| this.retry(window, cx)))
                    .child(line)
            }))
            .into_any_element()
    }

    fn reply(&mut self, ix: usize, messages: &[Message], palette: Palette, cx: &mut Context<Self>) -> AnyElement {
        let last = messages.len().saturating_sub(1);
        let carded = self.links.messages.get(&(ix, last)).is_some_and(|links| links.carded);
        let tail = messages.last().is_some_and(thread::is_bubble) && !carded;
        let newest = ix + 1 == self.pane.entries.len() && !self.pane.busy();
        let replies = self.links.replies.get(&ix).filter(|_| newest).cloned();
        let at = self.pane.times.get(ix).copied().flatten();
        let footer: Vec<String> = messages.iter().flat_map(rules::answer_footer).collect();
        let drawn: Vec<_> = messages
            .iter()
            .enumerate()
            .map(|(n, message)| thread_message::message(self, (ix, n), message, tail && n == last, palette, cx))
            .collect();
        let column = v_flex()
            .flex_1()
            .min_w(px(0.))
            .items_start()
            .gap(px(4.))
            .children(drawn)
            .children(replies.map(|replies| quick_replies(ix, &replies, palette, self.sends(cx))))
            .children(thread::reply_time(ix, at, footer.join(" · "), palette));
        thread::from_nexus(ix, false, column, palette).into_any_element()
    }

    /// What an empty conversation opens with: the first open once, and three starters every time.
    fn opening(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = |lines| starters(lines, self.pane.busy(), palette, self.sends(cx));
        if let Some(intro) = self.pane.first_open() {
            let reads = cards::intro_reads(intro, Some(&self.scope), self.person.1, &self.name);
            let starters = row(cards::starters_for(Some(intro)));
            return Some(first_open(self.headline(intro), reads, starters, palette).into_any_element());
        }
        let empty = self.pane.empty() && !self.pane.intro_pending();
        empty.then(|| {
            v_flex()
                .w_full()
                .items_center()
                .child(row(cards::starters_for(None)))
                .into_any_element()
        })
    }

    fn render_thread(&mut self, palette: Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let entries = self.pane.entries.clone();
        let last_question = entries.iter().rposition(|entry| matches!(entry, Entry::User(_)));
        let mut rows = Vec::new();
        for item in self.items.clone() {
            let ix = match item {
                Item::Separator(label) => {
                    rows.push(time_line(label, palette).into_any_element());
                    continue;
                }
                Item::Entry(ix) => ix,
            };
            rows.push(match entries.get(ix) {
                Some(Entry::User(text)) => {
                    let sent = self.pane.sent.filter(|_| last_question == Some(ix));
                    self.question(text.clone(), sent, palette, cx)
                }
                Some(Entry::Agent(messages)) => self.reply(ix, messages, palette, cx),
                Some(Entry::Compaction) => time_line(MARKER_LABEL.into(), palette).into_any_element(),
                // A voice call lands only in the app that made it.
                Some(Entry::Voice(_)) | None => continue,
            });
        }
        if let Some(draft) = &self.pane.draft {
            let bubble = thread_message::draft(draft, self.draft.as_ref(), &self.step, &self.typing, palette);
            let column = v_flex().flex_1().min_w(px(0.)).items_start().child(bubble);
            let thinking = draft.text.is_empty();
            rows.push(thread::from_nexus(entries.len(), thinking, column, palette).into_any_element());
        }
        if self.pane.compaction == Compaction::Failed {
            let row = h_flex()
                .w_full()
                .justify_center()
                .gap(px(8.))
                .text_size(px(12.))
                .text_color(quiet_ink(palette))
                .child(nexus_assistant::agent_compaction::FAILED)
                .child(
                    buttons::button("agent-compact", "Try again", palette)
                        .on_click(cx.listener(|this, _, window, cx| this.compact_again(window, cx))),
                );
            rows.push(row.into_any_element());
        }
        if self.pane.offline {
            rows.push(thread::offline_line(palette).into_any_element());
        } else if let Some(trouble) = self.trouble() {
            rows.push(notice_error(trouble, palette).into_any_element());
        }
        rows
    }

    fn render_composer(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.pane.busy();
        let ready = self.boxed.wire(&self.typed(cx)).is_some();
        let button = if busy {
            thread::stop_button(palette)
                .debug_selector(|| "agent-stop".into())
                .aria_label("Stop")
                .tip_icon("Stop")
                .on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
        } else {
            thread::send_button(ready, palette)
                .debug_selector(|| "agent-send".into())
                .on_click(cx.listener(|this, _, window, cx| this.send(window, cx)))
        };
        composer::keys().w_full().flex().justify_center().child(
            thread::composer_box(STANDARD_PX, palette)
                .debug_selector(|| "agent-composer".into())
                .children(self.composer_menu(palette, cx))
                .children(self.composer_chips(palette, cx))
                .child(
                    div()
                        .min_h(px(20.))
                        .text_size(px(14.5))
                        .line_height(relative(1.45))
                        .child(Textarea::new(&self.composer).appearance(false)),
                )
                .child(
                    h_flex()
                        .h(px(28.))
                        .children(self.model_chip(palette, cx))
                        .child(div().flex_1())
                        .child(focusable(button, palette)),
                ),
        )
    }
}

/// What a message says, without its card.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
fn words(message: &Message) -> String {
    match message {
        Message::Answer { text, .. } | Message::Notice { text, .. } | Message::Insight { text, .. } => text.clone(),
        Message::Refused { detail, .. } => detail.clone(),
        Message::PendingAction { write, .. } => write.summary.clone(),
        _ => String::new(),
    }
}

impl Decides for AssistantPage {
    fn decisions(&self) -> &Decisions {
        &self.decisions
    }

    fn decisions_mut(&mut self) -> &mut Decisions {
        &mut self.decisions
    }

    fn decide(&mut self, card: &str, decision: Decision, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(call) = self.decisions.start(card, decision) {
            let task = self.run(call, Kind::Decide(card.to_string()), window, cx);
            self.deciding.insert(card.to_string(), task);
            cx.notify();
        }
    }

    fn edit_boxes(&self) -> &EditBoxes {
        &self.edit_boxes
    }

    fn edit_boxes_mut(&mut self) -> &mut EditBoxes {
        &mut self.edit_boxes
    }

    fn save_edit(&mut self, card: &str, window: &mut Window, cx: &mut Context<Self>) {
        let values = self.edit_boxes.values(card, cx);
        if let Some(call) = self.decisions.save_edit(card, &values) {
            let task = self.run(call, Kind::Edit(card.to_string()), window, cx);
            self.deciding.insert(card.to_string(), task);
        }
        cx.notify();
    }
}

impl Composes for AssistantPage {
    fn boxed(&self) -> &ComposerBox {
        &self.boxed
    }

    fn boxed_mut(&mut self) -> &mut ComposerBox {
        &mut self.boxed
    }

    fn field(&self) -> &Entity<TextareaState> {
        &self.composer
    }

    fn org_name(&self) -> SharedString {
        self.scope.clone()
    }

    fn answer_of(
        &self,
        call: Call,
        window: &mut Window,
        cx: &mut Context<Self>,
        apply: impl FnOnce(&mut Self, Reply, &mut Window, &mut Context<Self>) + 'static,
    ) -> Task<()> {
        let nexus_assistant::pane::Stream { mut chunks, _stop } = self.asks.ask(call);
        cx.spawn_in(window, async move |this, cx| {
            let _stop = _stop;
            let reply = gather::whole(&mut chunks).await;
            this.update_in(cx, |this, window, cx| {
                apply(this, reply, window, cx);
                cx.notify();
            })
            .ok();
        })
    }
}

impl Thread for AssistantPage {
    fn name(&self) -> &SharedString {
        &self.name
    }

    fn links(&self) -> &Links {
        &self.links
    }

    fn arc(&self, key: &str) -> Option<&Entity<TurningArc>> {
        self.arcs.get(key)
    }

    fn answer_view(&mut self, key: Key, text: &str, cx: &mut Context<Self>) -> Entity<TextViewState> {
        self.answers
            .entry(key)
            .or_insert_with(|| thread_message::answer(text, cx))
            .clone()
    }

    /// The browser cannot fill Desktop's New session draft, so Desktop opens its own link.
    fn open_draft(&mut self, url: &str, _: &mut Window, cx: &mut Context<Self>) {
        cx.open_url(url);
    }

    fn own_notice(
        &mut self,
        key: Key,
        message: &Message,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.proposal(key, message, palette, cx)
    }
}

impl Briefed for AssistantPage {
    fn brief_state(&mut self) -> &mut BriefState {
        &mut self.brief
    }
}

impl Watching for AssistantPage {
    fn watches(&mut self) -> &mut Watches {
        &mut self.watches
    }
}

impl Render for AssistantPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = palette::current(cx);
        let gutter = px(if narrow(window) { 16. } else { 32. });
        let rows = self.render_thread(palette, cx);
        let loading = self.pane.loading;
        let thread = v_flex()
            .w_full()
            .max_w(px(STANDARD_PX))
            .gap(px(ROW_GAP))
            .pb(px(24.))
            // The contact card behind the header is Desktop's for now, so a press does nothing here.
            .child(header(
                self.name.clone(),
                self.scope.clone(),
                self.pane.busy(),
                palette,
                None,
            ))
            .when(loading, |thread| {
                thread.child(nexus_desktop_ui::chat_message::loading(palette))
            })
            .children(self.brief.shown.as_ref().map(|brief| thread_brief::row(brief, palette)))
            .children(self.opening(palette, cx).filter(|_| !loading))
            .children(rows);
        v_flex()
            .debug_selector(|| "assistant-page".into())
            .flex_1()
            .min_w(px(0.))
            .size_full()
            .on_action(cx.listener(|this, _: &Stop, _, cx| this.stop(cx)))
            .child(
                div()
                    .id("agent-thread")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(gutter)
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(thread),
            )
            .child(
                div()
                    .w_full()
                    .pt(px(12.))
                    .px(gutter)
                    .pb(px(20.))
                    .child(self.render_composer(palette, cx)),
            )
    }
}
