//! The rules for the messages of one session, as a plain function: what the session is doing now, plus one thing that
//! happened, gives what it does next and a list of [`Action`]s. It has no lock, clock, file or process. The caller does
//! the actions, in order, and tells [`Queue::step`] what came of them.
//!
//! What it promises (`tests.rs` checks each with thousands of random orders):
//!
//! - A message is in one place: it waits in the line, it is with the agent, or the person took it back.
//! - The agent gets a message once. A message goes out again only when the agent refused it, or ended before it read it.
//! - A stop ends the turn, also when the agent ignores it: a timer closes the run, and a second one kills it.
//! - After a stop, what waited waits, until the person sends it, lets it go or takes it back.
//! - A question stays open until the person answers it or it is said to be over.
//!
//! There is one line. A message for the turn under way ("Send now") leaves it for the agent at once. Everything else
//! waits in it, also while the agent starts or stops and while the last turn's checkpoint is written.
//!
//! The engine does not use this yet: its queue is `LiveState::turns` and `LiveState::unsent`.
//!
//! The words of a message are not here: the session's log has them, by the message's number.

use std::collections::VecDeque;

/// A message's number: its `User` event in the session's log.
pub(crate) type Seq = i64;

/// A question or a permission the agent waits on.
pub(crate) type QuestionId = u64;

/// One thing that happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Input {
    /// The person sent a message, new to the queue. `join`: for the turn under way, when there is one.
    Send {
        seq: Seq,
        join: bool,
    },
    /// The person takes back a message that waits.
    Cancel(Seq),
    /// The person starts to rewrite a message that waits (`true`), or is done (`false`).
    Rewrite(Seq, bool),
    /// The person moves a message that waits to just before another one, or to the end.
    Move {
        seq: Seq,
        before: Option<Seq>,
    },
    /// The person sends a message that waits now. What a stop held may go again, after it.
    SendNow(Seq),
    /// The person lets one message go that a stop held.
    Release(Seq),
    /// The person stops the turn.
    StopTurn,
    /// The person answers a question.
    Answer(QuestionId),
    /// The agent process must end. `person`: the person asked, so what waits stays. Otherwise (it idled, or its settings
    /// changed) the next run takes what waits.
    StopRun {
        person: bool,
    },

    /// The agent started and takes messages.
    RunReady,
    /// The agent process is gone, and all it said was handled before this.
    RunEnded,
    /// The agent began a turn: for the message it answers, or by itself.
    TurnOpened(Option<Seq>),
    TurnEnded(Outcome),
    /// The agent took a message into the turn under way.
    Read(Seq),
    /// The agent did not take a message into the turn under way.
    Refused(Seq),
    Asked(QuestionId),
    /// The agent no longer waits for this answer.
    Withdrawn(QuestionId),

    /// This checkpoint is written, or will never be.
    CheckpointWritten(u64),
    /// The time of [`Action::StartTimer`] is over.
    TimerFired(Timer),
}

/// What the caller does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Start the agent process, then say [`Input::RunReady`], or [`Input::RunEnded`] when it could not start.
    StartRun,
    /// Give the agent this message as a new turn.
    Give(Seq),
    /// Give the agent this message for the turn under way.
    Join(Seq),
    /// Ask the agent to end its turn.
    Interrupt,
    /// Ask the agent process to end.
    CloseRun,
    /// End the agent process.
    KillRun,
    StartTimer(Timer),
    /// Record the end of the turn under way.
    EndTurn(Outcome),
    /// Keep the files as the turn left them, then say [`Input::CheckpointWritten`].
    WriteCheckpoint(u64),
    ShowQuestion(QuestionId),
    TellAnswer(QuestionId),
    /// Say that a question is over with no answer.
    ExpireQuestion(QuestionId),
    /// The line changed: tell the apps ([`Queue::line`]).
    ShowLine,
    /// The person's change came too late: the message does not wait any more.
    NotWaiting(Seq),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    Completed,
    Failed,
    Stopped,
}

/// Each timer names what it was started for, so one that fires late does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Timer {
    /// The agent has this long to end its turn after a stop.
    TurnStop(u64),
    /// The process has this long to end by itself.
    RunStop(u64),
    /// The turn ended before the agent said if it took each message for it. The line waits this long for that.
    Receipt(u64),
}

/// What a session does after a stopped or a failed turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AfterStop {
    /// What waits waits: the person reads the answer first.
    Hold,
    /// The next message goes.
    GoOn,
}

