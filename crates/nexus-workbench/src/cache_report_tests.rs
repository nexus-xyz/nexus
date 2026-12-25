//! The report against a model of the prompt cache. The model runs the cache as the providers document it, so it knows
//! which calls missed and why. It writes the events Claude Code and Codex log. [`every_run_of_six_actions`] runs every
//! sequence of six actions and checks that the report, from the events alone, finds the same misses and causes.

use super::*;
use crate::event::{CacheWrites, SessionAgent, Via};

const MINUTE: i64 = 60_000;
/// The tools and system prompt: the start of every prompt, which a compaction keeps.
const SYSTEM: u64 = 1_500;
/// What one turn adds to the conversation.
const TURN: u64 = 3_000;
/// What a compaction leaves of the conversation.
const SUMMARY: u64 = 2_000;
const MODELS: [[&str; 2]; 2] = [["claude-a", "claude-b"], ["gpt-a", "gpt-b"]];

#[derive(Clone, Copy, Debug)]
enum Act {
    /// One model call.
    Turn,
    Wait(i64),
    SwitchModel,
    SwitchAgent,
    Compact,
    /// The agent's process starts again. `keeps`: its prompt starts the same, so the cache still serves it.
    Restart {
        keeps: bool,
    },
    /// The agent's tools change. The cache is lost, and no event says so.
    Tools,
}

const ACTS: [Act; 9] = [
    Act::Turn,
    Act::Wait(MINUTE),
    Act::Wait(10 * MINUTE),
    Act::SwitchModel,
    Act::SwitchAgent,
    Act::Compact,
    Act::Restart { keeps: true },
    Act::Restart { keeps: false },
    Act::Tools,
];

/// A cause without its details, to compare.
fn kind(cause: &Cause) -> &'static str {
    match cause {
        Cause::AgentSwitched => "agent switched",
        Cause::ModelChanged { .. } => "model changed",
        Cause::Compacted => "compacted",
        Cause::Idle { .. } => "idle",
        Cause::Restarted => "restarted",
        Cause::Unknown => "unknown",
    }
}

