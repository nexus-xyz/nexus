//! Nexus Desktop's Channels: a signed-in board, scoped to the open account and the lifetime of the view. The window it
//! shows in is its host ([`Host`]); the app's `workspace/channels.rs` holds the window's side.
mod composer;
mod conversations;
mod download;
mod feed;
mod groups;
mod link;
mod members;
mod mentions;
mod nexus;
mod position;
mod sessions;
mod unread;
mod view;

#[cfg(test)]
mod live_tests;

// The app's module paths this code was written against, pointing at the crates that hold them now.
#[cfg(test)]
use nexus_desktop_gateway as gateway;
use nexus_desktop_gateway::account::AccountGateway;
use nexus_desktop_models::agent;
use nexus_desktop_services as services;
use nexus_desktop_services::{attachments, desktop_settings, paths, wakeups};
use nexus_desktop_ui as ui;
use nexus_desktop_ui::{assets, external_link, i18n, motion, palette, tokens};

use crate::services::runtime::runtime;
use composer::{Composer, Pane};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::{prelude::*, *};
use nexus_board_client::{Board, Message, ThreadSummary};
use nexus_task::SpawnBoxed;
use std::{collections::HashMap, rc::Rc};

pub use members::Members;
pub use view::Region;

/// The window or page Channels shows in.
pub trait Host {
    /// Whether Channels is on screen.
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
        self.follow_unread(window, cx);
        if let Some(session) = &mut self.session
            && session.gateway.current()
            && session.intro_key == intro_key
            && members.refresh(session)
        {
            self.conversations.check_recipients(&session.people);
            cx.notify();
        }
    }

    /// Channels came on screen.
    pub fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_read(&self.destination.clone(), cx);
        if self.nexus.open {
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
            .filter(|s| s.gateway.current())
            .map(|s| s.board.clone())
    }

    fn leave(&mut self, destination: Leave, cx: &mut Context<Self>) {
        if self.writing.is_some() {
            return;
        }
        // Leaving Board keeps its drafts with the account. Signing out drops the entire board.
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
            self.first_new = None;
            self.timeline.reset(0);
            self.timeline.set_follow_mode(FollowMode::Tail);
        }
        self.thread.clear();
        self.replies.reset(0);
        self.replies.set_follow_mode(FollowMode::Tail);
        self.destination = destination;
        if channel_changed {
            self.restore_draft(Pane::Channel, window, cx);
        }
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
        runtime().spawn_boxed(feed::run(board, load, tx));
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
                                    this.roots.clear();
                                    this.thread.clear();
                                    this.timeline.reset(0);
                                    this.replies.reset(0);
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
