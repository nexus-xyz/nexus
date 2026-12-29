//! Nexus Desktop's Channels: a signed-in board, scoped to the open account and the lifetime of the view. The window it
//! shows in is its host ([`Host`]); the app's `workspace/channels.rs` holds the window's side.
mod activity;
mod answers;
mod composer;
mod conversations;
mod download;
mod feed;
mod groups;
mod link;
mod media;
mod members;
mod mentions;
mod nexus;
mod outbox;
mod paste;
mod plan;
mod platform;
mod position;
mod posting;
mod previews;
mod sessions;
mod settings;
mod spoken;
mod unread;
mod view;

#[cfg(test)]
mod composer_tests;

#[cfg(all(test, feature = "native"))]
mod live_tests;

// The app's module paths this code was written against, pointing at the crates that hold them now.
#[cfg(feature = "native")]
use nexus_desktop_gateway as gateway;
#[cfg(feature = "native")]
use nexus_desktop_models::agent;
#[cfg(all(test, feature = "native"))]
use nexus_desktop_services::{paths, runtime::runtime};
use nexus_desktop_ui as ui;
use nexus_desktop_ui::{assets, external_link, i18n, motion, palette, tokens};

use composer::{Composer, Pane};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::{prelude::*, *};
use nexus_board_client::{Board, Message, ThreadSummary};
use platform::start;
use std::{collections::HashMap, rc::Rc};

pub use media::VideoFormat;
pub use members::Members;
pub use plan::{PlanAction, PlanNotice};
pub use settings::PlanModel;
pub use spoken::{Said, Spoken};
pub use view::Region;

/// The window or page Channels shows in.
pub trait Host {
    /// Whether Channels is on screen.
    fn visible(&self, cx: &App) -> bool;
    /// How much of the window's width the sidebar takes: 0 while it is folded away.
    fn sidebar_width(&self, cx: &App) -> f32;
    /// The desktop host provides the same restricted player used for file previews.
    fn video_player(&self, _: VideoFormat, _: Vec<u8>, _: &mut Window, _: &mut App) -> Option<AnyView> {
        None
    }
    /// Only a native host can approve a provider login and reach the starter's machine.
    fn supports_plans(&self) -> bool {
        false
    }
    /// Models available on the configured agent’s subscription, in the regular composer’s order.
    fn plan_models(&self, _: nexus_board_client::ThreadAgent, _: &App) -> Vec<PlanModel> {
        Vec::new()
    }
    fn run_plan(&self, _: PlanAction, _: &mut Context<Channels>) -> Task<Result<(), &'static str>> {
        Task::ready(Err("Open Channels in the desktop app to sign in."))
    }
}

/// Where the person goes from Channels.
#[derive(Clone)]
pub enum Leave {
    Show,
    Home,
    FromMessage(String),
    /// The unread marks moved: the rail draws its own.
    Marks,
}
impl EventEmitter<Leave> for Channels {}

/// The sign-in Channels was opened with.
pub trait Account {
    /// Whether it is still the app's.
    fn current(&self) -> bool;
    /// Asks Nexus in private, for the pane beside a channel. None: this app has no such pane.
    #[cfg(feature = "native")]
    fn ask(&self, _: agent::Call) -> Option<agent::Stream> {
        None
    }
}

#[cfg(feature = "native")]
impl Account for gateway::account::AccountGateway {
    fn current(&self) -> bool {
        self.current()
    }
    fn ask(&self, call: agent::Call) -> Option<agent::Stream> {
        let base = nexus_desktop_core::agent::base_url(
            nexus_desktop_services::desktop_settings::load()
                .agents_api_url
                .as_deref(),
            self.url(),
        );
        Some(self.agent(base, call))
    }
}

/// The account Channels is open for.
pub struct Session {
    pub account: Rc<dyn Account>,
    pub board: Board,
    pub name: String,
    pub own_name: String,
    pub agent: bool,
    pub actor: String,
    pub intro_key: String,
    pub people: std::collections::BTreeMap<String, String>,
    pub handles: std::collections::BTreeMap<String, String>,
}

#[derive(Default, Clone, PartialEq, Eq, Hash)]
struct Destination {
    path: Option<String>,
    root: Option<String>,
}

