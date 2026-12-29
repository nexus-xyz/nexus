//! A search or a new private conversation belongs to the open Board, never the whole application.
mod people;
mod results;
mod view;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Scope {
    #[default]
    Workspace,
    Here,
    Direct,
}

use super::{Channels, Context, Destination, Entity, InputEvent, Keystroke, Subscription, Task, Window, start};
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use nexus_board_client::{DirectMessage, SearchResults};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Search,
    People,
    Profile,
    Unread,
    Threads,
}

impl Mode {
    pub fn side(self) -> bool {
        matches!(self, Self::Search | Self::People | Self::Profile)
    }
}

pub(super) struct Panel {
    pub mode: Option<Mode>,
    pub input: Entity<InputState>,
    _typing: Subscription,
    selected: Vec<String>,
    peers: Vec<String>,
    matcher: Option<regex::Regex>,
    pub preview: bool,
    pub matched: Option<String>,
    pending_jump: bool,
    origin: Option<String>,
    scope: Scope,
    highlighted: usize,
    scroll: gpui_kit::UniformListScrollHandle,
    pub results: Option<SearchResults>,
    submitted: Option<String>,
    running: Option<Task<()>>,
    error: Option<String>,
}

enum Answer {
    Hits(SearchResults),
    Room(DirectMessage),
}

impl Panel {
    pub(super) fn check_recipients(&mut self, people: &std::collections::BTreeMap<String, String>) {
        // A group must not silently become a one-to-one message if a member leaves.
        if self.selected.iter().any(|id| !people.contains_key(id)) {
            self.selected.clear();
        }
    }

    pub fn new(window: &mut Window, cx: &mut Context<Channels>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let typing = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.submit_panel(window, cx),
            InputEvent::Change => {
                let panel = &mut this.conversations;
                // GPUI can deliver Change after PressEnter even though a single-line
                // field discarded the newline. Only a changed query cancels the task.
                if panel.mode == Some(Mode::Search)
                    && panel.submitted.as_deref() != Some(panel.input.read(cx).value().trim())
                {
                    panel.running = None;
                    panel.results = None;
                    panel.submitted = None;
                    panel.matcher = None;
                    panel.error = None;
                    panel.matched = None;
                    panel.highlighted = 0;
                    panel.pending_jump = false;
                    panel.preview = false;
                    panel.scroll = Default::default();
                }
                if panel.mode == Some(Mode::People) {
                    this.filter_peers(cx);
                }
                cx.notify();
            }
            _ => {}
        });
        Self {
            mode: None,
            input,
            _typing: typing,
            selected: vec![],
            peers: vec![],
            matcher: None,
            preview: false,
            matched: None,
            pending_jump: false,
            origin: None,
            scope: Scope::Workspace,
            highlighted: 0,
            scroll: Default::default(),
            results: None,
            submitted: None,
            running: None,
            error: None,
        }
    }
}

impl Channels {
    /// A key no control took. Whether Channels did.
    pub fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A WebAssembly build can run on a Mac. Use the user's keyboard, as GPUI does for editing.
        let find = key.modifiers.secondary(cx);
        if self.session.is_none() {
            return false;
        }
        if self.media.is_some() {
            return self.media_key(key, window, cx);
        }
        if key.key == "escape" {
            self.escape(window, cx);
            return true;
        }
        if find
            && !key.modifiers.alt
            && !key.modifiers.shift
            && (key.key == "f" || (key.key == "j" && self.has_private_pane()))
            && !self.link.expanded
        {
            if key.key == "j" {
                self.toggle_nexus(window, cx);
            } else {
                self.change_panel(Some(Mode::Search), window, cx);
            }
            return true;
        }
        false
    }
}

