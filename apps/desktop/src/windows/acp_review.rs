//! The app holds one ACP proposal surface for the accepted account and runner scope.

use std::{rc::Rc, sync::Arc};

use futures::{StreamExt as _, channel::mpsc, stream};
use gpui_kit::{App, AppContext as _, Entity, EntityId, Global, Task, WindowId};
use uuid::Uuid;

use super::{Shell, retention::Identity};
use crate::backend::{Backend, ExecutionAuthority};
use crate::code_run::{AcpProposalSurface, CodeRunner};
use crate::gateway::Account;
use crate::workspace::gateway_access::{AccountGateway, account_for_read};
use crate::workspace::{
    Workspace,
    acp_review::{self as view, ReviewCard},
};

mod card;
mod lifecycle;
mod state;

pub(crate) use card::CardContent;
use lifecycle::{AccountRead, Change, Event, Owner, transition};
pub(crate) use state::Decision;
use state::Pending;

struct Presentation {
    window: WindowId,
    entity: Entity<ReviewCard>,
}

struct Review {
    id: Uuid,
    content: CardContent,
    account: AccountGateway,
    identity: Identity,
    presentation: Option<Presentation>,
}

impl Global for Review {}

enum Message {
    Changed,
    Answer(Uuid, Decision),
}

struct ReviewHost {
    runner: Rc<CodeRunner>,
    account: AccountGateway,
    identity: Identity,
    scope: String,
    id: Uuid,
    surface: Rc<AcpProposalSurface>,
    answers: mpsc::UnboundedSender<Message>,
    _reader: Task<()>,
}

impl Global for ReviewHost {}

impl ReviewHost {
    fn owner(&self) -> Owner<'_> {
        Owner {
            identity: &self.identity,
            scope: &self.scope,
            current: self.account.current(),
        }
    }
}

pub(crate) fn canonical_account(gateway: &str, execution: &ExecutionAuthority, cx: &App) -> Option<AccountGateway> {
    let shell = cx.try_global::<Shell>()?;
    select_account(
        &shell.gateway,
        gateway,
        !shell.windows.is_empty(),
        shell.quitting,
        execution,
    )
}

fn select_account(
    backend: &Arc<dyn Backend>,
    gateway: &str,
    main_open: bool,
    quitting: bool,
    execution: &ExecutionAuthority,
) -> Option<AccountGateway> {
    if quitting || !main_open || backend.url() != gateway {
        return None;
    }
    account_for_read(backend, execution)
}

pub(crate) fn account_read(
    runner: &Rc<CodeRunner>,
    scope: &str,
    account: &Account,
    execution: &ExecutionAuthority,
    sign_in: AccountGateway,
    cx: &mut App,
) {
    let gateway = sign_in.url().to_owned();
    let Some(identity) = sign_in
        .marker()
        .and_then(|marker| Identity::at(&gateway, marker, account))
    else {
        return;
    };
    let host = cx.try_global::<ReviewHost>();
    let read = AccountRead {
        identity: &identity,
        scope,
        same_runner: host.is_some_and(|host| Rc::ptr_eq(&host.runner, runner)),
    };
    if transition(host.map(ReviewHost::owner), Event::AccountRead(Some(read))) == Change::Keep {
        runner.set_acp_proposal_account(account, &gateway, Some((execution.clone(), sign_in)));
        route_changed(cx);
        return;
    }
    withdraw(cx);
    let Some((surface, changes)) = runner.install_acp_proposal_review() else {
        return;
    };
    let surface = Rc::new(surface);
    let id = Uuid::new_v4();
    let (answers, replies) = mpsc::unbounded();
    let reader = listen(id, surface.clone(), changes, replies, cx);
    cx.set_global(ReviewHost {
        runner: runner.clone(),
        account: sign_in.clone(),
        identity,
        scope: scope.to_owned(),
        id,
        surface,
        answers,
        _reader: reader,
    });
    runner.set_acp_proposal_account(account, &gateway, Some((execution.clone(), sign_in)));
}

