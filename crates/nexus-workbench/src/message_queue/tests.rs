//! The promises of `message_queue.rs`, checked on thousands of random orders of what a person, an agent and a clock do.
//!
//! [`World`] is everything around the queue: an agent that reads its input late, refuses messages, ignores stops and
//! crashes; timers that fire at any time; checkpoints that take a while. What the agent says reaches the queue later, in
//! order. A failure names its seed. Run that one again with `NEXUS_QUEUE_SEED=<seed>`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::*;

/// Random numbers from a seed (SplitMix64).
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % sides as u64) as usize
    }

    fn one_in(&mut self, sides: usize) -> bool {
        self.roll(sides) == 0
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        (!from.is_empty()).then(|| from[self.roll(from.len())])
    }
}

/// What the agent process has in its input.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Give(Seq),
    Join(Seq),
    Interrupt,
    Close,
}

#[derive(Debug, Default)]
struct Agent {
    /// The process exists. `ready`: it reads its input.
    alive: bool,
    ready: bool,
    input: VecDeque<Line>,
    in_turn: bool,
}

struct World {
    queue: Option<Queue>,
    agent: Agent,
    /// What the agent said and the queue has not heard.
    said: VecDeque<Input>,
    timers: Vec<Timer>,
    checkpoints: Vec<u64>,
    next_seq: Seq,
    next_question: QuestionId,
    /// Where each message ended: the agent has it, or the person took it back.
    taken: BTreeSet<Seq>,
    cancelled: BTreeSet<Seq>,
    /// The messages that waited when the person stopped, and that the person has not sent on.
    after_stop: BTreeSet<Seq>,
    /// The messages the person rewrites now.
    rewriting: BTreeSet<Seq>,
    /// Questions the queue heard of, and how often each was closed.
    asked: BTreeMap<QuestionId, u32>,
    turn_shown: bool,
    history: Vec<String>,
}

impl World {
    fn new(after_stop: AfterStop) -> Self {
        Self {
            queue: Some(Queue::new(after_stop)),
            agent: Agent::default(),
            said: VecDeque::new(),
            timers: Vec::new(),
            checkpoints: Vec::new(),
            next_seq: 1,
            next_question: 1,
            taken: BTreeSet::new(),
            cancelled: BTreeSet::new(),
            after_stop: BTreeSet::new(),
            rewriting: BTreeSet::new(),
            asked: BTreeMap::new(),
            turn_shown: false,
            history: Vec::new(),
        }
    }

    fn queue(&self) -> &Queue {
        self.queue.as_ref().expect("the queue is back after each step")
    }

    fn waiting(&self) -> Vec<Seq> {
        self.queue().line().map(|message| message.seq).collect()
    }