pub struct Channels {
    session: Option<Session>,
    link: link::Settings,
    conversations: conversations::Panel,
    directory: feed::Directory,
    activity: activity::Activity,
    destination: Destination,
    host: Option<Rc<dyn Host>>,
    nexus: nexus::Assistant,
    split: view::Split,
    sessions: sessions::Sessions,
    groups: groups::Groups,
    unread: unread::Unread,
    folded: std::collections::HashSet<&'static str>,
    roots: Vec<ThreadSummary>,
    thread: Vec<Message>,
    origin_expanded: bool,
    show_all_replies: bool,
    timeline: ListState,
    replies: ListState,
    channel_box: Composer,
    reply_box: Composer,
    deleting: Option<String>,
    drafts: HashMap<Destination, composer::Draft>,
    outbox: outbox::Outbox,
    sent: Option<posting::Sent>,
    bookmarks: HashMap<Destination, position::Bookmark>,
    loading: bool,
    problem: Option<String>,
    _metadata: Option<Task<()>>,
    feed: Option<Task<()>>,
    writing: Option<Task<()>>,
    download: Option<download::Download>,
    previews: previews::Images,
    media: Option<media::Viewer>,
    reacting: Option<String>,
    first_new: Option<String>,
}

impl Channels {
    /// Channels in `host`, for `session`. No session: it says so, and reads no server.
    pub fn hosted<Owner: 'static>(
        host: Rc<dyn Host>,
        session: Option<Session>,
        owner: &Entity<Owner>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // A workspace can keep Channels alive after it switches to another tab.
        // Release media on the switch so a hidden video cannot continue playing.
        cx.observe(owner, |this, _, cx| {
            if this.media.is_some() && (!this.visible(cx) || !this.connected()) {
                this.media = None;
            }
        })
        .detach();
        let mut this = Self::new(session, window, cx);
        this.host = Some(host);
        this
    }

    fn new(session: Option<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            link: link::Settings::default(),
            conversations: conversations::Panel::new(window, cx),
            groups: groups::Groups::load(session.as_ref()),
            unread: unread::Unread::load(session.as_ref().map(|s| s.intro_key.clone())),
            session,
            directory: Default::default(),
            activity: Default::default(),
            destination: Default::default(),
            host: None,
            nexus: nexus::Assistant::new(window, cx),
            split: view::Split::new(cx),
            sessions: sessions::Sessions::default(),
            folded: Default::default(),
            roots: vec![],
            thread: vec![],
            origin_expanded: false,
            show_all_replies: false,
            timeline: ListState::new(0, ListAlignment::Top, px(500.)),
            replies: ListState::new(0, ListAlignment::Top, px(500.)),
            channel_box: Composer::new(Pane::Channel, window, cx),
            reply_box: Composer::new(Pane::Thread, window, cx),
            deleting: None,
            drafts: Default::default(),
            outbox: Default::default(),
            sent: None,
            bookmarks: Default::default(),
            loading: false,
            problem: None,
            _metadata: None,
            feed: None,
            writing: None,
            download: None,
            previews: Default::default(),
            media: None,
            reacting: None,
            first_new: None,
        };
        this.timeline.set_follow_mode(FollowMode::Tail);
        this.replies.set_follow_mode(FollowMode::Tail);
        if let Some(board) = this.board() {
            this.metadata(board, cx);
            this.link_action(link::Action::Inspect, window, cx);
            this.reload_directory(window, cx);
            this.follow_unread(window, cx);
        }
        this
    }

    fn metadata(&mut self, board: Board, cx: &mut Context<Self>) {
        let metadata = start(async move { tokio::join!(board.slack_channels(), board.slack_emoji()) });
        self._metadata = Some(cx.spawn(async move |this, cx| {
            let Ok((channels, emoji)) = metadata.await else { return };
            if this
                .update(cx, |this, cx| {
                    this.directory.slack = channels.ok();
                    this.directory.emoji = emoji.unwrap_or_default();
                    cx.notify();
                })
                .is_err()
            {
                log::debug!("Board closed during metadata load");
            }
        }));
    }

    fn visible(&self, cx: &App) -> bool {
        self.host.as_ref().is_none_or(|host| host.visible(cx))
    }

    pub fn signed_in(&self) -> bool {
        self.session.is_some()
    }

    /// Whether the sign-in it was opened with is still the current one.
    pub fn connected(&self) -> bool {
        self.board().is_some()
    }

    /// The account is still `intro_key`'s: its unread marks and its people come up to date.
    pub fn refresh_account(&mut self, intro_key: &str, members: Members, window: &mut Window, cx: &mut Context<Self>) {
        self.reconcile_media(window, cx);
        self.follow_unread(window, cx);
        if let Some(session) = &mut self.session
            && session.account.current()
            && session.intro_key == intro_key
            && members.refresh(session)
        {
            self.conversations.check_recipients(&session.people);
            self.filter_peers(cx);
            cx.notify();
        }
    }

    /// Channels came on screen.
    pub fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prepare_images(cx);
        if self.showing_pane(self.active_pane()) {
            self.mark_read(&self.destination.clone(), cx);
        }
        if matches!(
            self.conversations.mode,
            Some(conversations::Mode::Search | conversations::Mode::People)
        ) && !self.conversations.preview
        {
            self.conversations.input.update(cx, |input, cx| input.focus(window, cx));
        } else if self.nexus.open {
            self.nexus.input.update(cx, |input, cx| input.focus(window, cx));
        } else if self.conversations.mode.is_none() && !self.link.expanded {
            self.focus_current(window, cx);
        }
        cx.notify();
    }

    pub fn has_private_pane(&self) -> bool {
        self.agent_available() && self.conversations.mode.is_none() && !self.link.expanded
    }

    fn board(&self) -> Option<Board> {
        self.session
            .as_ref()
            .filter(|s| s.account.current())
            .map(|s| s.board.clone())
    }

    fn leave(&mut self, destination: Leave, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        // Leaving Board keeps its drafts with the account. Signing out drops the entire board.
        self.media = None;
        cx.emit(destination);
    }

    fn close_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(
            Destination {
                path: self.destination.path.clone(),
                root: None,
            },
            window,
            cx,
        );
    }

    fn navigate(&mut self, destination: Destination, window: &mut Window, cx: &mut Context<Self>) {
        self.change_panel(None, window, cx);
        self.conversations.matched = None;
        if self.writing.is_some() {
            return;
        }
        self.mark_read(&destination, cx);
        if destination == self.destination {
            return;
        }
        self.select(destination, window, cx);
        self.focus_current(window, cx);
        self.refresh(window, cx);
    }

    fn remember_position(&mut self, pane: Pane) {
        let target = self.target(pane);
        let mark = match pane {
            Pane::Channel => position::remember(&self.timeline, &self.roots),
            Pane::Thread => position::remember(&self.replies, &self.thread),
        };
        if let Some(mark) = mark {
            self.bookmarks.insert(target, mark);
        } else if !self.loading {
            self.bookmarks.remove(&target);
        }
    }

    fn select(&mut self, destination: Destination, window: &mut Window, cx: &mut Context<Self>) {
        self.media = None;
        let channel_changed = self.destination.path != destination.path;
        if self.destination.root.is_some() {
            self.remember_position(Pane::Thread);
            self.save_draft(Pane::Thread, cx);
        }
        self.nexus.select(&self.destination, &destination, window, cx);
        self.deleting = None;
        self.reacting = None;
        if channel_changed {
            self.remember_position(Pane::Channel);
            self.save_draft(Pane::Channel, cx);
            self.roots.clear();
            self.previews = Default::default();
            self.first_new = None;
        }
        self.destination = destination;
        if channel_changed {
            self.timeline.reset(self.local_posts(Pane::Channel).len());
            self.timeline.set_follow_mode(FollowMode::Tail);
            self.restore_draft(Pane::Channel, window, cx);
        }
        self.thread.clear();
        self.origin_expanded = false;
        self.show_all_replies = false;
        self.replies.reset(self.local_posts(Pane::Thread).len());
        self.replies.set_follow_mode(FollowMode::Tail);
        self.restore_draft(Pane::Thread, window, cx);
        self.lookup_session(cx);
    }

    fn reload_directory(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        self.change_panel(None, window, cx);
        // Keep both the old feed and the focused editor in place until the authorized
        // directory tells us which conversation is available.
        let preferred = self.destination.clone();
        self.load_thread_target(cx);
        self.load(feed::Load::Directory(preferred), window, cx);
    }

    fn set_directory(
        &mut self,
        list: feed::Directory,
        selected: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.problem = None;
        self.directory.channels = list.channels;
        self.directory.rooms = list.rooms;
        self.prepare_activity(cx);
        if self.destination != selected {
            self.select(selected, window, cx);
            if self.destination.path.is_some() && self.visible(cx) && self.conversations.mode.is_none() {
                self.focus_current(window, cx);
                self.mark_read(&self.destination.clone(), cx);
            }
        }
        self.loading = self.destination.path.is_some();
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.destination.path.is_some() {
            self.load(feed::Load::Messages(self.destination.clone()), window, cx);
        } else {
            self.reload_directory(window, cx);
        }
    }

    fn load(&mut self, load: feed::Load, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.board() else { return };
        self.loading = true;
        self.problem = None;
        let (tx, mut rx) = tokio::sync::mpsc::channel(2);
        drop(start(feed::run(board, load, tx)));
        self.feed = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some(update) = rx.recv().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        match update {
                            feed::Update::Directory(channels, selected) => {
                                this.set_directory(channels, selected, window, cx);
                            }
                            feed::Update::Snapshot(roots, replies) => {
                                this.loading = false;
                                this.problem = None;
                                this.acknowledge_outbox(&roots, &replies, cx);
                                if this.conversations.results.is_some() {
                                    for message in roots
                                        .iter()
                                        .flat_map(|r| std::iter::once(&r.message).chain(r.last.iter()))
                                        .chain(&replies)
                                    {
                                        this.refresh_hit(message);
                                    }
                                }
                                this.activity
                                    .snapshot(&roots, this.session.as_ref().map(|s| s.actor.as_str()));
                                if this.roots != roots {
                                    if this.first_new.is_none() && !this.roots.is_empty() {
                                        this.first_new = first_incoming(
                                            &this.roots,
                                            &roots,
                                            this.session.as_ref().map(|s| s.actor.as_str()),
                                        );
                                    }
                                    position::reconcile(
                                        &this.timeline,
                                        &this.roots,
                                        &roots,
                                        this.bookmarks.get(&this.target(Pane::Channel)),
                                    );
                                    this.roots = roots;
                                }
                                if this.thread != replies {
                                    position::reconcile(
                                        &this.replies,
                                        &this.thread,
                                        &replies,
                                        this.bookmarks.get(&this.target(Pane::Thread)),
                                    );
                                    this.thread = replies;
                                    this.check_session_receipt(cx);
                                }
                                this.reconcile_media(window, cx);
                                if this.visible(cx) {
                                    this.prepare_images(cx);
                                }
                                this.jump_to_match();
                                this.reconcile_activity(cx);
                            }
                            feed::Update::Failed(e) => {
                                this.loading = false;
                                this.problem = Some(e.to_string());
                                if matches!(
                                    e,
                                    nexus_board_client::Error::Forbidden(_)
                                        | nexus_board_client::Error::Unauthorized(_)
                                        | nexus_board_client::Error::NotFound(_)
                                ) {
                                    if let Some(path) = this.destination.path.as_deref() {
                                        this.activity.clear_path(path);
                                        if let Some(results) = &mut this.conversations.results {
                                            results.messages.retain(|m| m.channel != path);
                                        }
                                        this.conversations.matched = None;
                                    }
                                    this.roots.clear();
                                    this.thread.clear();
                                    this.media = None;
                                    this.previews = Default::default();
                                    this.timeline.reset(this.local_posts(Pane::Channel).len());
                                    this.replies.reset(this.local_posts(Pane::Thread).len());
                                }
                            }
                        }
                        cx.notify()
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        cx.notify();
    }
}

