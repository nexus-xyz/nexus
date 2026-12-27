//! What waits while an agent stops for a new login ([`crate::new_login`]) and the next one starts: the message that the
//! next agent begins with, and the messages the person rewrites. The run that had them is gone by then, and the next one
//! is not there yet, so they are here:
//!
//! - The person's Stop holds the message, until the next run is registered. From then on that run's own rules hold it.
//! - A message being rewritten never goes. Once the person is done, what waited for it goes.

use std::collections::{HashMap, HashSet};

use crate::{Live, StopReason, Turn, Workbench};

/// The message does not go now: the person stopped the session, or rewrites it. Nothing is said about it.
pub(crate) const HELD: &str = "The message waits for the person.";

/// One session between two agents.
#[derive(Default)]
struct Between {
    /// The message the next agent begins with.
    next: Option<Next>,
    /// The waiting messages the person rewrites.
    rewriting: HashSet<i64>,
}

/// A message, and how often the person saved new words for it since: a send with older words does not go.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Next {
    pub(crate) seq: i64,
    saved: u32,
}

/// The sessions between two agents.
#[derive(Default)]
pub(crate) struct Line(HashMap<String, Between>);

fn between<T>(wb: &Workbench, change: impl FnOnce(&mut HashMap<String, Between>) -> T) -> T {
    let mut line = wb
        .inner
        .kept_line
        .next_login
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let answer = change(&mut line.0);
    line.0
        .retain(|_, between| between.next.is_some() || !between.rewriting.is_empty());
    answer
}

/// The run `live` ended because of `reason`, with `turns` left: what waits for the next agent is kept here.
pub(crate) fn leave(wb: &Workbench, thread_id: &str, live: &Live, reason: Option<StopReason>, turns: &[Turn]) {
    // Both under the run's lock: a Stop finds the message on the run, or here.
    let mut state = live.state();
    let next = state.login.next.take();
    if reason != Some(StopReason::Move) || !state.login.picked {
        return;
    }
    let left = Between {
        next: next.map(|seq| Next { seq, saved: 0 }),
        rewriting: turns
            .iter()
            .filter(|turn| turn.editing)
            .filter_map(|turn| turn.seq)
            .collect(),
    };
    between(wb, |line| line.insert(thread_id.to_owned(), left));
}

/// The person stopped the session: nothing goes to the next agent by itself.
pub(crate) fn hold(wb: &Workbench, thread_id: &str) {
    between(wb, |line| {
        if let Some(between) = line.get_mut(thread_id) {
            between.next = None;
        }
    });
}

/// Whether `next` still goes: no Stop came, and the person neither rewrites it nor saved other words.
pub(crate) fn goes(wb: &Workbench, thread_id: &str, next: Next) -> bool {
    between(wb, |line| {
        line.get(thread_id)
            .is_some_and(|between| between.next == Some(next) && !between.rewriting.contains(&next.seq))
    })
}

/// The next agent has `next`, or refused it.
pub(crate) fn went(wb: &Workbench, thread_id: &str, next: Next) {
    between(wb, |line| {
        if let Some(between) = line.get_mut(thread_id).filter(|between| between.next == Some(next)) {
            between.next = None;
        }
    });
}

/// Sends the message that waits for the next agent, unless the person rewrites it.
pub(crate) fn send(wb: &Workbench, thread_id: &str) {
    let next = between(wb, |line| line.get(thread_id).and_then(|between| between.next));
    if let Some(next) = next.filter(|next| goes(wb, thread_id, *next))
        && let Err(error) = wb.send_kept_as(thread_id, next.seq, Some(next))
    {
        eprintln!("nexus-workbench: {thread_id}: {error}");
    }
}

/// The person rewrites waiting message `seq` (`on`), or no longer. False when the session is not between two agents.
pub(crate) fn rewrite(wb: &Workbench, thread_id: &str, seq: i64, on: bool) -> bool {
    between(wb, |line| {
        let Some(between) = line.get_mut(thread_id) else {
            return false;
        };
        if on {
            between.rewriting.insert(seq);
        } else {
            between.rewriting.remove(&seq);
        }
        true
    })
}

/// The person saved new words for waiting message `seq`: a send with the older ones does not go.
pub(crate) fn saved(wb: &Workbench, thread_id: &str, seq: i64) {
    between(wb, |line| {
        let next = line.get_mut(thread_id).and_then(|between| between.next.as_mut());
        if let Some(next) = next.filter(|next| next.seq == seq) {
            next.saved += 1;
        }
    });
}

/// The person removed waiting message `seq`. The one after it goes in its place.
pub(crate) fn dropped(wb: &Workbench, thread_id: &str, seq: i64) {
    let after = wb
        .kept(thread_id, None)
        .unwrap_or_default()
        .first()
        .map(|kept| kept.seq);
    between(wb, |line| {
        let Some(between) = line.get_mut(thread_id) else {
            return;
        };
        between.rewriting.remove(&seq);
        if between.next.is_some_and(|next| next.seq == seq) {
            between.next = after.map(|seq| Next { seq, saved: 0 });
        }
    });
    send(wb, thread_id);
}

/// The next run took messages `taken` into its own line, which holds them now. Those the person rewrites it left out.
pub(crate) fn taken(wb: &Workbench, thread_id: &str, taken: &[i64]) {
    between(wb, |line| {
        if let Some(between) = line.get_mut(thread_id) {
            between.next = between.next.filter(|next| !taken.contains(&next.seq));
        }
    });
}

/// The message that goes to the next agent, if nothing holds it.
#[cfg(test)]
pub(crate) fn waits(wb: &Workbench, thread_id: &str) -> Option<Next> {
    let next = between(wb, |line| line.get(thread_id).and_then(|between| between.next));
    next.filter(|next| goes(wb, thread_id, *next))
}
