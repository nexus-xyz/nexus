//! How well a session used its prompt cache, for every agent that reports cache reads: Claude Code and Codex.
//! A call that reads its prompt from the cache costs a tenth of the input price or less. A call that misses pays the
//! full price, or more to write the entry again. So the share of input read from the cache sets most of an agent's
//! cost. Only the session's own agent counts: sub-agents keep caches of their own (`prompt_cache.rs` does the same).
//!
//! The report takes the session's events in order, as [`crate::prompt_cache::CacheClock`] does, and keeps:
//! - the input of every call: read from the cache, written to it, or neither ([`CacheReport::hit_share`]);
//! - each miss, with the tokens the call had to send again, its likely cause and what the call cost ([`Miss`]).
//!
//! A call misses when it reads less than half of what it shares with the call before it. It shares at most the
//! smaller of the two prompts. Prompts under [`MIN_CACHED`] tokens are left out: neither provider caches them.
//! The cause is the first of these that happened since the call before, else [`Cause::Unknown`]:
//! the agent switched, the model changed, the conversation was compacted, the session waited longer than the cache
//! lives, the session restarted.
//!
//! Anthropic keeps an entry 5 minutes, or 1 hour when a call wrote 1-hour entries
//! (https://docs.claude.com/en/docs/build-with-claude/prompt-caching). OpenAI keeps one 5 to 10 minutes, so Codex
//! gets the 5-minute rule (https://platform.openai.com/docs/guides/prompt-caching).

use crate::event::{NoticeKind, WbEvent};
use crate::prompt_cache::{FIVE_MINUTES_MS, ONE_HOUR_MS};

/// The smallest prompt either provider caches: 1,024 tokens.
pub const MIN_CACHED: u64 = 1024;

/// Why a call missed the cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// The session moved to another agent, whose provider has no entry for it.
    AgentSwitched,
    /// The model changed: each model keeps its own entries.
    ModelChanged { from: String, to: String },
    /// The conversation was compacted: its prompt is new text.
    Compacted,
    /// The session waited longer than the cache lives.
    Idle { ms: i64 },
    /// The agent's process started again.
    Restarted,
    /// Nothing in the session's events says why, such as a change of tools or of the system prompt.
    Unknown,
}

/// A call that missed the cache.
#[derive(Debug, Clone, PartialEq)]
pub struct Miss {
    /// When the call ended, in ms.
    pub at: i64,
    /// The tokens it shared with the call before but did not read from the cache.
    pub sent_again: u64,
    pub cause: Cause,
    /// What the call cost in USD, as the agent reported it.
    pub cost_usd: f64,
}

/// The session's own calls before the next one, and what happened since.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Last {
    at: i64,
    model: String,
    prompt: u64,
    switched: bool,
    compacted: bool,
    restarted: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CacheReport {
    /// Input tokens read from the cache, written to it, and neither.
    pub read: u64,
    pub written: u64,
    pub uncached: u64,
    pub misses: Vec<Miss>,
    last: Option<Last>,
    /// A call wrote 1-hour entries: the cache lives an hour.
    one_hour: bool,
}

impl CacheReport {
    /// The report after `events`, oldest first, with each event's time in ms.
    pub fn of<'a>(events: impl IntoIterator<Item = (i64, &'a WbEvent)>) -> CacheReport {
        let mut report = CacheReport::default();
        for (at, event) in events {
            report.add(at, event);
        }
        report
    }

    /// Take in one event recorded at `at` ms.
    pub fn add(&mut self, at: i64, event: &WbEvent) {
        match event {
            WbEvent::Usage {
                model,
                input_tokens,
                cache_read_tokens,
                cache_write_tokens,
                cache_writes,
                cost_usd,
                parent: None,
                ..
            } => {
                self.one_hour |= cache_writes.is_some_and(|w| w.one_hour_tokens > 0);
                self.call(
                    at,
                    model,
                    (*input_tokens, *cache_read_tokens, *cache_write_tokens),
                    *cost_usd,
                );
            }
            WbEvent::AgentSwitched { .. } => self.mark(|last| last.switched = true),
            WbEvent::Session { resumed: true, .. } => self.mark(|last| last.restarted = true),
            _ if event.notice_kind() == Some(NoticeKind::Compacted) => self.mark(|last| last.compacted = true),
            _ => {}
        }
    }

    /// The share of the input read from the cache, 0 to 1; None before any input.
    pub fn hit_share(&self) -> Option<f64> {
        let total = self.read + self.written + self.uncached;
        (total > 0).then(|| self.read as f64 / total as f64)
    }

    /// The tokens all misses sent again.
    pub fn sent_again(&self) -> u64 {
        self.misses.iter().map(|miss| miss.sent_again).sum()
    }

    /// What the calls that missed cost in USD, as the agents reported it.
    pub fn missed_cost(&self) -> f64 {
        self.misses.iter().map(|miss| miss.cost_usd).sum()
    }

    fn mark(&mut self, change: impl FnOnce(&mut Last)) {
        if let Some(last) = self.last.as_mut() {
            change(last);
        }
    }

    /// One call of the session's own agent: its input tokens (uncached, read, written) and its cost.
    fn call(&mut self, at: i64, model: &str, (uncached, read, written): (u64, u64, u64), cost_usd: f64) {
        self.read += read;
        self.written += written;
        self.uncached += uncached;
        let prompt = uncached + read + written;
        if let Some(last) = &self.last {
            let shared = last.prompt.min(prompt);
            if shared >= MIN_CACHED && read * 2 < shared {
                self.misses.push(Miss {
                    at,
                    sent_again: shared - read,
                    cause: self.cause(last, at, model),
                    cost_usd,
                });
            }
        }
        self.last = Some(Last {
            at,
            model: model.to_string(),
            prompt,
            ..Last::default()
        });
    }

    fn cause(&self, last: &Last, at: i64, model: &str) -> Cause {
        let lives = if self.one_hour { ONE_HOUR_MS } else { FIVE_MINUTES_MS };
        if last.switched {
            Cause::AgentSwitched
        } else if last.model != model {
            Cause::ModelChanged {
                from: last.model.clone(),
                to: model.to_string(),
            }
        } else if last.compacted {
            Cause::Compacted
        } else if at - last.at > lives {
            Cause::Idle { ms: at - last.at }
        } else if last.restarted {
            Cause::Restarted
        } else {
            Cause::Unknown
        }
    }
}

#[cfg(test)]
#[path = "cache_report_tests.rs"]
mod tests;