fn apply(event: Event<'_>, cx: &mut App) {
    if transition(cx.try_global::<ReviewHost>().map(ReviewHost::owner), event) != Change::Withdraw {
        return;
    }
    let host = cx.remove_global::<ReviewHost>();
    host.surface.deactivate();
    host.runner.clear_acp_proposal_account();
    set_review(None, cx);
}

pub(super) fn withdraw(cx: &mut App) {
    apply(Event::Teardown, cx);
}

pub(super) fn revoke_stale(cx: &mut App) {
    apply(Event::CredentialsChanged, cx);
}

pub(super) fn identity_changed(identity: Option<&Identity>, cx: &mut App) {
    apply(Event::IdentityChanged(identity), cx);
}

pub(crate) fn set_runner_scope(runner: &CodeRunner, scope: &str, cx: &mut App) {
    apply(Event::ScopeChanged(scope), cx);
    runner.set_scope(scope);
}

pub(super) fn window_closed(cx: &mut App) {
    apply(
        Event::WindowClosed {
            main_windows_left: super::front(cx).is_some(),
        },
        cx,
    );
    route_changed(cx);
}

fn listen(
    id: Uuid,
    surface: Rc<AcpProposalSurface>,
    changes: mpsc::Receiver<()>,
    replies: mpsc::UnboundedReceiver<Message>,
    cx: &mut App,
) -> Task<()> {
    cx.spawn(async move |cx| {
        let mut pending = None;
        let mut events = stream::select(changes.map(|()| Message::Changed), replies);
        let mut request_id = Uuid::new_v4();
        while let Some(event) = events.next().await {
            let mut refusal = None;
            pending = match event {
                Message::Changed => Pending::load(&*surface).await,
                Message::Answer(id, decision) if id == request_id => {
                    let Some(review) = pending.take() else { continue };
                    match review.answer(&*surface, decision).await {
                        Ok(pending) => pending,
                        Err(conflict) => {
                            refusal = Some((id, conflict));
                            None
                        }
                    }
                }
                Message::Answer(..) => continue,
            };
            request_id = Uuid::new_v4();
            cx.update(|cx| {
                let Some(host) = cx
                    .try_global::<ReviewHost>()
                    .filter(|host| host.id == id && host.account.current())
                else {
                    return;
                };
                let review = pending.as_ref().map(|pending| Review {
                    id: request_id,
                    content: CardContent::new(request_id, pending),
                    account: host.account.clone(),
                    identity: host.identity.clone(),
                    presentation: None,
                });
                if let Some((request, conflict)) = refusal
                    && let Some(active) = current_review(cx).filter(|active| active.id == request)
                    && let Some((_, workspace)) = target_window(&active.identity, &active.content, cx)
                {
                    workspace.update(cx, |workspace, cx| {
                        view::show_save_conflict(workspace, conflict.to_string(), cx)
                    });
                }
                set_review(review, cx);
            });
        }
    })
}

fn set_review(review: Option<Review>, cx: &mut App) {
    let previous = cx.has_global::<Review>().then(|| cx.remove_global::<Review>());
    if let Some(old) = previous {
        if let Some(shown) = old.presentation {
            refresh(shown.window, cx);
        }
        refresh_account(old.identity, cx);
    } else if let Some(review) = &review {
        refresh_account(review.identity.clone(), cx);
    }
    if let Some(review) = review {
        cx.set_global(review);
        route_changed(cx);
    }
}

fn current_review(cx: &App) -> Option<&Review> {
    cx.try_global::<Review>().filter(|review| review.account.current())
}

pub(super) fn window_focused(id: WindowId, cx: &mut App) {
    if let Some((card, _)) = card(id, cx) {
        card.update(cx, |card, _| card.rearm_keys());
    }
    route_changed(cx);
}

pub(crate) fn route_changed(cx: &mut App) {
    if cx.has_global::<Review>() {
        cx.defer(route);
    }
}

