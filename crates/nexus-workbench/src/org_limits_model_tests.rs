//! A model of the organization's limits: a small state machine, and a search of every state it can reach.
//!
//! The state is the limits, and one session and one subsession of it, each with the mode it is saved in and the mode
//! its agent runs in. The moves are the ways a session starts or changes: a person, an agent, a schedule or a restart.
//! Every move decides with the functions the workbench itself calls, so a change to a rule is a change to the model.
//!
//! Two properties hold in every state:
//!
//! - **L1: no running agent is above the limit.**
//! - **L2: only allowed agents run.**
//!
//! The search has no limit on the number of moves: it stops when no move leads to a new state. `each_check_is_needed`
//! takes one check away at a time, and the search then has to find a way past the limit.
//!
//! What it leaves out: a mode an agent has been told and not yet accepted, and a tree deeper than two. A deeper session
//! starts under the lowest mode above it, as the subsession here does. `tests/org_limits.rs` makes the same moves on the
//! real workbench.

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use super::*;
use crate::harness::harness;
use PermissionMode::{AcceptEdits, Auto, BypassPermissions, Default as Ask, Plan};

const MODES: [PermissionMode; 5] = [Plan, Ask, AcceptEdits, Auto, BypassPermissions];

/// One agent with every mode, one without Auto (when it is built in), and a person's own ACP agent, which has a start
/// of its own and modes Nexus cannot read.
const SECOND: SessionAgent = {
    #[cfg(feature = "opencode")]
    let agent = SessionAgent::Opencode;
    #[cfg(not(feature = "opencode"))]
    let agent = SessionAgent::Codex;
    agent
};
const BUILT_IN: [SessionAgent; 2] = [SessionAgent::Claude, SECOND];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Session {
    agent: SessionAgent,
    saved: PermissionMode,
    /// The mode its agent runs in. None: no agent process.
    running: Option<PermissionMode>,
}

impl Hash for Session {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (
            self.agent.as_str(),
            self.saved.rank(),
            self.running.map(PermissionMode::rank),
        )
            .hash(state);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct State {
    /// An index into [`policies`].
    limits: usize,
    session: Option<Session>,
    subsession: Option<Session>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Which {
    Session,
    Subsession,
}

#[derive(Debug, Clone, Copy)]
enum Move {
    /// The person starts a session.
    New(SessionAgent, PermissionMode),
    /// A schedule or a bot starts one, with nobody to ask.
    Unattended(SessionAgent, PermissionMode),
    /// The person starts a session of their own ACP agent.
    NewCustom,
    /// The running agent starts a subsession.
    Child(SessionAgent, PermissionMode),
    /// Someone writes to a session, which starts its agent when none runs.
    Write(Which),
    /// The person picks a mode, or answers an approval with one.
    Pick(Which, PermissionMode),
    /// The person gives the session to another agent.
    Switch(SessionAgent),
    /// The agent process ends.
    Stop(Which),
    /// Nexus quits and opens again, and reads these limits.
    Restart(usize),
}

/// The checks that hold the properties. The search can run without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Check {
    /// [`OrgLimits::start_mode`], before every built-in agent's process.
    Start,
    /// [`OrgLimits::agent_refusal`], before every custom ACP agent's process.
    CustomStart,
    /// [`OrgLimits::mode_refusal`], before a running agent's mode changes.
    Pick,
}

/// Every highest mode, or none, with every list of allowed agents, or none.
fn policies() -> Vec<OrgLimits> {
    let agents = [BUILT_IN[0], BUILT_IN[1], SessionAgent::Acp];
    let lists = (0..1 << agents.len()).map(|list: usize| {
        let ids = agents.iter().enumerate().filter(|(n, _)| list & (1 << n) != 0);
        OrgLimits::from_agents(ids.map(|(_, agent)| agent.as_str())).0.agents
    });
    let lists: Vec<_> = lists.chain([None]).collect();
    let modes = MODES.map(Some).into_iter().chain([None]);
    modes
        .flat_map(|max_mode| {
            lists.iter().map(move |agents| OrgLimits {
                max_mode,
                agents: *agents,
            })
        })
        .collect()
}

struct Model {
    policies: Vec<OrgLimits>,
    without: Option<Check>,
}

impl Model {
    fn checks(&self, check: Check) -> bool {
        self.without != Some(check)
    }