    fn tell(&mut self, input: Input) {
        let before = self.queue().clone();
        let held = |queue: &Queue| queue.line().map(|message| message.seq).collect::<Vec<_>>();
        match input {
            Input::Asked(id) => drop(self.asked.insert(id, 0)),
            Input::TurnOpened(_) => self.turn_shown = true,
            Input::Cancel(seq) if held(&before).contains(&seq) => drop(self.cancelled.insert(seq)),
            // The stop of a chat, and a stop of the process, keep what waits. So does a stop while the agent starts.
            Input::StopTurn if before.after_stop == AfterStop::Hold || before.run == Run::Starting => {
                self.after_stop.extend(held(&before));
            }
            Input::StopRun { person: true } if before.run != Run::Off => self.after_stop.extend(held(&before)),
            Input::SendNow(seq) if held(&before).contains(&seq) => {
                self.after_stop.clear();
                self.rewriting.remove(&seq);
            }
            Input::Release(seq) => drop(self.after_stop.remove(&seq)),
            Input::Rewrite(seq, true) if held(&before).contains(&seq) => drop(self.rewriting.insert(seq)),
            Input::Rewrite(seq, false) => drop(self.rewriting.remove(&seq)),
            _ => {}
        }
        let (queue, actions) = self.queue.take().expect("a queue").step(input);
        self.queue = Some(queue);
        self.history.push(format!("{input:?} -> {actions:?}"));
        for action in actions {
            self.act(action);
        }
        self.check();
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::StartRun => {
                assert!(!self.agent.alive, "a second agent process");
                self.agent = Agent {
                    alive: true,
                    ..Agent::default()
                };
            }
            Action::Give(seq) | Action::Join(seq) => {
                assert!(
                    self.agent.ready || self.said.contains(&Input::RunEnded),
                    "a message to an agent that does not read"
                );
                assert!(
                    !self.after_stop.contains(&seq),
                    "{seq} went after a stop, and nobody sent it on"
                );
                assert!(!self.rewriting.contains(&seq), "{seq} went while the person rewrote it");
                assert!(
                    self.checkpoints.is_empty() || action == Action::Join(seq),
                    "{seq} went before the checkpoint"
                );
                self.write(if action == Action::Join(seq) {
                    Line::Join(seq)
                } else {
                    Line::Give(seq)
                });
            }
            Action::Interrupt => self.write(Line::Interrupt),
            Action::CloseRun => self.write(Line::Close),
            Action::KillRun => self.exit(),
            Action::StartTimer(timer) => self.timers.push(timer),
            Action::EndTurn(_) => {
                assert!(self.turn_shown, "a turn ended twice, or never began");
                self.turn_shown = false;
            }
            Action::WriteCheckpoint(id) => self.checkpoints.push(id),
            Action::TellAnswer(id) | Action::ExpireQuestion(id) => {
                *self.asked.get_mut(&id).expect("a question that was asked") += 1;
            }
            Action::ShowQuestion(_) | Action::ShowLine | Action::NotWaiting(_) => {}
        }
    }

    /// A line to a process that is gone goes nowhere. The queue has not heard that it ended.
    fn write(&mut self, line: Line) {
        if self.agent.alive {
            self.agent.input.push_back(line);
        }
    }

    /// What is true after every step.
    fn check(&self) {
        let waiting = self.waiting();
        let unread: Vec<Seq> = self
            .agent
            .input
            .iter()
            .filter_map(|line| match line {
                Line::Give(seq) | Line::Join(seq) => Some(*seq),
                _ => None,
            })
            .collect();
        for seq in 1..self.next_seq {
            // On its way back: the agent refused it, or left it unread, and the queue has not heard.
            let coming_back = self.said.contains(&Input::Refused(seq))
                || (self.said.contains(&Input::RunEnded)
                    && (self.queue().given == Some(seq)
                        || self.queue().joining.iter().any(|joining| joining.seq == seq)));
            let places = [
                waiting.iter().filter(|waits| **waits == seq).count(),
                unread.iter().filter(|given| **given == seq).count(),
                usize::from(self.taken.contains(&seq)),
                usize::from(self.cancelled.contains(&seq)),
                usize::from(coming_back && !self.taken.contains(&seq)),
            ];
            assert_eq!(places.iter().sum::<usize>(), 1, "message {seq} is in {places:?} places");
        }
        let open: BTreeSet<QuestionId> = self.queue().questions().collect();
        for (id, closed) in &self.asked {
            assert_eq!(
                u32::from(open.contains(id)) + closed,
                1,
                "question {id} vanished, or closed twice"
            );
        }
    }

    fn take_message(&mut self, seq: Seq) {
        assert!(self.taken.insert(seq), "the agent got {seq} twice");
        assert!(
            !self.cancelled.contains(&seq),
            "the agent got {seq}, which the person took back"
        );
    }

    fn exit(&mut self) {
        if self.agent.alive {
            self.agent = Agent::default();
            self.said.push_back(Input::RunEnded);
        }
    }

    /// The agent reads one line. `stubborn`: it ignores a stop and a close.
    fn read(&mut self, dice: &mut Dice, stubborn: bool) {
        let Some(line) = self.agent.input.front().copied().filter(|_| self.agent.ready) else {
            return;
        };
        if self.agent.in_turn && matches!(line, Line::Give(_)) {
            // It reads that one when it is idle.
            return;
        }
        self.agent.input.pop_front();
        match line {
            Line::Give(seq) => {
                self.take_message(seq);
                self.agent.in_turn = true;
                self.said.push_back(Input::TurnOpened(Some(seq)));
            }
            Line::Join(seq) if dice.one_in(3) => self.said.push_back(Input::Refused(seq)),
            Line::Join(seq) => {
                self.take_message(seq);
                self.said.push_back(if self.agent.in_turn {
                    Input::Read(seq)
                } else {
                    // The turn it was for is over: the agent answers it in one of its own.
                    self.agent.in_turn = true;
                    Input::TurnOpened(Some(seq))
                });
            }
            Line::Interrupt if self.agent.in_turn && !stubborn => self.end_turn(Outcome::Stopped),
            Line::Close if !stubborn => self.exit(),
            Line::Interrupt | Line::Close => {}
        }
    }

    fn end_turn(&mut self, outcome: Outcome) {
        self.agent.in_turn = false;
        self.said.push_back(Input::TurnEnded(outcome));
    }

    fn hear(&mut self) {
        if let Some(input) = self.said.pop_front() {
            self.tell(input);
        }
    }

    fn send(&mut self, join: bool) -> Seq {
        let seq = self.next_seq;
        self.next_seq += 1;
        self.tell(Input::Send { seq, join });
        seq
    }

    fn ready(&mut self) {
        if self.agent.alive && !self.agent.ready {
            self.agent.ready = true;
            self.said.push_back(Input::RunReady);
        }
    }

    /// One thing happens.
    fn happens(&mut self, dice: &mut Dice) {
        let any = |dice: &mut Dice, world: &World| {
            // Now and then a message that does not wait any more: its row was drawn a moment ago.
            if dice.one_in(5) {
                dice.roll(world.next_seq as usize) as Seq
            } else {
                dice.pick(&world.waiting()).unwrap_or(0)
            }
        };
        match dice.roll(34) {
            0..=2 => drop(self.send(false)),
            3 | 4 => drop(self.send(true)),
            5 => {
                let seq = any(dice, self);
                self.tell(Input::Cancel(seq));
            }
            6 | 7 => {
                let seq = any(dice, self);
                let on = dice.one_in(3);
                self.tell(Input::Rewrite(seq, on));
            }
            8 => {
                let seq = any(dice, self);
                let before = dice.one_in(2).then(|| any(dice, self));
                self.tell(Input::Move { seq, before });
            }
            9 => {
                let seq = any(dice, self);
                self.tell(Input::SendNow(seq));
            }
            10 | 11 => {
                let seq = any(dice, self);
                self.tell(Input::Release(seq));
            }
            12 => self.tell(Input::StopTurn),
            13 if dice.one_in(3) => {
                let person = dice.one_in(2);
                self.tell(Input::StopRun { person });
            }
            14 => {
                let open: Vec<_> = self.queue().questions().collect();
                if let Some(id) = dice.pick(&open) {
                    self.tell(Input::Answer(id));
                }
            }
            15 | 16 => self.ready(),
            17..=20 => {
                let stubborn = dice.one_in(4);
                self.read(dice, stubborn);
            }
            21 | 22 if self.agent.in_turn => {
                let outcome = if dice.one_in(4) {
                    Outcome::Failed
                } else {
                    Outcome::Completed
                };
                self.end_turn(outcome);
            }
            // The agent starts a turn by itself.
            23 if self.agent.ready && !self.agent.in_turn && dice.one_in(3) => {
                self.agent.in_turn = true;
                self.said.push_back(Input::TurnOpened(None));
            }
            24 if self.agent.ready => {
                self.said.push_back(Input::Asked(self.next_question));
                self.next_question += 1;
            }
            25 if self.agent.ready => {
                let id = 1 + dice.roll(self.next_question as usize) as QuestionId;
                if id < self.next_question {
                    self.said.push_back(Input::Withdrawn(id));
                }
            }
            26 if dice.one_in(6) => self.exit(),
            27 => {
                if !self.timers.is_empty() {
                    let at = dice.roll(self.timers.len());
                    let timer = self.timers.swap_remove(at);
                    self.tell(Input::TimerFired(timer));
                }
            }
            28 | 29 => self.write_checkpoints(),
            _ => self.hear(),
        }
    }

    fn write_checkpoints(&mut self) {
        for id in std::mem::take(&mut self.checkpoints) {
            self.tell(Input::CheckpointWritten(id));
        }
    }

    /// Everything that is on its way arrives, and every timer fires. `stubborn`: the agent ends nothing by itself.
    fn time_passes(&mut self, dice: &mut Dice, stubborn: bool) {
        self.ready();
        for _ in 0..=self.agent.input.len() {
            self.read(dice, stubborn);
        }
        while !self.said.is_empty() {
            self.hear();
        }
        self.write_checkpoints();
        for timer in std::mem::take(&mut self.timers) {
            self.tell(Input::TimerFired(timer));
        }
    }

    /// The person stops, and the agent ignores it: the turn still ends, in a few rounds of the clock.
    fn a_stop_ends(&mut self, dice: &mut Dice) {
        // The run that must end now. A message sent since the stop may start another one.
        if !self.queue().busy() {
            return;
        }
        let ended = |world: &World| {
            world
                .history
                .iter()
                .filter(|line| line.contains("EndTurn(") || line.starts_with("RunEnded"))
                .count()
        };
        let before = ended(self);
        self.tell(Input::StopTurn);
        for _ in 0..4 {
            if ended(self) > before {
                return;
            }
            self.time_passes(dice, true);
        }
        assert!(ended(self) > before, "the stop did not end the turn");
    }

    /// The person lets everything go, and the agent works: every message reaches it.
    fn everything_arrives(&mut self, dice: &mut Dice) {
        for _ in 0..40 + 6 * self.next_seq {
            for id in self.queue().questions().collect::<Vec<_>>() {
                self.tell(Input::Answer(id));
            }
            for seq in self.waiting() {
                if self.waiting().contains(&seq) {
                    self.tell(Input::Rewrite(seq, false));
                }
                if self.waiting().contains(&seq) {
                    self.tell(Input::Release(seq));
                }
            }
            self.time_passes(dice, false);
            if self.agent.in_turn {
                self.end_turn(Outcome::Completed);
            }
        }
        assert_eq!(self.waiting(), Vec::<i64>::new(), "messages wait for nothing");
        assert!(!self.queue().busy(), "a turn that never ends");
        for seq in 1..self.next_seq {
            assert!(
                self.taken.contains(&seq) || self.cancelled.contains(&seq),
                "message {seq} is lost"
            );
        }
        assert!(
            self.asked.values().all(|closed| *closed == 1),
            "a question is open with no agent to ask it"
        );
    }
}

