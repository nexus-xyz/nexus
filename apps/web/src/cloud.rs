//! Nexus as the app sees it: one connection that speaks the core protocol (`docs/protocol`), the chat list, and the
//! chats opened last. Everything the app shows of a chat comes from here, and nothing asks again on a timer.
//!
//! A new Code session is the protocol's own `createSession`. Two calls are still Gateway's REST API, because the
//! protocol has none for them: making a chat ([`MakeChat`]), and who is signed in (`gateway::account`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use futures::future::LocalBoxFuture;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter, SharedString, Subscription, Task};
use nexus_desktop_protocol::{AccountFeed, SessionsFeed};
use nexus_protocol::args::{ConfigureSessionArgs, Empty, SessionCommandArgs, UpdateSessionArgs, WatchSessionsArgs};
use nexus_protocol::hello::ServerHello;
use nexus_protocol::ops::{
    ConfigureSession, CreateSession, DeleteSession, ListModels, Operation, StopSession, UpdateSession,
};
use nexus_protocol::rows::{Place, PlaceKind, Project, SessionKind, SessionRow};
use nexus_protocol::start::{CreateSessionArgs, StartIntent};
use nexus_protocol::wire::Time;
use nexus_protocol_client::{CallError, Client, Status};
use nexus_session_types::code_sessions::Aside;

use crate::conversation::{self, Conversation, Told};
use crate::gateway::Failure;
use crate::health::Health;
use crate::images::Message;
use crate::model_menu::{self, Choice};
use crate::{notice, samples};

/// How many chats stay live after the person leaves them.
const KEPT: usize = 8;
/// The first wait before the list is asked for again after the server refused it. It doubles up to [`LONGEST`].
const AGAIN: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(60);
/// The end of a snooze that is over: how the protocol wakes a session.
const AWAKE: &str = "1970-01-01T00:00:00Z";

/// Makes a chat with a model, or with the one that Nexus picks, and gives its id. The core protocol starts sessions in a project only, so this is Gateway's REST API.
pub type MakeChat = Rc<dyn Fn(Option<String>) -> LocalBoxFuture<'static, Result<String, Failure>>>;

/// What a chat's row says when Nexus picks the model.
const AUTO: [&str; 3] = ["", "auto", "nexus/auto"];

/// What the server's list says of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    /// The list is not here yet.
    Waiting,
    /// A chat, or a session the list does not have.
    Chat,
    Code,
    /// It runs on one of the person's computers, and does not show here.
    Elsewhere,
}

/// This message did not go out, or was taken back: it belongs in the composer of the chat, or of the new chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsent {
    pub chat: Option<String>,
    pub message: Message,
}

struct Kept {
    chat: Entity<Conversation>,
    _told: Subscription,
}

pub struct Cloud {
    client: Option<Client>,
    make_chat: Option<MakeChat>,
    /// The sample chats, and no server.
    preview: bool,
    health: Health,
    start: web_time::Instant,
    /// The cloud chats, as the server's list has them. New ones each time the list changes.
    rows: Rc<[SessionRow]>,
    /// The Code sessions started here that the server's list does not have yet.
    started: Vec<SessionRow>,
    /// The sessions of the list that do not show here.
    elsewhere: HashSet<String>,
    loaded: bool,
    list: Option<(Entity<SessionsFeed>, Subscription)>,
    /// The person's projects, whose names the sidebar groups Code sessions by. A server that does not tell them leaves
    /// the sessions in the default section.
    account: Option<(Entity<AccountFeed>, Subscription)>,
    /// The models the person can pick. Empty: this server does not tell them, or not yet.
    models: Rc<[Choice]>,
    /// The model of the next new chat. It stays from one to the next.
    new_model: Option<String>,
    /// The models picked for a chat that the server has not answered yet.
    picking: HashMap<String, Option<String>>,
    /// Why the server refused the list. It is asked for again.
    refused: Option<SharedString>,
    refusals: u32,
    /// Why the last rename, archive or delete did not happen.
    trouble: Option<SharedString>,
    /// The chats opened last, the last one at the end.
    kept: Vec<Kept>,
    _connection: Option<Task<()>>,
    _list_again: Option<Task<()>>,
    _notice_due: Option<Task<()>>,
    _connect_again: Option<Task<()>>,
}

impl EventEmitter<Unsent> for Cloud {}

