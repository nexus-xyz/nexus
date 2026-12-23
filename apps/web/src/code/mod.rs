//! An open Code session, as Desktop's session page: its transcript with the same rows (`rows.rs`,
//! `nexus_desktop_transcript::transcript`), and under it what the agent asks, or the composer (`cards.rs`, `asks.rs`).
//!
//! It follows the session's [`Conversation`], which owns the connection, the messages on their way and the text that
//! streams. Beside it, once the person opens the side pane, are the session's changes, its files and a shell
//! (`changes.rs`, `files.rs`, `terminal.rs`). README.md lists what of Desktop's side pane is not here.

mod asks;
mod cards;
mod changes;
mod files;
mod log;
mod rewind;
mod rows;
mod terminal;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::text::TextViewState;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_transcript::code_blocks::Block;
use nexus_desktop_transcript::read::now_ms;
use nexus_desktop_transcript::rewind_card::Rewinding;
use nexus_desktop_transcript::transcript::{RowState, TranscriptList};
use nexus_desktop_ui::short_links::short_links;
use nexus_protocol::hello::Feature;
use nexus_protocol::rows::{SessionRow, SessionState};
use nexus_protocol::wire::Seq;
use nexus_session_types::event::SessionAgent;
use nexus_view_models::millis;
use web_time::Instant;

use crate::conversation::{Conversation, State, Waiting};
use crate::lines::{Kind, Line};
use crate::transcript::Move;
use asks::Dock;
pub use changes::Changes;
pub use files::Files;
use log::{Asks, Log};
pub use terminal::{Terminal, bind_keys};

/// What the session asks of the app around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// Open another session of the list.
    Open(String),
    /// Open this one again: it did not load.
    TryAgain,
}

/// A tab of the side pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Changes,
    Files,
    Terminal,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Changes, Tab::Files, Tab::Terminal];

    /// What the server must offer for the tab.
    pub fn needs(self) -> Feature {
        match self {
            Tab::Changes | Tab::Files => Feature::Workspace,
            Tab::Terminal => Feature::Terminals,
        }
    }

    /// Desktop's names and icons.
    pub fn label(self) -> &'static str {
        match self {
            Tab::Changes => "Changes",
            Tab::Files => "Files",
            Tab::Terminal => "Terminal",
        }
    }

    pub fn icon(self) -> Lucide {
        match self {
            Tab::Changes => Lucide::FileDiff,
            Tab::Files => Lucide::Files,
            Tab::Terminal => Lucide::SquareTerminal,
        }
    }
}

/// The tab that shows.
pub enum Side {
    Changes(Entity<Changes>),
    Files(Entity<Files>),
    Terminal(Entity<Terminal>),
}

impl Side {
    pub fn tab(&self) -> Tab {
        match self {
            Side::Changes(_) => Tab::Changes,
            Side::Files(_) => Tab::Files,
            Side::Terminal(_) => Tab::Terminal,
        }
    }

    pub fn element(&self) -> AnyElement {
        match self {
            Side::Changes(changes) => changes.clone().into_any_element(),
            Side::Files(files) => files.clone().into_any_element(),
            Side::Terminal(terminal) => terminal.clone().into_any_element(),
        }
    }
}

/// An answer's text view, and the Markdown it was made from.
type Text = (String, Entity<TextViewState>);

pub struct CodeSession {
    chat: Entity<Conversation>,
    /// The last event `log` was read from.
    read: Option<Seq>,
    log: Log,
    rows: RowState,
    list: TranscriptList,
    /// The answers' text views, by their event, made as they come near the screen.
    texts: HashMap<i64, Text>,
    /// The answer as it streams.
    streamed: Option<Text>,
    /// The turn that runs, and when it started. No turn: a message is on its way.
    clock: Option<(Option<String>, Instant)>,
    /// Where the blocks of the turn that runs begin.
    runs_from: Option<usize>,
    agent: SessionAgent,
    /// Its machine is on its way.
    starting: bool,
    /// It takes no message any more.
    ended: bool,
    /// The message that Rewind asks about.
    rewinding: Option<Rewinding>,
    /// The sessions of the list, which a linked session's message can open.
    listed: HashSet<String>,
    /// What is wrong, and whether Try again opens the session again.
    trouble: Option<SharedString>,
    again: bool,
    /// How many fallback fonts the answers were shaped with (`fonts::loaded`).
    fonts: usize,
    asks: Asks,
    dock: Dock,
    /// The side pane's tab that shows, while the pane is open. Another tab follows nothing.
    side: Option<Side>,
    /// The transcript's focus: a press between its rows takes the keys off the composer.
    pub focus: FocusHandle,
    lines: Vec<Line>,
    /// The last thing to answer is gone: the composer takes the keys again.
    wants_caret: bool,
    _changes: Subscription,
}