/// One random order, from `seed`.
fn play(world: &mut World, seed: u64) {
    let mut dice = Dice(seed);
    let steps = 10 + dice.roll(90);
    for _ in 0..steps {
        world.happens(&mut dice);
    }
    if dice.one_in(2) {
        world.a_stop_ends(&mut dice);
    }
    world.everything_arrives(&mut dice);
}

fn after_stop(seed: u64) -> AfterStop {
    if seed.is_multiple_of(4) {
        AfterStop::GoOn
    } else {
        AfterStop::Hold
    }
}

#[test]
fn every_promise_holds_in_random_orders() {
    let one = std::env::var("NEXUS_QUEUE_SEED")
        .ok()
        .map(|seed| seed.parse().expect("a number"));
    let seeds = one.map_or(0..4_000, |seed: u64| seed..seed + 1);
    for seed in seeds {
        let mut world = World::new(after_stop(seed));
        let played = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| play(&mut world, seed)));
        if played.is_err() {
            panic!(
                "seed {seed} breaks a promise, after:\n{}\nRun it alone with NEXUS_QUEUE_SEED={seed}.",
                world.history.join("\n")
            );
        }
    }
}

/// A queue whose agent works on message 1, with 2, 3 and 4 behind it.
fn busy(after_stop: AfterStop) -> Queue {
    let mut queue = Queue::new(after_stop);
    let mut inputs = vec![
        Input::Send { seq: 1, join: false },
        Input::RunReady,
        Input::TurnOpened(Some(1)),
    ];
    inputs.extend((2..5).map(|seq| Input::Send { seq, join: false }));
    for input in inputs {
        queue = queue.step(input).0;
    }
    queue
}