/// A message that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) seq: Seq,
    /// The person rewrites it. The whole line waits, so the old words never go out and the order stays.
    pub(crate) rewriting: bool,
    /// A stop holds it. Messages sent later pass it.
    pub(crate) held: bool,
    /// The person pressed Send now: it goes next, also while they rewrite another one.
    now: bool,
    /// It was on its way and came back, so it goes before the messages that never left.
    returned: bool,
}

impl Waiting {
    fn new(seq: Seq) -> Self {
        Self {
            seq,
            rewriting: false,
            held: false,
            now: false,
            returned: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Off,
    Starting,
    Ready,
    /// `person`: the person asked for the end. `timer`: kills it when it does not end by itself.
    Stopping {
        person: bool,
        timer: u64,
    },
}

/// A message sent into the turn under way. The agent has not said if it took it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Joining {
    seq: Seq,
    /// The line no longer waits for the agent's word ([`Timer::Receipt`]).
    overdue: bool,
}

/// One session's messages, turn, stop and questions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Queue {
    after_stop: AfterStop,
    run: Run,
    /// The messages that wait, the next one first.
    line: VecDeque<Waiting>,
    /// The message the agent was given as a turn, until it opens that turn.
    given: Option<Seq>,
    joining: Vec<Joining>,
    /// The timer that waits for the agent's word on `joining`, once their turn ended.
    receipt: Option<u64>,
    /// The turn the agent works on.
    in_turn: bool,
    /// The person asked for the end of what the agent does now, and the agent has not ended it. The timer of that stop.
    stopping: Option<u64>,
    /// The person stopped, and has not sent anything on since: a message that comes back waits too.
    stopped: bool,
    /// Open questions, and whether each ends with the turn under way.
    questions: Vec<(QuestionId, bool)>,
    /// The newest checkpoint, until it is written. No message starts a turn before that.
    checkpoint: Option<u64>,
    /// Numbers the timers and the checkpoints.
    counter: u64,
}

impl Queue {
    pub(crate) fn new(after_stop: AfterStop) -> Self {
        Self {
            after_stop,
            run: Run::Off,
            line: VecDeque::new(),
            given: None,
            joining: Vec::new(),
            receipt: None,
            in_turn: false,
            stopping: None,
            stopped: false,
            questions: Vec::new(),
            checkpoint: None,
            counter: 0,
        }
    }

    /// The messages that wait, the next one first.
    pub(crate) fn line(&self) -> impl Iterator<Item = &Waiting> {
        self.line.iter()
    }

    pub(crate) fn questions(&self) -> impl Iterator<Item = QuestionId> {
        self.questions.iter().map(|(id, _)| *id)
    }

    /// The agent works on a turn, or was given a message to start one.
    pub(crate) fn busy(&self) -> bool {
        self.in_turn || self.given.is_some()
    }

    /// Takes one `input`: the session after it, and what to do, in order.
    pub(crate) fn step(mut self, input: Input) -> (Self, Vec<Action>) {
        let before = self.line.clone();
        let mut actions = Vec::new();
        self.take(input, &mut actions);
        self.go_on(&mut actions);
        if self.line != before {
            actions.push(Action::ShowLine);
        }
        (self, actions)
    }

    fn take(&mut self, input: Input, actions: &mut Vec<Action>) {
        match input {
            Input::Send { seq, join } => {
                if join && self.joins() {
                    self.join(seq, actions);
                } else {
                    self.line.push_back(Waiting::new(seq));
                }
            }
            Input::Cancel(seq) => {
                if let Some(at) = self.place(seq, actions) {
                    self.line.remove(at);
                }
            }
            Input::Rewrite(seq, on) => {
                if let Some(at) = self.place(seq, actions) {
                    self.line[at].rewriting = on;
                    self.line[at].now &= !on;
                }
            }
            Input::Move { seq, before } => self.move_before(seq, before, actions),
            Input::SendNow(seq) => self.send_now(seq, actions),
            Input::Release(seq) => {
                if let Some(at) = self.place(seq, actions) {
                    self.line[at].held = false;
                }
            }
            Input::StopTurn => self.stop_turn(actions),
            Input::StopRun { person } => self.stop_run(person, actions),
            Input::Answer(id) => {
                // The answer of a run on its way out reaches nobody. The question expires with the run.
                if self.run == Run::Ready && self.close_question(id) {
                    actions.push(Action::TellAnswer(id));
                }
            }
            Input::RunReady => {
                if self.run == Run::Starting {
                    self.run = Run::Ready;
                }
            }
            Input::RunEnded => self.run_ended(actions),
            Input::TurnOpened(message) => self.turn_opened(message, actions),
            Input::TurnEnded(outcome) => self.turn_ended(outcome, actions),
            Input::Read(seq) => self.joining.retain(|joining| joining.seq != seq),
            Input::Refused(seq) => {
                if self.joining.iter().any(|joining| joining.seq == seq) {
                    self.joining.retain(|joining| joining.seq != seq);
                    self.put_back(seq);
                }
            }
            Input::Asked(id) => {
                self.questions.push((id, self.in_turn));
                actions.push(Action::ShowQuestion(id));
            }
            Input::Withdrawn(id) => {
                if self.close_question(id) {
                    actions.push(Action::ExpireQuestion(id));
                }
            }
            Input::CheckpointWritten(id) => {
                self.checkpoint.take_if(|newest| *newest == id);
            }
            Input::TimerFired(timer) => self.timer_fired(timer, actions),
        }
    }