/// One session's prompt cache, run by the providers' rules.
#[derive(Default)]
struct Model {
    now: i64,
    /// 0: Claude Code, which reports what it writes to the cache. 1: Codex, which reports only what it reads.
    agent: usize,
    model: usize,
    /// The conversation after the system prompt, in tokens.
    conversation: u64,
    /// The last call: its model, its prompt, and when its cache entry ends.
    last: Option<(&'static str, u64, i64)>,
    /// Since the last call.
    switched: bool,
    compacted: bool,
    restarted: bool,
    /// The cache entry is gone (a change of tools, a restart that changed the prompt).
    lost: bool,
    events: Vec<(i64, WbEvent)>,
    /// Each miss: when, and the cause the report must name.
    misses: Vec<(i64, &'static str)>,
    /// Input tokens read, written and neither.
    totals: (u64, u64, u64),
}

impl Model {
    fn act(&mut self, act: Act) {
        let at = self.now;
        match act {
            Act::Turn => self.call(),
            Act::Wait(ms) => self.now += ms,
            Act::SwitchModel => self.model ^= 1,
            Act::SwitchAgent => {
                let agents = [SessionAgent::Claude, SessionAgent::Codex];
                let (from, to) = (agents[self.agent], agents[self.agent ^ 1]);
                self.agent ^= 1;
                self.switched = true;
                let text = String::new();
                self.events.push((
                    at,
                    WbEvent::AgentSwitched {
                        from,
                        to,
                        text,
                        left: None,
                    },
                ));
            }
            Act::Compact => {
                self.conversation = self.conversation.min(SUMMARY);
                self.compacted = true;
                self.events.push((at, NoticeKind::Compacted.notice("Compacted")));
            }
            Act::Restart { keeps } => {
                self.restarted = true;
                self.lost |= !keeps;
                let session = WbEvent::Session {
                    nexus_session_id: None,
                    native_id: None,
                    model: None,
                    via: Via::Nexus,
                    resumed: true,
                };
                self.events.push((at, session));
            }
            Act::Tools => self.lost = true,
        }
    }

    fn call(&mut self) {
        // Each call ends a millisecond after the one before, so each has its own time.
        self.now += 1;
        let at = self.now;
        let model = MODELS[self.agent][self.model];
        self.conversation += TURN;
        let prompt = SYSTEM + self.conversation;
        let read = match self.last {
            None => 0,
            Some((last_model, last_prompt, ends)) => {
                let expired = at > ends;
                let changed = last_model != model;
                let gone = self.switched || changed || expired || self.lost;
                let read = if gone {
                    0
                } else if self.compacted {
                    SYSTEM
                } else {
                    last_prompt
                };
                if gone || self.compacted {
                    let cause = if self.switched {
                        "agent switched"
                    } else if changed {
                        "model changed"
                    } else if self.compacted {
                        "compacted"
                    } else if expired {
                        "idle"
                    } else if self.restarted {
                        "restarted"
                    } else {
                        "unknown"
                    };
                    self.misses.push((at, cause));
                }
                read
            }
        };
        let rest = prompt - read;
        let (uncached, written) = if self.agent == 0 { (0, rest) } else { (rest, 0) };
        self.totals = (self.totals.0 + read, self.totals.1 + written, self.totals.2 + uncached);
        let usage = WbEvent::Usage {
            model: model.into(),
            input_tokens: uncached,
            output_tokens: 100,
            cache_read_tokens: read,
            cache_write_tokens: written,
            cache_writes: (self.agent == 0).then_some(CacheWrites {
                five_minute_tokens: written,
                one_hour_tokens: 0,
            }),
            cost_usd: 0.01,
            parent: None,
        };
        self.events.push((at, usage));
        self.last = Some((model, prompt, at + FIVE_MINUTES_MS));
        (self.switched, self.compacted, self.restarted, self.lost) = (false, false, false, false);
    }
}

#[test]
fn every_run_of_six_actions() {
    const LENGTH: u32 = 6;
    let mut checked = 0;
    for index in 0..ACTS.len().pow(LENGTH) {
        let mut model = Model::default();
        let mut acts = Vec::new();
        let mut rest = index;
        for _ in 0..LENGTH {
            let act = ACTS[rest % ACTS.len()];
            rest /= ACTS.len();
            acts.push(act);
            model.act(act);
        }
        let report = CacheReport::of(model.events.iter().map(|(at, event)| (*at, event)));
        let found: Vec<(i64, &str)> = report.misses.iter().map(|miss| (miss.at, kind(&miss.cause))).collect();
        assert_eq!(found, model.misses, "{acts:?}");
        assert_eq!((report.read, report.written, report.uncached), model.totals, "{acts:?}");
        checked += 1;
    }
    assert_eq!(checked, 531_441);
}

#[test]
fn a_model_change_sends_the_prompt_again() {
    let call = |model: &str, uncached: u64, read: u64, parent: Option<&str>| WbEvent::Usage {
        model: model.into(),
        input_tokens: uncached,
        output_tokens: 50,
        cache_read_tokens: read,
        cache_write_tokens: 0,
        cache_writes: None,
        cost_usd: 0.0,
        parent: parent.map(String::from),
    };
    let events = [
        (0, call("gpt-a", 8_000, 0, None)),
        (1_000, call("gpt-a", 500, 8_000, None)),
        (2_000, call("gpt-b", 9_000, 0, None)),
        // A sub-agent's call keeps its own cache: it does not count.
        (3_000, call("gpt-a", 9_000, 0, Some("t1"))),
    ];
    let report = CacheReport::of(events.iter().map(|(at, event)| (*at, event)));
    assert_eq!(
        report.misses,
        [Miss {
            at: 2_000,
            sent_again: 8_500,
            cause: Cause::ModelChanged {
                from: "gpt-a".into(),
                to: "gpt-b".into(),
            },
            cost_usd: 0.0,
        }]
    );
    assert_eq!(report.hit_share(), Some(8_000.0 / 25_500.0));
}