fn first_incoming(old: &[ThreadSummary], rows: &[ThreadSummary], me: Option<&str>) -> Option<String> {
    let last = &old.last()?.message.id;
    let position = rows.iter().position(|r| r.message.id == *last)?;
    rows[position + 1..]
        .iter()
        .map(|r| &r.message)
        .find(|m| Some(m.by.actor.as_str()) != me && !old.iter().any(|r| r.message.id == m.id))
        .map(|m| m.id.clone())
}

#[cfg(test)]
fn init_test_window(cx: &mut gpui_kit::TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(crate::palette::Theme(crate::palette::Palette::for_choice(
            crate::palette::ThemeChoice::Dark,
            gpui_kit::WindowAppearance::Dark,
        )));
    });
}

#[cfg(test)]
mod tests {
    use super::{Channels, Destination};
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn reloading_keeps_each_draft_with_its_destination(cx: &mut TestAppContext) {
        super::init_test_window(cx);
        let (board, cx) = cx.add_window_view(|window, cx| Channels::new(None, window, cx));
        board.update_in(cx, |board, window, cx| {
            let channel = Destination {
                path: Some("general".into()),
                root: None,
            };
            let thread = Destination {
                root: Some("7".into()),
                ..channel.clone()
            };
            board.navigate(channel.clone(), window, cx);
            board
                .channel_box
                .input
                .update(cx, |input, cx| input.set_value("post", window, cx));
            board.navigate(thread.clone(), window, cx);
            board
                .reply_box
                .input
                .update(cx, |input, cx| input.set_value("reply", window, cx));
            board.reload_directory(window, cx);
            let channels = vec![nexus_board_client::Channel {
                path: "general".into(),
                messages: None,
                threads: None,
            }];
            board.set_directory(
                super::feed::Directory {
                    channels,
                    ..Default::default()
                },
                thread,
                window,
                cx,
            );
            assert_eq!(board.reply_box.input.read(cx).value().to_string(), "reply");
            assert_eq!(board.channel_box.input.read(cx).value().to_string(), "post");
            board.navigate(channel, window, cx);
            assert_eq!(board.channel_box.input.read(cx).value().to_string(), "post");
            assert_eq!(board.drafts.len(), 1);
        });
    }
}