/// What the queue does for each input, without the timers, the checkpoints and the words for the apps.
fn does(mut queue: Queue, inputs: &[Input]) -> (Queue, Vec<Action>) {
    let mut done = Vec::new();
    for &input in inputs {
        let (next, actions) = queue.step(input);
        queue = next;
        for action in actions {
            match action {
                Action::WriteCheckpoint(id) => {
                    let (next, more) = queue.step(Input::CheckpointWritten(id));
                    queue = next;
                    done.extend(more);
                }
                Action::StartTimer(_) | Action::ShowLine => {}
                action => done.push(action),
            }
        }
    }
    done.retain(|action| *action != Action::ShowLine);
    (queue, done)
}

fn seqs(queue: &Queue) -> Vec<Seq> {
    queue.line().map(|message| message.seq).collect()
}

const ENDED: Input = Input::TurnEnded(Outcome::Completed);

#[test]
fn messages_go_one_at_a_time_in_the_order_they_were_sent() {
    let (queue, done) = does(busy(AfterStop::Hold), &[ENDED, Input::TurnOpened(Some(2)), ENDED]);
    let ended = Action::EndTurn(Outcome::Completed);
    assert_eq!(done, [ended, Action::Give(2), ended, Action::Give(3)]);
    assert_eq!(seqs(&queue), [4]);
}