    fn moves(&self) -> Vec<Move> {
        let each = |make: fn(SessionAgent, PermissionMode) -> Move| {
            BUILT_IN
                .into_iter()
                .flat_map(move |agent| MODES.map(|mode| make(agent, mode)))
        };
        let which = [Which::Session, Which::Subsession];
        each(Move::New)
            .chain(each(Move::Unattended))
            .chain(each(Move::Child))
            .chain([Move::NewCustom])
            .chain(which.map(Move::Write))
            .chain(which.map(Move::Stop))
            .chain(
                which
                    .into_iter()
                    .flat_map(|which| MODES.map(|mode| Move::Pick(which, mode))),
            )
            .chain(BUILT_IN.map(Move::Switch))
            .chain((0..self.policies.len()).map(Move::Restart))
            .collect()
    }

    /// `session` with its agent running, as `Workbench::start` and the custom agents' own start launch it. `above`: the
    /// mode of the session it runs under. None when the start is refused.
    fn started(&self, limits: &OrgLimits, session: Session, above: Option<PermissionMode>) -> Option<Session> {
        if session.agent == SessionAgent::Acp {
            if self.checks(Check::CustomStart) && limits.agent_refusal(session.agent).is_some() {
                return None;
            }
            // Its own settings decide, so it may do anything.
            return Some(Session {
                running: Some(BypassPermissions),
                ..session
            });
        }
        let mut mode = session.saved;
        if self.checks(Check::Start) {
            mode = limits
                .start_mode(session.agent, mode, above.as_ref().map(std::slice::from_ref))
                .ok()?;
        }
        Some(Session {
            saved: mode,
            running: Some(mode),
            ..session
        })
    }

    /// The state after `step`, or None when it is refused or changes nothing here.
    fn next(&self, state: State, step: Move) -> Option<State> {
        let limits = &self.policies[state.limits];
        match step {
            Move::New(agent, mode) => {
                let refused = limits.mode_refusal(mode).is_some()
                    || limits.agent_refusal(agent).is_some()
                    || driver::check_mode(agent, mode, None).is_err();
                (state.session.is_none() && !refused).then_some(())?;
                let new = Session {
                    agent,
                    saved: mode,
                    running: None,
                };
                Some(State {
                    session: Some(self.started(limits, new, None)?),
                    ..state
                })
            }
            Move::Unattended(agent, mode) => {
                driver::check_mode(agent, mode, None).ok()?;
                self.next(state, Move::New(agent, limits.lowered(agent, mode).ok()?))
            }
            Move::NewCustom => {
                state.session.is_none().then_some(())?;
                let new = Session {
                    agent: SessionAgent::Acp,
                    saved: Ask,
                    running: None,
                };
                Some(State {
                    session: Some(self.started(limits, new, None)?),
                    ..state
                })
            }
            Move::Child(agent, asked) => {
                let parent = state.session.filter(|parent| parent.agent != SessionAgent::Acp)?;
                let ceiling = parent.running?;
                let mode = asked.lower(ceiling);
                let refused = limits.agent_refusal(agent).is_some()
                    || crate::linked::mode_refusal(agent, mode, ceiling).is_some();
                (state.subsession.is_none() && !refused).then_some(())?;
                let new = Session {
                    agent,
                    saved: mode,
                    running: None,
                };
                Some(State {
                    subsession: Some(self.started(limits, new, Some(parent.saved))?),
                    ..state
                })
            }
            Move::Write(Which::Session) => {
                let session = state.session.filter(|session| session.running.is_none())?;
                Some(State {
                    session: Some(self.started(limits, session, None)?),
                    ..state
                })
            }
            Move::Write(Which::Subsession) => {
                let session = state.subsession.filter(|session| session.running.is_none())?;
                let above = state.session.map(|parent| parent.saved);
                Some(State {
                    subsession: Some(self.started(limits, session, above)?),
                    ..state
                })
            }
            Move::Pick(which, mode) => self.picked(limits, state, which, mode),
            Move::Switch(agent) => {
                let session = state.session.filter(|session| session.agent != SessionAgent::Acp)?;
                limits.agent_refusal(agent).is_none().then_some(())?;
                Some(State {
                    session: Some(Session {
                        agent,
                        running: None,
                        ..session
                    }),
                    subsession: state.subsession.map(stopped),
                    ..state
                })
            }
            Move::Stop(Which::Session) => Some(State {
                session: state.session.map(stopped),
                ..state
            }),
            Move::Stop(Which::Subsession) => Some(State {
                subsession: state.subsession.map(stopped),
                ..state
            }),
            Move::Restart(limits) => Some(State {
                limits,
                session: state.session.map(stopped),
                subsession: state.subsession.map(stopped),
            }),
        }
    }