impl EventEmitter<Asked> for CodeSession {}

impl CodeSession {
    pub fn new(chat: Entity<Conversation>, cx: &mut Context<Self>) -> CodeSession {
        let mut this = CodeSession {
            _changes: cx.observe(&chat, |this, _, cx| this.follow(cx)),
            chat,
            read: None,
            log: Log::default(),
            rows: RowState::default(),
            list: TranscriptList::default(),
            texts: HashMap::new(),
            streamed: None,
            clock: None,
            runs_from: None,
            agent: SessionAgent::Claude,
            starting: false,
            ended: false,
            rewinding: None,
            listed: HashSet::new(),
            trouble: None,
            again: false,
            fonts: 0,
            asks: Asks::default(),
            dock: Dock::new(cx),
            side: None,
            focus: cx.focus_handle(),
            lines: Vec::new(),
            wants_caret: false,
        };
        this.follow(cx);
        this
    }

    /// What the session list says of it.
    pub fn listed_as(
        &mut self,
        row: Option<&SessionRow>,
        listed: impl Iterator<Item = String>,
        cx: &mut Context<Self>,
    ) {
        self.listed = listed.collect();
        let Some(row) = row else { return };
        self.starting = row.state == SessionState::Starting;
        self.ended = has_ended(row);
        if let Some(agent) = row.agent.as_deref().and_then(SessionAgent::parse)
            && agent != self.agent
        {
            self.agent = agent;
            self.read = None;
            self.follow(cx);
        }
    }

    /// Opens the side pane at `tab`, or closes it. Closed, it follows nothing.
    pub fn show_side(&mut self, tab: Option<Tab>, cx: &mut Context<Self>) {
        if tab == self.side.as_ref().map(Side::tab) {
            return;
        }
        let place = self.chat.read(cx).client(cx);
        self.side = tab.zip(place).map(|(tab, (client, session))| match tab {
            Tab::Changes => Side::Changes(cx.new(|cx| Changes::new(client, session, cx))),
            Tab::Files => Side::Files(cx.new(|cx| Files::new(client, session, cx))),
            Tab::Terminal => Side::Terminal(cx.new(|cx| Terminal::new(client, session, cx))),
        });
    }

    /// What the side pane shows. None: it is closed.
    pub fn side(&self) -> Option<&Side> {
        self.side.as_ref()
    }

    /// What to say at the transcript's foot, and whether Try again helps.
    pub fn say(&mut self, trouble: Option<SharedString>, again: bool) {
        self.trouble = trouble;
        self.again = again;
    }