impl Cloud {
    pub fn new(cx: &mut Context<Self>) -> Cloud {
        Cloud {
            client: None,
            make_chat: None,
            preview: false,
            health: Health::new(Duration::ZERO),
            start: cx.background_executor().now(),
            rows: Rc::default(),
            started: Vec::new(),
            elsewhere: HashSet::new(),
            loaded: false,
            list: None,
            account: None,
            models: Rc::default(),
            new_model: None,
            picking: HashMap::new(),
            refused: None,
            refusals: 0,
            trouble: None,
            kept: Vec::new(),
            _connection: None,
            _list_again: None,
            _notice_due: None,
            _connect_again: None,
        }
    }

    /// Follows `client`'s connection, and watches the chat list on it.
    pub fn connect(&mut self, client: Client, make_chat: MakeChat, cx: &mut Context<Self>) {
        let mut changes = client.status_changes();
        self._connection = Some(cx.spawn(async move |this, cx| {
            while let Some(status) = changes.next().await {
                if this.update(cx, |this, cx| this.follow(status, cx)).is_err() {
                    return;
                }
            }
        }));
        self.make_chat = Some(make_chat);
        self.health = Health::new(self.now(cx));
        self.client = Some(client);
        self.watch_list(cx);
        self.watch_account(cx);
        self.read_models(cx);
        self.wait_for_notice(cx);
    }

    #[cfg(test)]
    pub fn make_chats(&mut self, make_chat: MakeChat) {
        self.make_chat = Some(make_chat);
    }

    /// Shows the sample chats.
    pub fn show_samples(&mut self, cx: &mut Context<Self>) {
        self.preview = true;
        self.rows = samples::rows().into();
        self.loaded = true;
        cx.notify();
    }

    /// Ends the connection and forgets the chats: the person is not signed in any more. What did not go out comes
    /// back as [`Unsent`].
    pub fn close(&mut self, cx: &mut Context<Self>) {
        for kept in std::mem::take(&mut self.kept) {
            let id = kept.chat.read(cx).id(cx).map(str::to_owned);
            for message in kept.chat.update(cx, |chat, _| chat.take_unsent()) {
                cx.emit(Unsent {
                    chat: id.clone(),
                    message,
                });
            }
        }
        if let Some(client) = self.client.take() {
            client.close();
        }
        *self = Cloud::new(cx);
        cx.notify();
    }

    fn now(&self, cx: &App) -> Duration {
        cx.background_executor().now().saturating_duration_since(self.start)
    }

    // The connection.