#[test]
fn a_rewrite_holds_the_whole_line_and_send_now_passes_it() {
    let (queue, done) = does(busy(AfterStop::Hold), &[Input::Rewrite(2, true), ENDED]);
    assert_eq!(done, [Action::EndTurn(Outcome::Completed)]);
    let (_, saved) = does(queue.clone(), &[Input::Rewrite(2, false)]);
    assert_eq!(saved, [Action::Give(2)]);
    let (queue, now) = does(queue, &[Input::SendNow(4)]);
    assert_eq!(now, [Action::Give(4)]);
    assert_eq!(seqs(&queue), [2, 3]);
}

/// The person's decision: after a stop, what waited waits. A new message goes at once.
#[test]
fn after_a_stop_only_new_and_released_messages_go() {
    let stopped = [Input::StopTurn, Input::TurnEnded(Outcome::Stopped)];
    let (queue, done) = does(busy(AfterStop::Hold), &stopped);
    assert_eq!(done, [Action::Interrupt, Action::EndTurn(Outcome::Stopped)]);
    let (queue, done) = does(queue, &[Input::Send { seq: 5, join: true }]);
    assert_eq!(done, [Action::Give(5)]);
    let (queue, done) = does(queue, &[Input::TurnOpened(Some(5)), ENDED, Input::Release(3)]);
    assert_eq!(done, [Action::EndTurn(Outcome::Completed), Action::Give(3)]);
    // Send now lets the rest go, its own first.
    let (_, done) = does(
        queue,
        &[
            Input::SendNow(4),
            Input::TurnOpened(Some(3)),
            ENDED,
            Input::TurnOpened(Some(4)),
            ENDED,
        ],
    );
    let ended = Action::EndTurn(Outcome::Completed);
    assert_eq!(done, [ended, Action::Give(4), ended, Action::Give(2)]);

    let (_, done) = does(busy(AfterStop::GoOn), &stopped);
    assert_eq!(done.last(), Some(&Action::Give(2)));
}

/// An agent with no turn drops an interrupt, so it goes again when the turn opens.
#[test]
fn a_stop_before_the_agent_opens_the_turn_stops_that_turn() {
    let (queue, done) = does(busy(AfterStop::Hold), &[ENDED, Input::StopTurn]);
    assert_eq!(done, [Action::EndTurn(Outcome::Completed), Action::Give(2)]);
    let (_, done) = does(queue, &[Input::TurnOpened(Some(2)), ENDED]);
    assert_eq!(done, [Action::Interrupt, Action::EndTurn(Outcome::Stopped)]);
}