    /// Starts what may start now. Each input ends here, so nothing waits for an event that has already come.
    fn go_on(&mut self, actions: &mut Vec<Action>) {
        let waits_for_the_agent = self.busy() || self.joining.iter().any(|joining| !joining.overdue);
        if waits_for_the_agent || self.checkpoint.is_some() {
            return;
        }
        let Some(at) = self.next() else {
            return;
        };
        match self.run {
            Run::Off => {
                self.run = Run::Starting;
                actions.push(Action::StartRun);
            }
            Run::Ready => {
                if let Some(message) = self.line.remove(at) {
                    self.given = Some(message.seq);
                    self.stopped = false;
                    actions.push(Action::Give(message.seq));
                }
            }
            Run::Starting | Run::Stopping { .. } => {}
        }
    }

    /// The place of the message that goes next.
    fn next(&self) -> Option<usize> {
        if let Some(at) = self.line.iter().position(|message| message.now) {
            return Some(at);
        }
        if self.line.iter().any(|message| message.rewriting) {
            return None;
        }
        self.line.iter().position(|message| !message.held)
    }

    /// Whether a message can go into the turn under way.
    fn joins(&self) -> bool {
        self.run == Run::Ready && self.in_turn && self.given.is_none() && self.stopping.is_none()
    }

    fn join(&mut self, seq: Seq, actions: &mut Vec<Action>) {
        self.joining.push(Joining { seq, overdue: false });
        actions.push(Action::Join(seq));
    }

    /// The place of `seq` in the line. None when it left: the person hears so.
    fn place(&self, seq: Seq, actions: &mut Vec<Action>) -> Option<usize> {
        let at = self.line.iter().position(|message| message.seq == seq);
        if at.is_none() {
            actions.push(Action::NotWaiting(seq));
        }
        at
    }

    fn move_before(&mut self, seq: Seq, before: Option<Seq>, actions: &mut Vec<Action>) {
        if before == Some(seq) {
            return;
        }
        // Both places first: a move that cannot be done changes nothing.
        let Some(from) = self.place(seq, actions) else {
            return;
        };
        if let Some(before) = before
            && self.place(before, actions).is_none()
        {
            return;
        }
        let Some(message) = self.line.remove(from) else {
            return;
        };
        let to = before.and_then(|before| self.line.iter().position(|message| message.seq == before));
        self.line.insert(to.unwrap_or(self.line.len()), message);
    }

    fn send_now(&mut self, seq: Seq, actions: &mut Vec<Action>) {
        let Some(at) = self.place(seq, actions) else {
            return;
        };
        self.stopped = false;
        for message in &mut self.line {
            message.held = false;
        }
        if self.joins() {
            self.line.remove(at);
            self.join(seq, actions);
        } else if let Some(mut message) = self.line.remove(at) {
            message.rewriting = false;
            message.now = true;
            // Behind the ones the person sent now before it.
            let to = self.line.iter().take_while(|message| message.now).count();
            self.line.insert(to, message);
        }
    }

    /// Puts a message back that was on its way: before the ones that never left, behind the ones that came back first.
    fn put_back(&mut self, seq: Seq) {
        let to = self.line.iter().take_while(|message| message.returned).count();
        let message = Waiting {
            returned: true,
            held: self.stopped,
            ..Waiting::new(seq)
        };
        self.line.insert(to, message);
    }

    /// What waits now waits for the person.
    fn hold_line(&mut self) {
        self.stopped = true;
        for message in &mut self.line {
            message.held = true;
            message.now = false;
        }
    }