    fn follow(&mut self, status: Status, cx: &mut Context<Self>) {
        self.health.status(status, self.now(cx));
        self._connect_again = self.health.gave_up().then(|| {
            // The client waits to be told. The server refused it for a reason that can pass.
            let timer = cx.background_executor().timer(LONGEST / 4);
            cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |this, _| this.connect_now()).ok();
            })
        });
        self.wait_for_notice(cx);
        cx.notify();
    }

    /// Draws again when a drop has lasted long enough to be said.
    fn wait_for_notice(&mut self, cx: &mut Context<Self>) {
        let due = self.health.wake_in(self.now(cx));
        self._notice_due = due.map(|due| {
            let timer = cx.background_executor().timer(due);
            cx.spawn(async move |this, cx| {
                timer.await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
        });
    }

    /// Connects now instead of after the wait: the network is back, or the person looks at the tab again.
    pub fn connect_now(&self) {
        if let Some(client) = &self.client {
            client.reconnect();
        }
    }

    /// nexus.inc gave a token, or said why not. The client asks again by itself.
    pub fn signed_in(&mut self, failure: Option<Failure>, cx: &mut Context<Self>) {
        self.health.sign_in(failure);
        cx.notify();
    }

    /// This Gateway has no core protocol. The client keeps trying, so the app opens once it has.
    pub fn unsupported(&mut self, cx: &mut Context<Self>) {
        self.health.unsupported();
        cx.notify();
    }

    /// Why the app shows nothing new now, in a sentence. `online` is the browser's `navigator.onLine`.
    pub fn notice(&self, online: bool, cx: &App) -> Option<SharedString> {
        if self.preview || self.client.is_none() {
            return None;
        }
        let down = self.health.notice(online, self.now(cx)).map(SharedString::from);
        down.or_else(|| self.refused.clone()).or_else(|| self.trouble.clone())
    }

    // The list.

    /// The chats, as the server's list has them. The sidebar's rules sort them.
    pub fn rows(&self) -> &Rc<[SessionRow]> {
        &self.rows
    }

    pub fn row(&self, id: &str) -> Option<&SessionRow> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// What the server last said it offers. None: there was no connection yet.
    pub fn hello(&self) -> Option<ServerHello> {
        self.client.as_ref()?.hello()
    }

    /// The person's projects, as far as the server tells them.
    pub fn projects<'a>(&self, cx: &'a App) -> &'a [Project] {
        match &self.account {
            Some((feed, _)) => feed.read(cx).list().projects(),
            None => &[],
        }
    }

    fn watch_account(&mut self, cx: &mut Context<Self>) {
        let Some(client) = &self.client else { return };
        let feed = cx.new(|cx| AccountFeed::new(client, cx));
        let changes = cx.observe(&feed, |_, _, cx| cx.notify());
        self.account = Some((feed, changes));
    }

    /// What session `id` is, as far as the list says.
    pub fn listed(&self, id: &str) -> Listed {
        match self.row(id) {
            Some(row) if row.kind == SessionKind::Code => Listed::Code,
            Some(_) => Listed::Chat,
            None if self.elsewhere.contains(id) => Listed::Elsewhere,
            None if self.client.is_some() && !self.loaded && self.refused.is_none() => Listed::Waiting,
            None => Listed::Chat,
        }
    }

    /// Whether the whole list came at least once: before that, no rows does not mean no chats.
    pub fn has_loaded(&self) -> bool {
        self.loaded
    }

    fn watch_list(&mut self, cx: &mut Context<Self>) {
        let Some(client) = &self.client else { return };
        let feed = cx.new(|cx| SessionsFeed::new(client, WatchSessionsArgs::default(), cx));
        let changes = cx.observe(&feed, |this, feed, cx| this.read_list(&feed, cx));
        self.list = Some((feed, changes));
    }

    fn read_list(&mut self, feed: &Entity<SessionsFeed>, cx: &mut Context<Self>) {
        let feed = feed.read(cx);
        if let Some(error) = feed.ended() {
            let wait = CallError::Refused(Box::new(error.clone()))
                .retry_after(true)
                .unwrap_or_default()
                .max(self.backoff());
            self.refused = Some(notice::said(error).into());
            self.refusals += 1;
            self._list_again = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                this.update(cx, |this, cx| this.watch_list(cx)).ok();
            }));
        } else if feed.list().loaded() {
            let (shown, elsewhere): (Vec<_>, Vec<_>) = feed.list().rows().iter().partition(|row| shows(row));
            self.elsewhere = elsewhere.into_iter().map(|row| row.id.clone()).collect();
            self.started
                .retain(|row| feed.list().rows().iter().all(|listed| listed.id != row.id));
            self.rows = self.started.iter().chain(shown).cloned().collect();
            self.loaded = true;
            self.health.listed();
            self.refused = None;
            self.refusals = 0;
        }
        cx.notify();
    }

    fn backoff(&self) -> Duration {
        AGAIN.saturating_mul(1 << self.refusals.min(5)).min(LONGEST)
    }

    // The models.

    pub fn models(&self) -> &Rc<[Choice]> {
        &self.models
    }

    /// Asks for the models again: an organization's list can change.
    pub fn read_models(&self, cx: &mut Context<Self>) {
        let Some(client) = &self.client else { return };
        let answer = conversation::change::<ListModels>(client, Empty {});
        cx.spawn(async move |this, cx| match answer.await {
            Ok(answer) => {
                this.update(cx, |this, cx| {
                    this.models = model_menu::choices(answer);
                    cx.notify();
                })
                .ok();
            }
            // The chat works without: Nexus picks the model.
            Err(error) => log::warn!("models: {error}"),
        })
        .detach();
    }

    /// The model picked for `chat`, or for the next new chat. None: Nexus picks one.
    pub fn model(&self, chat: Option<&str>) -> Option<String> {
        let Some(id) = chat else { return self.new_model.clone() };
        match self.picking.get(id) {
            Some(picked) => picked.clone(),
            None => self
                .row(id)?
                .model
                .clone()
                .filter(|model| !AUTO.contains(&model.as_str())),
        }
    }

    pub fn pick_model(&mut self, chat: Option<&str>, model: Option<String>, cx: &mut Context<Self>) {
        cx.notify();
        let Some(id) = chat else {
            self.new_model = model;
            return;
        };
        let Some(client) = &self.client else { return };
        self.trouble = None;
        let args = ConfigureSessionArgs {
            session: id.to_owned(),
            agent: None,
            model: Some(model.clone().unwrap_or_default()),
            effort: None,
            mode: None,
            fast: None,
            idempotency_key: Client::new_key(),
        };
        let answer = conversation::change::<ConfigureSession>(client, args);
        let id = id.to_owned();
        self.picking.insert(id.clone(), model.clone());
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| {
                // The person may have picked another one since.
                if this.picking.get(&id) == Some(&model) {
                    this.picking.remove(&id);
                }
                match answer {
                    Ok(answer) => {
                        let newer = |row: &SessionRow| if row.id == id { answer.row.clone() } else { row.clone() };
                        this.rows = this.rows.iter().map(newer).collect();
                    }
                    Err(error) => this.trouble = Some(notice::refused(&error).into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // The chats.

    /// Chat `id`, live. One opened a moment ago is as the person left it, with its answer still arriving.
    pub fn chat(&mut self, id: &str, cx: &mut Context<Self>) -> Entity<Conversation> {
        if let Some(at) = self.kept.iter().position(|kept| kept.chat.read(cx).id(cx) == Some(id)) {
            let kept = self.kept.remove(at);
            let chat = kept.chat.clone();
            self.kept.push(kept);
            return chat;
        }
        let client = self.client.clone();
        let chat = cx.new(|cx| match client {
            Some(client) => Conversation::live(client, id, cx),
            None => Conversation::sample(samples::chat(id), cx),
        });
        self.keep(chat, cx)
    }

    /// A new chat, which Nexus makes with its first message.
    pub fn new_chat(&mut self, cx: &mut Context<Self>) -> Entity<Conversation> {
        let preview = self.preview;
        let chat = cx.new(|cx| {
            if preview {
                Conversation::sample(samples::chat(""), cx)
            } else {
                Conversation::unborn(cx)
            }
        });
        self.keep(chat, cx)
    }

    fn keep(&mut self, chat: Entity<Conversation>, cx: &mut Context<Self>) -> Entity<Conversation> {
        // An empty new chat that the person left has nothing to come back to.
        self.kept.retain(|kept| {
            let chat = kept.chat.read(cx);
            chat.id(cx).is_some() || chat.has_unsent()
        });
        let told = cx.subscribe(&chat, |_, chat, Told::Unsent(message), cx| {
            let chat = chat.read(cx).id(cx).map(str::to_owned);
            cx.emit(Unsent {
                chat,
                message: message.clone(),
            });
        });
        self.kept.push(Kept {
            chat: chat.clone(),
            _told: told,
        });
        while self.kept.len() > KEPT {
            let idle = |kept: &Kept| !kept.chat.read(cx).is_busy(cx) && !kept.chat.read(cx).has_unsent();
            let last = self.kept.len() - 1;
            let Some(at) = self.kept[..last].iter().position(idle) else {
                break;
            };
            self.kept.remove(at);
        }
        chat
    }

    /// Names a chat. An empty name changes nothing.
    pub fn rename(&mut self, id: &str, title: String, cx: &mut Context<Self>) {
        if title.is_empty() || self.row(id).is_some_and(|row| row.title == title) {
            return;
        }
        self.update_chat(id, |args| args.title = Some(title), cx);
    }

    /// Puts a chat in the archive, or takes it out.
    pub fn archive(&mut self, id: &str, archived: bool, cx: &mut Context<Self>) {
        self.update_chat(id, |args| args.archived = Some(archived), cx);
    }

    /// Brings back a session that was snoozed or settled: it shows in its place in the list again.
    pub fn bring_back(&mut self, id: &str, aside: Aside, cx: &mut Context<Self>) {
        let back = |args: &mut UpdateSessionArgs| match aside {
            Aside::Snoozed => args.snoozed_until = Some(Time(AWAKE.to_owned())),
            Aside::Settled => args.settled = Some(false),
        };
        self.update_chat(id, back, cx);
    }

    /// Ends a session: its agent stops, and it stays here to read.
    pub fn end(&mut self, id: &str, cx: &mut Context<Self>) {
        let args = SessionCommandArgs {
            session: id.to_owned(),
            idempotency_key: Client::new_key(),
        };
        self.change::<StopSession>(args, cx);
    }

    fn update_chat(&mut self, id: &str, what: impl FnOnce(&mut UpdateSessionArgs), cx: &mut Context<Self>) {
        let mut args = UpdateSessionArgs {
            session: id.to_owned(),
            title: None,
            archived: None,
            pinned: None,
            settled: None,
            snoozed_until: None,
            continue_at_reset: None,
            name: None,
            idempotency_key: Client::new_key(),
        };
        what(&mut args);
        self.change::<UpdateSession>(args, cx);
    }

    /// Deletes a chat and its messages.
    pub fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        self.kept.retain(|kept| kept.chat.read(cx).id(cx) != Some(id));
        self.started.retain(|row| row.id != id);
        let args = SessionCommandArgs {
            session: id.to_owned(),
            idempotency_key: Client::new_key(),
        };
        self.change::<DeleteSession>(args, cx);
    }

    /// Changes a chat. The list follows with the server's own push, so a refusal leaves nothing to take back.
    fn change<O: Operation + 'static>(&mut self, args: O::Args, cx: &mut Context<Self>)
    where
        O::Args: 'static,
        O::Answer: 'static,
    {
        self.trouble = None;
        let Some(client) = &self.client else { return };
        let answer = conversation::change::<O>(client, args);
        cx.spawn(async move |this, cx| {
            let Err(error) = answer.await else { return };
            this.update(cx, |this, cx| {
                this.trouble = Some(notice::refused(&error).into());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Sends `message` in `chat`, and makes the chat first when it is a new one: a Code session when there is a
    /// `project` for it.
    pub fn send(
        &mut self,
        chat: &Entity<Conversation>,
        message: Message,
        project: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let make = chat.update(cx, |chat, cx| {
            // The first message asks for the chat. One after it waits for the same answer.
            let first = chat.is_unborn() && !chat.has_unsent();
            chat.send(message, cx);
            first
        });
        let (true, Some(make_chat), Some(client)) = (make, &self.make_chat, self.client.clone()) else {
            return;
        };
        if let Some(project) = project {
            return self.start_code(chat, client, project, cx);
        }
        let made = make_chat(self.new_model.clone());
        let chat = chat.clone();
        cx.spawn(async move |this, cx| {
            let made = made.await;
            this.update(cx, |_, cx| match made {
                Ok(id) => chat.update(cx, |chat, cx| chat.born(client, &id, cx)),
                Err(failure) => {
                    let why = notice::explain(&failure, crate::app::online());
                    chat.update(cx, |chat, cx| chat.not_born(why, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    /// Starts the Code session that the first message of `chat` asks for.
    fn start_code(&mut self, chat: &Entity<Conversation>, client: Client, project: String, cx: &mut Context<Self>) {
        let Some((key, text)) = chat.read(cx).first_message() else {
            return;
        };
        let args = CreateSessionArgs {
            intent: in_the_cloud(project, text),
            account: None,
            idempotency_key: key,
        };
        let started = conversation::change::<CreateSession>(&client, args);
        let chat = chat.clone();
        cx.spawn(async move |this, cx| {
            let started = started.await;
            this.update(cx, |this, cx| match started {
                Ok(started) => {
                    let id = started.row.id.clone();
                    // The page opens it as a Code session at once: the list can hear of it later.
                    if this.row(&id).is_none() {
                        this.rows = std::iter::once(&started.row).chain(this.rows.iter()).cloned().collect();
                        this.started.push(started.row);
                    }
                    chat.update(cx, |chat, cx| chat.started(client, &id, started.turn, cx));
                    cx.notify();
                }
                Err(error) => chat.update(cx, |chat, cx| chat.not_born(notice::refused(&error), cx)),
            })
            .ok();
        })
        .detach();
    }
}

/// A start in `project`, on a cloud machine of its own. The server picks the rest.
fn in_the_cloud(project: String, text: String) -> StartIntent {
    StartIntent {
        project,
        text,
        place: Some(Place {
            kind: PlaceKind::Cloud,
            machine: None,
            name: None,
            online: None,
        }),
        agent: None,
        model: None,
        effort: None,
        mode: None,
        provider: None,
        worktree: None,
        base: None,
        branch: None,
        review: None,
        attachments: Vec::new(),
    }
}

/// Whether the web lists the session: a chat or a Code session in the cloud. A local session belongs to the computer it
/// runs on.
fn shows(row: &SessionRow) -> bool {
    match row.kind {
        SessionKind::Chat => row.place.kind != PlaceKind::Local,
        SessionKind::Code => row.place.kind == PlaceKind::Cloud,
        _ => false,
    }
}
