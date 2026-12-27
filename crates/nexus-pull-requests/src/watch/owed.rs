//! What needed fixing while a session's switch was off, so that its agent was not told. A person who turns the switch on
//! wants the agent to fix it: what is still true then goes to the agent, once.
//!
//! An app that hears `agentTold: false` with its switch on may send the same news itself, at the same moment. Both use
//! one key ([`key`]), and the session's log takes a key once. A message without that key counts too, when it names the
//! pull request and the check ([`names`]): an older app's, or the person's own.

use super::*;

/// News that the agent was not told. Checks are kept apart from the rest: an app sends only those.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Owed {
    url: String,
    /// When the watch read it (ms since the epoch).
    at: i64,
    key: String,
    news: News,
}

/// The idempotency key of a message that tells the agent `news` of the pull request `url`: `pullRequestNews`, the
/// pull request's link, and the link of each failed check (its name, without a link) in order, one on each line. An app
/// makes the same one from `pullRequestNews`, as docs/protocol says.
fn key(url: &str, news: &News) -> String {
    let mut parts: Vec<&str> = news
        .failed
        .iter()
        .map(|check| check.url.as_deref().unwrap_or(&check.name))
        .chain(news.reviews.iter().map(|review| review.id.as_str()))
        .chain(news.conflict.then_some("conflicts"))
        .collect();
    parts.sort_unstable();
    format!("pullRequestNews\n{url}\n{}", parts.join("\n"))
}

/// Keeps what of `heard` needs fixing, for when the switch is turned on.
pub(super) fn keep(shell: &impl Shell, thread_id: &str, status: &PullRequestStatus, heard: &News) {
    let checks = News {
        failed: heard.failed.clone(),
        ..News::default()
    };
    let rest = News {
        reviews: heard.reviews.clone(),
        conflict: heard.conflict,
        ..News::default()
    };
    let at = nexus_workbench::now_ms();
    let new = [checks, rest].into_iter().filter(News::for_person).map(|news| Owed {
        url: status.url.clone(),
        at,
        key: key(&status.url, &news),
        news,
    });
    if let Some(mut registry) = registry(shell) {
        registry.owed.entry(thread_id.to_string()).or_default().extend(new);
    }
}

/// The person sent the agent all that is wrong with the pull request the session shows.
pub(super) fn sent(shell: &impl Shell, thread_id: &str) {
    let Some(mut registry) = registry(shell) else { return };
    let registry = &mut *registry;
    let shown = registry.states.get(thread_id).and_then(|state| state.status.as_ref());
    if let (Some(shown), Some(owed)) = (shown, registry.owed.get_mut(thread_id)) {
        owed.retain(|owed| owed.url != shown.url);
    }
}

/// The switch sent the agent a message on `status`, which lists every failed check and the conflict ([`to_fix`]).
pub(super) fn listed(shell: &impl Shell, thread_id: &str, status: &PullRequestStatus) {
    let Some(mut registry) = registry(shell) else { return };
    let Some(owed) = registry.owed.get_mut(thread_id) else {
        return;
    };
    owed.retain_mut(|owed| {
        if owed.url == status.url {
            owed.news.failed.clear();
            owed.news.conflict = false;
        }
        owed.news.for_person()
    });
}

/// Drops what is no longer true. A new push or a rerun gives a check another link, so one that failed before is gone.
fn still(owed: &mut Owed, status: &PullRequestStatus) -> bool {
    let news = &mut owed.news;
    news.failed
        .retain(|check| failing(status).any(|now| check_key(now) == check_key(check)));
    news.reviews
        .retain(|review| changes_requested(status).any(|now| now.id == review.id));
    // While the host works the conflict out again, after a push, the last answer stands.
    news.conflict &= status.mergeable != "MERGEABLE";
    status.state == "OPEN" && news.for_person()
}

/// Whether `message` tells of `check` on the pull request `url`: by the check's link, or by its name as code.
fn names(message: &str, url: &str, check: &Check) -> bool {
    let link = check.url.as_ref().is_some_and(|link| message.contains(link));
    link || (message.contains(url) && message.contains(&format!("`{}`", check.name)))
}

/// After a read of `status`: with the switch on, what the agent was not told and is still true goes to it.
pub(super) async fn send(shell: &impl Shell, session: &ThreadSummary, status: &PullRequestStatus) {
    let owed: Vec<Owed> = {
        let Some(mut registry) = registry(shell) else { return };
        let Some(all) = registry.owed.get_mut(&session.id) else {
            return;
        };
        all.retain_mut(|owed| owed.url != status.url || still(owed, status));
        let here = all.iter().filter(|owed| owed.url == status.url).cloned().collect();
        if all.is_empty() {
            registry.owed.remove(&session.id);
        }
        here
    };
    let Some(first) = owed.iter().map(|owed| owed.at).min() else {
        return;
    };
    if !auto_wake(shell, &session.id).on || session.dormant() {
        return;
    }
    let written = shell.written_since(&session.id, first);
    for one in owed {
        if one.news.conflict && status.mergeable != "CONFLICTING" {
            // Not known yet: the next read says.
            continue;
        }
        let mut news = one.news.clone();
        news.failed
            .retain(|check| !written.iter().any(|message| names(message, &one.url, check)));
        let (failed, reviews): (Vec<_>, Vec<_>) = (news.failed.iter().collect(), news.reviews.iter().collect());
        if let Some(text) = needs_work(status, &failed, &reviews, news.conflict)
            && let Err(error) = shell.queue_once(&session.id, &text, &one.key).await
        {
            // It is kept: the next read tries again.
            eprintln!("nexus-desktop: pull request watch: {error}");
            continue;
        }
        if let Some(mut registry) = registry(shell)
            && let Some(all) = registry.owed.get_mut(&session.id)
        {
            all.retain(|kept| kept.key != one.key);
        }
        change(shell, &session.id, |state| state.needs_you = false);
    }
}