    fn stop_turn(&mut self, actions: &mut Vec<Action>) {
        if self.run == Run::Starting {
            // The agent has nothing yet: the launch is what the person stops.
            return self.stop_run(true, actions);
        }
        if self.after_stop == AfterStop::Hold {
            self.hold_line();
        }
        if self.run != Run::Ready || !self.busy() || self.stopping.is_some() {
            return;
        }
        // A message the agent has not opened a turn for yet: an interrupt sent now would find no turn (`turn_opened`).
        if self.in_turn {
            actions.push(Action::Interrupt);
        }
        let timer = self.number();
        self.stopping = Some(timer);
        actions.push(Action::StartTimer(Timer::TurnStop(timer)));
    }

    fn stop_run(&mut self, person: bool, actions: &mut Vec<Action>) {
        if person && self.run != Run::Off {
            self.hold_line();
        }
        match &mut self.run {
            Run::Off => {}
            Run::Stopping { person: asked, .. } => *asked |= person,
            Run::Starting | Run::Ready => {
                let timer = self.number();
                self.run = Run::Stopping { person, timer };
                actions.push(Action::CloseRun);
                actions.push(Action::StartTimer(Timer::RunStop(timer)));
            }
        }
    }

    fn timer_fired(&mut self, timer: Timer, actions: &mut Vec<Action>) {
        match timer {
            Timer::TurnStop(id) => {
                if self.stopping == Some(id) {
                    self.stop_run(true, actions);
                }
            }
            Timer::RunStop(id) => {
                if matches!(self.run, Run::Stopping { timer, .. } if timer == id) {
                    actions.push(Action::KillRun);
                }
            }
            Timer::Receipt(id) => {
                if self.receipt.take_if(|receipt| *receipt == id).is_some() {
                    for joining in &mut self.joining {
                        joining.overdue = true;
                    }
                }
            }
        }
    }

    /// A new number for a timer or a checkpoint.
    fn number(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }

    fn turn_opened(&mut self, message: Option<Seq>, actions: &mut Vec<Action>) {
        if self.in_turn {
            // Its end never came.
            self.end_turn(Outcome::Completed, actions);
        }
        self.in_turn = true;
        self.given.take_if(|given| Some(*given) == message);
        self.joining.retain(|joining| Some(joining.seq) != message);
        if self.stopping.is_some() && self.run == Run::Ready {
            actions.push(Action::Interrupt);
        }
    }

    fn turn_ended(&mut self, outcome: Outcome, actions: &mut Vec<Action>) {
        if !self.in_turn {
            return;
        }
        let outcome = if self.stopping.is_some() {
            Outcome::Stopped
        } else {
            outcome
        };
        // A stop held the line when the person pressed it. What came since goes.
        if outcome == Outcome::Failed && self.after_stop == AfterStop::Hold {
            self.hold_line();
        }
        self.end_turn(outcome, actions);
        if self.joining.iter().any(|joining| !joining.overdue) {
            let timer = self.number();
            self.receipt = Some(timer);
            actions.push(Action::StartTimer(Timer::Receipt(timer)));
        }
    }

    fn end_turn(&mut self, outcome: Outcome, actions: &mut Vec<Action>) {
        self.in_turn = false;
        // The stop goes on for a message the agent was given and has not opened a turn for.
        self.stopping.take_if(|_| self.given.is_none());
        for (id, _) in self.questions.extract_if(.., |(_, in_turn)| *in_turn) {
            actions.push(Action::ExpireQuestion(id));
        }
        actions.push(Action::EndTurn(outcome));
        let checkpoint = self.number();
        self.checkpoint = Some(checkpoint);
        actions.push(Action::WriteCheckpoint(checkpoint));
    }

    fn run_ended(&mut self, actions: &mut Vec<Action>) {
        if self.run == Run::Off {
            return;
        }
        // Nobody asked for it: the person reads what happened before anything else goes.
        if !matches!(self.run, Run::Stopping { .. }) {
            self.hold_line();
        }
        let asked = matches!(self.run, Run::Stopping { .. }) || self.stopping.is_some();
        self.run = Run::Off;
        self.stopping = None;
        self.receipt = None;
        // The agent never read these. They come back in the order they went out.
        let given = self.given.take();
        let joining = std::mem::take(&mut self.joining);
        for seq in given.into_iter().chain(joining.into_iter().map(|joining| joining.seq)) {
            self.put_back(seq);
        }
        if self.in_turn {
            self.end_turn(if asked { Outcome::Stopped } else { Outcome::Failed }, actions);
        }
        for (id, _) in std::mem::take(&mut self.questions) {
            actions.push(Action::ExpireQuestion(id));
        }
    }

    fn close_question(&mut self, id: QuestionId) -> bool {
        let open = self.questions.len();
        self.questions.retain(|(question, _)| *question != id);
        self.questions.len() < open
    }
}

#[cfg(test)]
mod tests;