    /// `Workbench::check_mode` and `update`, then `lower_descendants`.
    fn picked(&self, limits: &OrgLimits, state: State, which: Which, mode: PermissionMode) -> Option<State> {
        if self.checks(Check::Pick) && limits.mode_refusal(mode).is_some() {
            return None;
        }
        let set = |session: Session| {
            driver::check_mode(session.agent, mode, None).ok()?;
            let restarts = |started| harness(session.agent).mode_change_requires_restart(started, mode);
            // The running agent refuses a mode it can take only at a start.
            (!session.running.is_some_and(restarts)).then_some(Session {
                saved: mode,
                running: session.running.map(|_| mode),
                ..session
            })
        };
        if which == Which::Subsession {
            let above = state.session?.saved;
            (mode.rank() <= above.rank()).then_some(())?;
            return Some(State {
                subsession: Some(set(state.subsession?)?),
                ..state
            });
        }
        let lowered = |child: Session| {
            if child.saved.rank() <= mode.rank() {
                return child;
            }
            let Some(&within) = driver::modes_within(child.agent, mode).last() else {
                return stopped(child);
            };
            let restarts = |started| harness(child.agent).mode_change_requires_restart(started, within);
            Session {
                saved: within,
                running: child.running.filter(|started| !restarts(*started)).map(|_| within),
                ..child
            }
        };
        Some(State {
            session: Some(set(state.session?)?),
            subsession: state.subsession.map(lowered),
            ..state
        })
    }

    /// The property `state` breaks, if it breaks one.
    fn broken(&self, state: &State) -> Option<&'static str> {
        let limits = &self.policies[state.limits];
        let running = [state.session, state.subsession].into_iter().flatten();
        for (session, mode) in running.filter_map(|session| Some((session, session.running?))) {
            if limits.max_mode.is_some_and(|max| mode.rank() > max.rank()) {
                return Some("L1");
            }
            if limits.agents.is_some_and(|allowed| !allowed.allows(session.agent)) {
                return Some("L2");
            }
        }
        None
    }

    /// Every state the moves reach, or the first one that breaks a property, with the shortest way to it.
    fn search(&self) -> Result<Vec<State>, String> {
        let moves = self.moves();
        let first = |limits| State {
            limits,
            session: None,
            subsession: None,
        };
        let mut from: HashMap<State, Option<(State, Move)>> = HashMap::new();
        let mut queue = VecDeque::new();
        for state in (0..self.policies.len()).map(first) {
            from.insert(state, None);
            queue.push_back(state);
        }
        while let Some(state) = queue.pop_front() {
            if let Some(property) = self.broken(&state) {
                let mut way = Vec::new();
                let mut at = state;
                while let Some(Some((before, step))) = from.get(&at) {
                    way.insert(0, format!("{step:?}"));
                    at = *before;
                }
                let limits = &self.policies[state.limits];
                return Err(format!(
                    "{property} after {}: {state:?} under {limits:?}",
                    way.join(", ")
                ));
            }
            for step in &moves {
                if let Some(next) = self.next(state, *step)
                    && !from.contains_key(&next)
                {
                    from.insert(next, Some((state, *step)));
                    queue.push_back(next);
                }
            }
        }
        Ok(from.into_keys().collect())
    }
}

fn stopped(session: Session) -> Session {
    Session {
        running: None,
        ..session
    }
}

fn model(without: Option<Check>) -> Model {
    Model {
        policies: policies(),
        without,
    }
}

/// L1 and L2, in every state the moves reach.
#[test]
fn no_reachable_state_runs_an_agent_past_the_limits() {
    let model = model(None);
    let states = model.search().unwrap_or_else(|way| panic!("{way}"));
    println!("{} states, {} policies", states.len(), model.policies.len());
    // The search met what it is for: a session and its subsession both at work, and a session saved above a limit that
    // came later.
    let runs = |session: Option<Session>| session.is_some_and(|session| session.running.is_some());
    assert!(states.iter().any(|state| runs(state.session) && runs(state.subsession)));
    let above = |state: &State| {
        let limits = &model.policies[state.limits];
        state
            .session
            .is_some_and(|session| limits.mode_refusal(session.saved).is_some())
    };
    assert!(states.iter().any(above));
}

/// Without any one of the checks, some order of moves gets an agent past the limits, and the search finds it.
#[test]
fn each_check_is_needed() {
    for check in [Check::Start, Check::CustomStart, Check::Pick] {
        let found = model(Some(check)).search();
        let way = found.expect_err(&format!("nothing gets past the limits without {check:?}"));
        println!("without {check:?}: {way}");
    }
}