    /// The conversation changed: reads what is new in it.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.read(cx);
        let Some(store) = chat.store(cx) else { return };
        let mut worked = false;
        if self.read != Some(store.after()) {
            worked = self.read.is_some_and(|seq| Log::worked(store.events(), seq));
            self.read = Some(store.after());
            self.log = Log::read(store.events(), Some(self.agent));
            self.lines = self.log.lines();
        }
        let asks = Asks::of(&self.log.blocks, store.prompts());
        let turn = store.current_turn();
        let running = turn.is_some();
        let sending = chat.on_their_way().next().is_some();
        let clock = match turn {
            Some(turn) => Some((Some(turn.id.clone()), turn.started_at.as_ref().map(millis))),
            None if sending => Some((None, None)),
            None => None,
        };
        self.clock = clock.map(|(turn, started)| match self.clock.take() {
            // The same turn keeps its clock, and a message's own goes on as its turn starts.
            Some((was, since)) if was == turn || was.is_none() => (turn, since),
            _ => (turn, since(started)),
        });
        self.runs_from = running.then(|| self.log.after_last_turn());
        let text = chat.streaming(cx).filter(|text| !text.trim().is_empty());
        self.keep_texts();
        self.stream(text.map(|text| text.to_string()), cx);
        self.ask(asks, cx);
        // The server's list of changed files counts lines: it says nothing of an edit that keeps the counts, nor of a
        // file git ignores.
        match &self.side {
            Some(Side::Changes(changes)) if worked => changes.update(cx, |changes, cx| changes.read(cx)),
            Some(Side::Files(files)) if worked => files.update(cx, |files, cx| files.read_again(cx)),
            _ => {}
        }
        cx.notify();
    }

    /// Keeps the text view of every answer that still says the same. The one that streamed becomes the final answer's,
    /// so its text does not go through the parser again as it ends.
    fn keep_texts(&mut self) {
        let mut was = std::mem::take(&mut self.texts);
        for (block, key) in self.log.blocks.iter().zip(&self.log.starts) {
            let Block::Text(markdown) = block.inner() else {
                continue;
            };
            if let Some(text) = was.remove(key).filter(|(old, _)| old == markdown) {
                self.texts.insert(*key, text);
            } else if self.streamed.as_ref().is_some_and(|(streamed, _)| streamed == markdown)
                && let Some(streamed) = self.streamed.take()
            {
                self.texts.insert(*key, streamed);
            }
        }
    }

    fn stream(&mut self, text: Option<String>, cx: &mut Context<Self>) {
        match (text, &mut self.streamed) {
            (Some(text), Some((old, view))) => {
                if *old != text {
                    view.update(cx, |view, cx| view.set_text(&short_links(&text), cx));
                    *old = text;
                }
            }
            (Some(text), None) => self.streamed = Some(new_text(text, cx)),
            (None, _) => self.streamed = None,
        }
    }

    /// Makes the text view of the answer at `ix`, once it is near the screen.
    fn make_text(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(Block::Text(markdown)) = self.log.blocks.get(ix).map(Block::inner) else {
            return;
        };
        let key = self.log.starts[ix];
        if let Entry::Vacant(place) = self.texts.entry(key) {
            place.insert(new_text(markdown.clone(), cx));
        }
    }

    /// The conversation's width changed: every row is laid out again.
    pub(crate) fn remeasure(&self) {
        self.list.list.remeasure();
    }

    /// A new fallback font shapes every answer again.
    fn settle_fonts(&mut self, loaded: usize) {
        if self.fonts != loaded {
            self.fonts = loaded;
            self.texts.clear();
            self.remeasure();
        }
    }

    /// Whether the events are still on their way.
    fn is_loading(&self, cx: &App) -> bool {
        self.chat.read(cx).state(cx) == State::Loading
    }

    /// The messages that wait for the turn that runs: the server's list. A server that gives none leaves the ones the
    /// log holds, whichever app sent them, then this page's own that are not in it yet. Only this page's own can be
    /// changed then: the log does not name the others' turns.
    pub fn waiting(&self, cx: &App) -> Vec<Waiting> {
        let chat = self.chat.read(cx);
        if chat.is_waiting_listed() {
            return chat.waiting();
        }
        let logged = self.log.queued.iter().map(|(seq, text)| {
            let key = chat.key_of(*seq);
            Waiting {
                taken: key.is_some(),
                key: key.unwrap_or_default().to_owned(),
                text: text.clone().into(),
                held: false,
                error: None,
            }
        });
        logged.chain(chat.waiting()).collect()
    }

    /// The transcript as text, for screen readers and the browser's find, then what the agent asks.
    pub fn lines(&self) -> Vec<Line> {
        let asks = self.asks.blocks.iter().filter_map(|ask| match ask {
            Block::Approval { summary, .. } => Some(Line::new(Kind::Answer, summary.clone())),
            _ => None,
        });
        self.lines.iter().cloned().chain(asks).collect()
    }

    pub fn scroll(&mut self, key: Move, cx: &mut Context<Self>) {
        key.scroll(&self.list.list);
        cx.notify();
    }

    pub fn to_end(&self) {
        self.list.to_end();
    }

    /// Whether the composer should take the keys back, once.
    pub fn take_caret(&mut self) -> bool {
        std::mem::take(&mut self.wants_caret)
    }
}

/// Whether the session is over: it can be read, and takes no message.
pub fn has_ended(row: &SessionRow) -> bool {
    matches!(row.state, SessionState::Stopped | SessionState::Failed)
}

fn new_text(markdown: String, cx: &mut Context<CodeSession>) -> Text {
    let view = cx.new(|cx| TextViewState::markdown(&short_links(&markdown), cx));
    (markdown, view)
}

/// The moment `started` (milliseconds since 1970) on this page's clock. None: now.
fn since(started: Option<i64>) -> Instant {
    let now = Instant::now();
    let passed = started.map_or(0, |started| now_ms().saturating_sub(started));
    let passed = Duration::from_millis(u64::try_from(passed).unwrap_or(0));
    now.checked_sub(passed).unwrap_or(now)
}