fn route(cx: &mut App) {
    let Some(review) = current_review(cx) else {
        return;
    };
    let target = target_window(&review.identity, &review.content, cx);
    if review.presentation.as_ref().map(|shown| shown.window) == target.as_ref().map(|open| open.0) {
        return;
    }
    let id = review.id;
    let content = review.content.clone();
    if let Some(shown) = cx.global_mut::<Review>().presentation.take() {
        refresh(shown.window, cx);
    }
    if let Some((window, workspace)) = target {
        let input = view::input(workspace.read(cx));
        let entity = cx.new(|cx| ReviewCard::new(id, content, input, cx));
        cx.global_mut::<Review>().presentation = Some(Presentation { window, entity });
        refresh(window, cx);
    }
}

fn target_window(identity: &Identity, content: &CardContent, cx: &App) -> Option<(WindowId, Entity<Workspace>)> {
    let shell = cx.global::<Shell>();
    let open = |id| shell.windows.iter().find(|open| open.window.window_id() == id);
    let id = shell.order.latest_matching(|id| {
        open(id).is_some_and(|open| {
            let workspace = open.workspace.read(cx);
            (content.retry_without_origin()
                || content
                    .origin
                    .as_deref()
                    .is_some_and(|origin| view::session(workspace) == Some(origin)))
                && view::identity(workspace, cx).as_ref() == Some(identity)
        })
    })?;
    Some((id, open(id)?.workspace.clone()))
}

fn refresh_account(identity: Identity, cx: &mut App) {
    let windows = cx
        .global::<Shell>()
        .windows
        .iter()
        .map(|open| open.workspace.clone())
        .collect::<Vec<_>>();
    cx.defer(move |cx| {
        for workspace in windows {
            if view::identity(workspace.read(cx), cx).as_ref() == Some(&identity) {
                workspace.update(cx, |_, cx| cx.notify());
            }
        }
    });
}

fn refresh(window: WindowId, cx: &mut App) {
    if let Some(workspace) = cx
        .global::<Shell>()
        .windows
        .iter()
        .find(|open| open.window.window_id() == window)
        .map(|open| open.workspace.clone())
    {
        cx.defer(move |cx| workspace.update(cx, |_, cx| cx.notify()));
    }
}

pub(crate) fn card(window: WindowId, cx: &App) -> Option<(Entity<ReviewCard>, &CardContent)> {
    let review = current_review(cx)?;
    let shown = review.presentation.as_ref()?;
    (shown.window == window).then(|| (shown.entity.clone(), &review.content))
}

/// A pending review belongs to the account and session even when no window shows its card.
pub(crate) fn needs_review(workspace: &Workspace, session: &str, cx: &App) -> bool {
    cx.try_global::<Review>().is_some_and(|review| {
        review.content.origin.as_deref() == Some(session)
            && review.account.current()
            && view::identity(workspace, cx).as_ref() == Some(&review.identity)
    })
}

pub(crate) fn answer(id: Uuid, entity: EntityId, window: WindowId, decision: Decision, cx: &App) -> bool {
    let Some(host) = cx.try_global::<ReviewHost>().filter(|host| host.account.current()) else {
        return false;
    };
    let Some(review) = current_review(cx) else {
        return false;
    };
    let Some(shown) = &review.presentation else {
        return false;
    };
    (review.id, shown.window, shown.entity.entity_id()) == (id, window, entity)
        && host.answers.unbounded_send(Message::Answer(id, decision)).is_ok()
}

#[cfg(test)]
pub(crate) fn show_test_card(workspace: &Workspace, account: AccountGateway, cx: &mut App) {
    let id = Uuid::new_v4();
    let mut content = CardContent::test_ready(id);
    content.origin = view::session(workspace).map(str::to_owned);
    set_review(
        Some(Review {
            id,
            content,
            identity: view::identity(workspace, cx).expect("the proposing account"),
            account,
            presentation: None,
        }),
        cx,
    );
}

#[cfg(test)]
pub(crate) fn clear_test_card(cx: &mut App) {
    set_review(None, cx);
}