impl Channels {
    pub(super) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.media.is_some() {
            self.close_media(window, cx);
            return;
        }
        if self.unread.menu.take().is_some() {
            cx.notify();
            return;
        }
        if self.groups.editor.is_some() {
            self.close_group_editor(window, cx);
            return;
        }
        if self.reacting.take().is_some()
            || self.channel_box.editor.picker.take().is_some()
            || self.reply_box.editor.picker.take().is_some()
            || self.deleting.take().is_some()
        {
            self.focus_current(window, cx);
        } else if self.nexus.open {
            self.toggle_nexus(window, cx);
        } else if self.link.expanded {
            self.link.expanded = false;
        } else if self.conversations.mode.is_some() {
            self.close_panel_or_preview(window, cx);
        } else if self.writing.is_some() {
            return;
        } else if self.reply_box.editor.edit.is_some() || self.channel_box.editor.edit.is_some() {
            let pane = if self.reply_box.editor.edit.is_some() {
                super::Pane::Thread
            } else {
                super::Pane::Channel
            };
            self.restore_draft(pane, window, cx);
        } else if self.destination.root.is_some() {
            self.close_thread(window, cx);
        } else {
            self.leave(super::Leave::Home, cx);
        }
        cx.notify();
    }

    /// The spoken label keeps the symbol separate. On screen use a compact
    /// channel name and never expose an unresolved private room path.
    pub(crate) fn conversation_name(&self, path: &str) -> String {
        if self.directory.room(path).is_some() {
            self.path_label(path).trim_start_matches("@ ").to_owned()
        } else if path.starts_with("dm/") {
            "Direct message".into()
        } else {
            format!("#{}", self.directory.name(path))
        }
    }

    pub(super) fn path_label(&self, path: &str) -> String {
        let Some(room) = self.directory.room(path) else {
            return format!("# {}", self.directory.name(path));
        };
        let Some(session) = &self.session else {
            return "Direct message".into();
        };
        let current = session.actor.strip_prefix("nexus:user:");
        let names = room
            .members
            .iter()
            .filter(|id| Some(id.as_str()) != current)
            .map(|id| session.people.get(id).map(String::as_str).unwrap_or("Workspace member"))
            .collect::<Vec<_>>();
        format!("@ {}", names.join(", "))
    }

    pub(super) fn change_panel(&mut self, mode: Option<Mode>, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        self.unread.menu = None;
        if self.conversations.mode == Some(Mode::Threads) && mode != Some(Mode::Threads) {
            self.activity.order.clear();
            self.activity.list = None;
            self.activity
                .topics
                .retain(|path, _| self.destination.path.as_ref() == Some(path));
        }
        let panel = &mut self.conversations;
        if panel.mode == mode && mode.is_none() {
            return;
        }
        if panel.mode == mode && mode == Some(Mode::Search) {
            panel.input.update(cx, |input, cx| input.focus(window, cx));
            panel.preview = false;
            cx.notify();
            return;
        }
        panel.mode = mode;
        panel.origin = self.destination.path.clone();
        panel.scope = Scope::Workspace;
        panel.preview = false;
        panel.highlighted = 0;
        panel.matched = None;
        panel.pending_jump = false;
        panel.scroll = Default::default();
        if mode.is_some() {
            self.link.expanded = false;
            self.nexus.open = false;
        }
        self.channel_box.editor.picker = None;
        self.reply_box.editor.picker = None;
        self.reacting = None;
        self.deleting = None;
        panel.submitted = None;
        panel.running = None;
        panel.results = None;
        panel.selected.clear();
        panel.peers.clear();
        panel.matcher = None;
        panel.error = None;
        panel.input.update(cx, |input, cx| {
            input.set_value("", window, cx);
            if matches!(mode, Some(Mode::People | Mode::Search)) {
                input.set_placeholder(
                    if mode == Some(Mode::People) {
                        "Name or handle"
                    } else {
                        "Search messages"
                    },
                    window,
                    cx,
                );
                input.focus(window, cx);
            }
        });
        if mode == Some(Mode::People) {
            self.filter_peers(cx);
        }
        if matches!(mode, Some(Mode::Unread | Mode::Threads)) {
            self.activity.list = None;
            self.activity.drafts_only = false;
            self.prepare_activity(cx);
        }
        if mode.is_none() && self.destination.path.is_some() {
            self.focus_current(window, cx);
        }
        cx.notify();
    }

    fn submit_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.conversations.mode == Some(Mode::Search)
            && self.conversations.results.is_some()
            && self.conversations.submitted.as_deref() == Some(self.conversations.input.read(cx).value().trim())
        {
            self.open_match(self.conversations.highlighted, window, cx);
            return;
        }
        let Some(board) = self.board() else { return };
        let panel = &mut self.conversations;
        let Some(mode @ (Mode::People | Mode::Search)) = panel.mode else {
            return;
        };
        if panel.running.is_some() || self.writing.is_some() {
            return;
        }
        let query = panel.input.read(cx).value().trim().to_owned();
        let selected = panel.selected.clone();
        if mode == Mode::Search && (query.is_empty() || query.encode_utf16().count() > 256) {
            panel.error = Some("Use 1 to 256 characters.".into());
            cx.notify();
            return;
        }
        if mode == Mode::People && !(1..=2).contains(&selected.len()) {
            panel.error = Some("Choose one or two teammates.".into());
            cx.notify();
            return;
        }
        panel.error = None;
        panel.results = None;
        panel.highlighted = 0;
        panel.submitted = (mode == Mode::Search).then(|| query.clone());
        panel.matcher = panel.submitted.as_ref().and_then(|q| {
            regex::RegexBuilder::new(&regex::escape(q))
                .case_insensitive(true)
                .build()
                .ok()
        });
        let job = start(async move {
            if mode == Mode::Search {
                board.search(&query).await.map(Answer::Hits)
            } else {
                board.open_direct_message(&selected).await.map(Answer::Room)
            }
        });
        panel.running = Some(cx.spawn_in(window, async move |this, cx| {
            let result = job.await;
            if this
                .update_in(cx, |this, window, cx| {
                    this.conversations.running = None;
                    if this.board().is_none() {
                        return;
                    }
                    match result {
                        Ok(Ok(Answer::Room(room))) if room.path.starts_with("dm/") => {
                            let to = Destination {
                                path: Some(room.path.clone()),
                                root: None,
                            };
                            this.directory.include(room);
                            this.navigate(to, window, cx);
                        }
                        Ok(Ok(Answer::Hits(hits))) => this.conversations.results = Some(hits),
                        Ok(Err(nexus_board_client::Error::NotFound(_))) => {
                            this.conversations.error = Some("This Board does not support this feature yet.".into());
                        }
                        _ => {
                            this.conversations.error = Some(
                                match mode {
                                    Mode::People => {
                                        "Could not open this conversation. Check your access and try again."
                                    }
                                    _ => "Could not search this workspace. Try again.",
                                }
                                .into(),
                            )
                        }
                    }
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Board closed during search or conversation setup");
            }
        }));
        cx.notify();
    }
}