/// The next message does not overtake one that went into the turn that just ended.
#[test]
fn the_line_waits_for_the_agents_word_on_a_message_it_sent_into_the_turn() {
    let (queue, done) = does(busy(AfterStop::Hold), &[Input::SendNow(4), ENDED]);
    assert_eq!(done, [Action::Join(4), Action::EndTurn(Outcome::Completed)]);
    let (_, refused) = does(queue.clone(), &[Input::Refused(4)]);
    assert_eq!(refused, [Action::Give(4)]);
    let (_, own_turn) = does(queue, &[Input::TurnOpened(Some(4)), ENDED]);
    assert_eq!(own_turn, [Action::EndTurn(Outcome::Completed), Action::Give(2)]);
}

#[test]
fn a_crash_brings_back_what_the_agent_never_read() {
    let crash = [Input::SendNow(3), Input::SendNow(4), Input::Read(3), Input::RunEnded];
    let (queue, done) = does(busy(AfterStop::Hold), &crash);
    assert_eq!(
        done,
        [Action::Join(3), Action::Join(4), Action::EndTurn(Outcome::Failed)]
    );
    assert_eq!(seqs(&queue), [4, 2]);
    let (_, done) = does(queue, &[Input::Release(2)]);
    assert_eq!(done, [Action::StartRun]);
}

/// A stop for new settings keeps nothing back: the next run takes the line.
#[test]
fn a_run_that_ends_for_new_settings_hands_the_line_to_the_next_one() {
    let (_, done) = does(
        busy(AfterStop::Hold),
        &[Input::StopRun { person: false }, Input::RunEnded, Input::RunReady],
    );
    let stopped = Action::EndTurn(Outcome::Stopped);
    assert_eq!(done, [Action::CloseRun, stopped, Action::StartRun, Action::Give(2)]);
}

/// The timers of `queue` that `input` starts, and the queue after it.
fn timers(queue: Queue, input: Input) -> (Queue, Vec<Input>) {
    let (queue, actions) = queue.step(input);
    let timers = actions.into_iter().filter_map(|action| match action {
        Action::StartTimer(timer) => Some(Input::TimerFired(timer)),
        _ => None,
    });
    (queue, timers.collect())
}

#[test]
fn an_agent_that_never_says_if_it_took_a_message_does_not_block_the_line() {
    let (queue, _) = does(busy(AfterStop::Hold), &[Input::SendNow(4)]);
    let (queue, receipt) = timers(queue, ENDED);
    let (queue, done) = does(queue, &[Input::CheckpointWritten(1)]);
    assert_eq!(done, []);
    assert_eq!(does(queue, &receipt).1, [Action::Give(2)]);
}

#[test]
fn a_timer_that_fires_late_stops_nothing() {
    let (queue, turn_stop) = timers(busy(AfterStop::GoOn), Input::StopTurn);
    let (queue, _) = does(queue, &[Input::TurnEnded(Outcome::Stopped), Input::TurnOpened(Some(2))]);
    // The person stops the next turn too: the first stop's timer is not that one's.
    let (queue, _) = does(queue, &[Input::StopTurn]);
    let (queue, done) = does(queue, &turn_stop);
    assert_eq!(done, []);

    let (queue, run_stop) = timers(queue, Input::StopRun { person: false });
    let (queue, _) = does(
        queue,
        &[Input::RunEnded, Input::RunReady, Input::StopRun { person: false }],
    );
    assert_eq!(does(queue, &run_stop).1, []);
}

/// The agent would not act on it. The question expires with the run, so nobody reads that it was allowed.
#[test]
fn an_answer_to_an_agent_on_its_way_out_is_not_given() {
    let asked = [
        Input::Asked(9),
        Input::StopRun { person: true },
        Input::Answer(9),
        Input::RunEnded,
    ];
    let (_, done) = does(busy(AfterStop::Hold), &asked);
    let stopped = [Action::EndTurn(Outcome::Stopped)];
    assert_eq!(
        done[..3],
        [Action::ShowQuestion(9), Action::CloseRun, Action::ExpireQuestion(9)]
    );
    assert_eq!(done[3..], stopped);
}
