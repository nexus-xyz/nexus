//! A Code session's transcript, read from its log: [`blocks_at`] turns the events into [`Block`]s in reading order, and
//! the small rules here say what a row reads (`message_time`, [`work_tail`], [`pending_approval`]). No I/O: Desktop
//! reads the events from its store or a machine, and the browser app from the core protocol.

use std::collections::{BTreeMap, HashMap, HashSet};

use nexus_desktop_values::page_links;
use nexus_session_types::event::{NoticeKind, PermissionMode, SessionAgent, TurnStatus, WbEvent};
use nexus_session_types::mode_words::mode_words;
pub use nexus_session_types::model_label::model_label;
use nexus_session_types::queued_delivery::Queue;
use nexus_session_types::session_lines::{BYPASS_NOTICE, FILE_TOOLS};
use nexus_session_types::setup_timeline::SetupRow;
use nexus_session_types::subagent::{self, Nest, Slot};
use serde_json::Value;

mod account_moves;
mod inbox_fold;
#[cfg(test)]
mod passes_tests;
mod subagents;
pub mod versions;

use crate::code_blocks::tool_images;
pub use crate::code_blocks::{Block, HandedOff, Todo, TodoStatus, ToolCall, ToolOutput};
use crate::permission_input::{input_summary, summarize};
pub use subagents::{
    AgentEnd, AgentRow, Mark, NARROW_BELOW, group_split, group_summary, more_line, policy_of, span_label,
};

/// What an event Gateway did not keep (over its per-event cap) shows in its place.
pub const OMITTED: &str = "This item was too large to keep.";

/// Now, in milliseconds since the Unix epoch; 0 on a clock set before 1970. It works in a browser too.
pub fn now_ms() -> i64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or(0)
}

/// The subsession a completed `start_session` call started: its answer's `session_id` when the person (or a saved
/// choice) picked a new session (`"choice": "new"`). None for "Do it here", a refusal or a failed call.
pub fn started_subsession(tool: &str, text: &str, failed: bool) -> Option<String> {
    if failed || !matches!(tool, "start_session" | "mcp__nexus_app__start_session") {
        return None;
    }
    let text = text.trim();
    // The answer as the agent got it; some agents hand it back inside a wrapper's text.
    let json = match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if start < end => &text[start..=end],
        _ => return None,
    };
    let answer: Value = serde_json::from_str(json).ok()?;
    if answer
        .get("choice")
        .and_then(Value::as_str)
        .is_some_and(|choice| choice != "new")
    {
        return None;
    }
    let id = answer.get("session_id")?.as_str()?.trim();
    (!id.is_empty()).then(|| id.to_owned())
}

/// A `start_session` call that put its subsession in the cloud, as the parent's transcript tells it (board W2 of the
/// cloud subsessions design page).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudStart {
    /// Gateway took it (`"location": "cloud"` in the answer): the child starts on a machine of its own.
    Starting,
    /// The start was refused, with this reason. The call failed, so the parent's agent never waits on a child.
    Refused(String),
}

/// The codes only Gateway gives a refused start (`OrchError::gateway_code`): the tree's limits and its parent.
const GATEWAY_START_CODES: [&str; 3] = ["depth_limit", "fan_out_limit", "invalid_started_by"];

/// Whether `call` (a `tool` call with its result in) started a cloud subsession, or tried and was refused. A refusal
/// counts as a cloud one when the agent asked for the cloud (`location` in the input), the error names the cloud
/// (`location` in the error) or Gateway refused it. None for a local child.
pub fn cloud_start(tool: &str, call: &ToolCall) -> Option<CloudStart> {
    if !matches!(tool, "start_session" | "mcp__nexus_app__start_session") {
        return None;
    }
    let output = call.output.as_ref()?;
    let text = output.text.trim();
    let answer: Option<Value> = match (text.find('{'), text.rfind('}')) {
        (Some(start), Some(end)) if start < end => serde_json::from_str(&text[start..=end]).ok(),
        _ => None,
    };
    let field = |name: &str| {
        answer
            .as_ref()
            .and_then(|answer| answer.get(name))
            .and_then(Value::as_str)
    };
    if !output.error {
        let started = started_subsession(tool, &output.text, false).is_some();
        return (started && field("location") == Some("cloud")).then_some(CloudStart::Starting);
    }
    let asked = call.input.get("location").and_then(Value::as_str) == Some("cloud");
    // The error names the place a refused start was to run in, such as Cloud picked on the start card.
    let placed = field("location") == Some("cloud");
    let gateway = field("code").is_some_and(|code| GATEWAY_START_CODES.contains(&code));
    if !asked && !placed && !gateway {
        return None;
    }
    // Claude Code wraps its own refusals in a tag, as the failed row strips it.
    let bare = text
        .strip_prefix("<tool_use_error>")
        .and_then(|inner| inner.strip_suffix("</tool_use_error>"))
        .unwrap_or(text);
    let reason = field("message").unwrap_or(bare).trim();
    Some(CloudStart::Refused(reason.to_owned()))
}

/// The todos in a TodoWrite's input (`timeline.ts` `parseTodos`); anything malformed is skipped.
pub fn parse_todos(input: &Value) -> Vec<Todo> {
    let Some(list) = input.get("todos").and_then(Value::as_array) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|item| {
            let content = item.get("content")?.as_str()?.to_string();
            let status = match item.get("status").and_then(Value::as_str) {
                Some("completed") => TodoStatus::Completed,
                Some("in_progress") => TodoStatus::InProgress,
                _ => TodoStatus::Pending,
            };
            let active_form = item.get("activeForm").and_then(Value::as_str).map(str::to_string);
            Some(Todo {
                content,
                status,
                active_form,
            })
        })
        .collect()
}

/// The plan as the agent last wrote it, and whether it shows: something in it is not done yet, or it was finished in
/// the turn still running (`timeline.ts` `planVisible`). A rewind clears it.
#[derive(Default)]
struct PlanFold {
    todos: Vec<Todo>,
    /// The turn that wrote `todos`, counted from the log's start; None outside a turn.
    written_in: Option<usize>,
    turns: usize,
    running: bool,
}

impl PlanFold {
    fn apply(&mut self, event: &WbEvent) {
        match event {
            WbEvent::TurnStart { .. } => {
                self.turns += 1;
                self.running = true;
            }
            WbEvent::TurnEnd { .. } => self.running = false,
            WbEvent::Rewind { .. } => {
                self.todos.clear();
                self.written_in = None;
            }
            WbEvent::Tool {
                name,
                input,
                parent: None,
                ..
            } if name == "TodoWrite" => {
                self.todos = parse_todos(input);
                self.written_in = self.running.then_some(self.turns);
            }
            _ => {}
        }
    }

    fn visible(self) -> Option<Vec<Todo>> {
        let open = self.todos.iter().any(|todo| todo.status != TodoStatus::Completed);
        let this_turn = self.running && self.written_in == Some(self.turns);
        (!self.todos.is_empty() && (open || this_turn)).then_some(self.todos)
    }
}

/// When the agent read each message: the first `Read` of its `User` event, at that event's time.
pub fn reads(events: &[(i64, i64, WbEvent)]) -> BTreeMap<i64, i64> {
    let mut reads = BTreeMap::new();
    for (_, at, event) in events {
        if let WbEvent::Read { seq } = event {
            reads.entry(*seq).or_insert(*at);
        }
    }
    reads
}

/// The blocks a session's events (with their numbers) make: what the person sent, the agent's text and thinking, one
/// line per tool call (marked when its result was an error), each question to use a tool with its answer, and a
/// failed turn's error. Messages still waiting behind the running turn come last, as [`Block::Queued`]; messages taken
/// back are left out, and rewritten ones show their new text.
pub fn blocks(events: impl IntoIterator<Item = (i64, WbEvent)>) -> Vec<Block> {
    blocks_at(events.into_iter().map(|(seq, event)| (seq, 0, event)))
}

/// [`blocks`] from events with their times (ms since 1970): a message shows when it was sent.
pub fn blocks_at(events: impl IntoIterator<Item = (i64, i64, WbEvent)>) -> Vec<Block> {
    read_blocks(events, true).0
}

/// Fold approval summaries with the session's agent for the events before a recorded switch.
pub fn blocks_at_for_agent(
    events: impl IntoIterator<Item = (i64, i64, WbEvent)>,
    agent: Option<SessionAgent>,
) -> Vec<Block> {
    read_blocks_for_agent(events, true, agent).0
}

/// Where an event shows, using its block's first event or the closest earlier event.
pub fn locate(starts: &[i64], seq: i64) -> Option<usize> {
    starts.iter().position(|&start| start == seq).or_else(|| {
        starts
            .iter()
            .enumerate()
            .filter(|(_, start)| **start <= seq)
            .max_by_key(|(_, start)| **start)
            .map(|(index, _)| index)
    })
}

/// Nested blocks and their starting events, kept together when the tree changes reading order.
pub fn blocks_and_starts(events: impl IntoIterator<Item = (i64, i64, WbEvent)>) -> (Vec<Block>, Vec<i64>) {
    let (blocks, starts, _) = read_blocks(events, true);
    (blocks, starts)
}

/// Fold nested blocks, their first events, and the running turn's cost.
pub fn read_blocks(
    events: impl IntoIterator<Item = (i64, i64, WbEvent)>,
    track_queue: bool,
) -> (Vec<Block>, Vec<i64>, Option<f64>) {
    read_blocks_for_agent(events, track_queue, None)
}

pub fn read_blocks_for_agent(
    events: impl IntoIterator<Item = (i64, i64, WbEvent)>,
    track_queue: bool,
    session_agent: Option<SessionAgent>,
) -> (Vec<Block>, Vec<i64>, Option<f64>) {
    let mut running = false;
    let mut before: Option<i64> = None;
    let events: Vec<(i64, i64, WbEvent)> = events.into_iter().collect();
    // Before the first switch in this page, its source agent ran the turns.
    let mut agent = events
        .iter()
        .find_map(|(_, _, event)| match event {
            WbEvent::AgentSwitched { from, .. } => Some(*from),
            _ => None,
        })
        .or(session_agent);
    // The sub-agents' status, steps and activity, as the Nexus app's agent tree reads them (`crew_fold`).
    let crew = subagents::crew(&events);
    // Other sessions' messages in the agent inbox, by where each sits (`inbox_fold.rs`).
    let mut inbox = inbox_fold::InboxFold::of(&events);
    // A sub-agent's blocks go under the call that started it (`subagent.rs`).
    let mut blocks: Nest<(i64, Block)> = Nest::default();
    let mut turns: Vec<Slot> = Vec::new();
    // What the running turn spent so far (`timeline.ts`'s turnCost, turnTokens, turnModel).
    let mut spent = (0f64, 0u64, None::<String>);
    let mut tools: HashMap<String, Slot> = HashMap::new();
    let mut setups: HashMap<String, Slot> = HashMap::new();
    let mut approvals: HashMap<String, Slot> = HashMap::new();
    let mut users: HashMap<i64, Slot> = HashMap::new();
    let mut taken_back: Vec<(i64, i64)> = Vec::new();
    let mut queue = Queue::default();
    let mut plan = PlanFold::default();
    let mut account = account_moves::AccountMoves::default();
    let mut turn = 0;
    // The blocks placed when the running turn began: a turn that placed none drew nothing. And whether the person
    // wrote since the last turn ended: the workbench logs their message before the turn it starts.
    let mut turn_from = 0;
    let mut asked = false;
    // The bypass codes whose notice is already shown.
    let mut bypasses: HashSet<String> = HashSet::new();
    let mut turn_notices: HashSet<String> = HashSet::new();
    // The error the last turn ended with, while only notices follow it: an error event with its words joins it.
    let mut turn_error: Option<Slot> = None;
    for (seq, at, event) in events {
        let since = before
            .filter(|before| *before > 0 && at >= *before)
            .map(|before| (at - before) as u64);
        before = Some(at);
        match &event {
            WbEvent::TurnStart { .. } => running = true,
            WbEvent::TurnEnd { .. } => running = false,
            WbEvent::AgentSwitched { to, .. } => {
                agent = Some(*to);
                account.agent_switched();
            }
            _ => {}
        }
        if !matches!(
            event,
            WbEvent::TurnEnd { .. } | WbEvent::Notice { .. } | WbEvent::Error { .. }
        ) {
            turn_error = None;
        }
        // A message sent into the turn, or handed the next one, shows where the agent read it, not where it was sent:
        // mid-answer it would read as part of what came before.
        let read_now = match &event {
            WbEvent::Read { seq: read } if queue.sending.iter().any(|message| message.seq == *read) => Some(*read),
            _ => None,
        };
        if track_queue {
            queue.apply(seq, at, &event);
        }
        plan.apply(&event);
        if let Some(read) = read_now {
            move_to_end(&mut blocks, &mut users, read);
        }
        let notice_kind = event.notice_kind();
        match event {
            WbEvent::Setup {
                id,
                command,
                status,
                output,
                exit_code,
                duration_ms,
            } => {
                let index = *setups
                    .entry(id.clone())
                    .or_insert_with(|| blocks.place((seq, Block::Setup(Box::new(SetupRow::new(&id)))), None));
                if let Some((_, Block::Setup(row))) = blocks.get_mut(index) {
                    row.apply(&command, status, &output, exit_code, duration_ms);
                }
            }
            // A row that carries inbox messages draws nothing: their own blocks show them, here (`inbox_fold.rs`).
            WbEvent::User { inbox_ids, .. } if !inbox_ids.is_empty() => asked = true,
            WbEvent::User { text, from, images, .. } if !text.trim().is_empty() || !images.is_empty() => {
                asked = true;
                let slot = blocks.place(
                    (
                        seq,
                        Block::User {
                            seq,
                            at,
                            text,
                            from,
                            rewound: false,
                            images: images.len(),
                            image_data: images,
                        },
                    ),
                    None,
                );
                users.insert(seq, slot);
            }
            WbEvent::TurnStart { .. } => {
                spent = (0., 0, None);
                turn = seq;
                turn_from = blocks.placed();
                turn_notices.clear();
            }
            WbEvent::Usage {
                model,
                input_tokens,
                output_tokens,
                cost_usd,
                parent,
                ..
            } => {
                spent.0 += cost_usd;
                spent.1 += input_tokens + output_tokens;
                if parent.is_none() {
                    spent.2 = Some(model);
                }
            }
            // What a rewind or a revert takes back: the messages after `after`, before the event itself.
            WbEvent::Rewind { before, .. } => taken_back.push((before - 1, seq)),
            WbEvent::Revert { turn, .. } => taken_back.push((turn, seq)),
            WbEvent::Text { text, parent, .. } if !text.trim().is_empty() => {
                // A sub-agent's text stays under its call, never in the main answer.
                let owner = blocks.owner(parent.as_deref());
                match blocks.last_mut(owner).map(|(_, block)| block) {
                    // Consecutive text from one turn (or one sub-agent) reads as one answer.
                    Some(Block::Text(previous)) => {
                        previous.push_str("\n\n");
                        previous.push_str(&text);
                    }
                    _ => {
                        blocks.place((seq, Block::Text(text)), parent.as_deref());
                    }
                }
            }
            WbEvent::Thinking { text, parent, .. } if !text.trim().is_empty() => {
                blocks.place(
                    (seq, Block::Thinking(text, since.filter(|_| at > 0))),
                    parent.as_deref(),
                );
            }
            WbEvent::Tool {
                id,
                name,
                input,
                parent,
            } => {
                let slot = if subagent::is_agent_tool(&name) {
                    let row = AgentRow::of(&id, &input, crew.node_of_call(&id));
                    blocks.place_call(&id, (seq, Block::Agent(Box::new(row))), parent.as_deref())
                } else {
                    let block = Block::Tool {
                        call_id: id.clone(),
                        summary: summarize(&input),
                        edit: edited_file(&name, &input).map(|path| (seq, path)),
                        name,
                        error: None,
                        images: Vec::new(),
                        call: Box::new(ToolCall {
                            id: id.clone(),
                            input,
                            output: None,
                        }),
                    };
                    blocks.place((seq, block), parent.as_deref())
                };
                tools.insert(id, slot);
            }
            WbEvent::ToolResult {
                id, output, is_error, ..
            } if matches!(
                tools
                    .get(&id)
                    .and_then(|slot| blocks.get_mut(*slot).map(|(_, block)| block)),
                Some(Block::Agent(_))
            ) =>
            {
                if let Some(Block::Agent(row)) = tools
                    .get(&id)
                    .and_then(|slot| blocks.get_mut(*slot).map(|(_, block)| block))
                {
                    row.ended(output, is_error);
                }
            }
            WbEvent::ToolResult {
                id,
                output,
                images,
                is_error,
                truncated,
                parent,
            } => {
                if let Some(Block::Tool {
                    images: shown,
                    call,
                    name,
                    ..
                }) = tools
                    .get(&id)
                    .and_then(|ix| blocks.get_mut(*ix).map(|(_, block)| block))
                {
                    *shown = tool_images(images);
                    call.output = Some(ToolOutput {
                        handoff: HandedOff::parse(name, &output, is_error),
                        subsession: started_subsession(name, &output, is_error),
                        text: output.clone(),
                        error: is_error,
                        truncated,
                    });
                }
                if is_error
                    && let Some(Block::Tool { error, .. }) = tools
                        .get(&id)
                        .and_then(|ix| blocks.get_mut(*ix).map(|(_, block)| block))
                {
                    // Claude Code wraps its own refusals in a tag the person need not read.
                    let output = output.trim();
                    let output = output
                        .strip_prefix("<tool_use_error>")
                        .and_then(|inner| inner.strip_suffix("</tool_use_error>"))
                        .unwrap_or(output);
                    *error = Some(output.trim().chars().take(2000).collect());
                }
                if !is_error {
                    let tool = match tools.get(&id).and_then(|ix| blocks.get_mut(*ix)) {
                        Some((_, Block::Tool { name, .. })) => name.clone(),
                        _ => String::new(),
                    };
                    if let Some(page) = page_links::page_in_result(&tool, &output) {
                        blocks.place(
                            (
                                seq,
                                Block::Page {
                                    page_id: page.page_id,
                                    title: page.label,
                                    turn,
                                    seq,
                                    written: true,
                                },
                            ),
                            parent.as_deref(),
                        );
                    }
                }
            }
            WbEvent::TurnEnd {
                status,
                cost_usd,
                duration_ms,
                error,
                ..
            } => {
                let cost_usd = cost_usd.or((spent.0 > 0.).then_some(spent.0));
                let error = error.filter(|error| !error.trim().is_empty());
                // A turn no message of the person's started, that drew nothing and completed, has no footer: Claude
                // Code answers a sub-agent's late notice with an empty result, which the workbench logs as a turn of
                // its own (`Workbench::handle`, "A result with no turn open"). Its footer would be a second mark under
                // the answer before it. What it spent (the sub-agent's late usage) goes to that answer's footer. The
                // person's own turn always keeps its footer, with Restore and Fork, and so does a stopped or failed
                // one, which says so.
                let quiet = !std::mem::take(&mut asked)
                    && blocks.placed() == turn_from
                    && status == TurnStatus::Completed
                    && error.is_none();
                let spent_any = cost_usd.is_some_and(|cost| cost > 0.) || spent.1 > 0;
                let before = turns.last().copied();
                if quiet
                    && spent_any
                    && let Some(Block::Turn {
                        cost_usd: before_cost,
                        tokens: before_tokens,
                        ..
                    }) = before.and_then(|slot| blocks.get_mut(slot)).map(|(_, block)| block)
                {
                    if let Some(cost) = cost_usd.filter(|cost| *cost > 0.) {
                        *before_cost = Some(before_cost.unwrap_or(0.) + cost);
                    }
                    *before_tokens += spent.1;
                    spent.2 = None;
                } else if !quiet || spent_any {
                    let turn = Block::Turn {
                        seq,
                        at,
                        status,
                        duration_ms,
                        cost_usd,
                        tokens: spent.1,
                        model: spent.2.take(),
                        agent,
                        reverted: false,
                    };
                    turns.push(blocks.place((seq, turn), None));
                }
                turn_error = error
                    .filter(|error| !turn_notices.contains(error.trim()))
                    .map(|error| blocks.place((seq, Block::Error(error, None)), None));
                turn_notices.clear();
            }
            // An agent that failed (`Workbench::finish`: it could not start, or it stopped) says why, with what it
            // printed. A launch that failed ends its turn with the same words first (`Workbench::start`'s `fail`): the
            // error shows once, with the detail under it.
            WbEvent::Error { text, detail } if !text.trim().is_empty() => {
                let detail = detail.filter(|detail| !detail.trim().is_empty());
                match turn_error
                    .take()
                    .and_then(|slot| blocks.get_mut(slot))
                    .map(|(_, block)| block)
                {
                    Some(Block::Error(said, shown)) if said.trim() == text.trim() => {
                        if shown.is_none() {
                            *shown = detail;
                        }
                    }
                    _ => {
                        blocks.place((seq, Block::Error(text, detail)), None);
                    }
                }
            }
            WbEvent::Notice { .. } if notice_kind == Some(NoticeKind::Omitted) => {
                // The missing event could have separated two distinct errors.
                turn_error = None;
                turn_notices.clear();
                blocks.place((seq, Block::Omitted), None);
            }
            WbEvent::Approval {
                request_id,
                tool_use_id,
                tool,
                input,
                description,
                suggestions,
                ..
            } => {
                // A later command approval can carry reports received after the tool row was written.
                if tool == "Bash"
                    && input.as_object().is_some_and(|fields| !fields.is_empty())
                    && let Some(Block::Tool {
                        call, name, summary, ..
                    }) = tool_use_id
                        .as_ref()
                        .and_then(|id| tools.get(id))
                        .and_then(|slot| blocks.get_mut(*slot).map(|(_, block)| block))
                    && *name == tool
                {
                    call.input = input.clone();
                    *summary = summarize(&input);
                }
                let approval = Block::Approval {
                    request_id: request_id.clone(),
                    summary: input_summary(agent, &tool, &input),
                    tool,
                    description: description.filter(|text| !text.trim().is_empty()),
                    input,
                    suggestions,
                    answer: None,
                    moved: false,
                    message: None,
                };
                approvals.insert(request_id, blocks.place((seq, approval), None));
            }
            WbEvent::ApprovalResolved {
                request_id,
                decision,
                message,
            } => {
                if let Some(Block::Approval {
                    answer,
                    moved,
                    message: said,
                    ..
                }) = approvals
                    .get(&request_id)
                    .and_then(|slot| blocks.get_mut(*slot).map(|(_, block)| block))
                {
                    *answer = Some(decision);
                    *moved = message.as_deref() == Some(MOVED_ON);
                    *said = message;
                }
            }
            // A command the agent ran outside the shared terminal: the first notice of each code says why, and the
            // repeats are left out. An agent with its own shell bypasses on every command, which would bury the
            // conversation. The Terminal tab lists each command with its reason, but not under the background service.
            WbEvent::Notice { text, .. }
                if text
                    .strip_prefix(BYPASS_NOTICE)
                    .and_then(|rest| rest.split_once(')'))
                    .is_some_and(|(code, _)| !bypasses.insert(code.to_string())) => {}
            WbEvent::Notice { text, .. } if !text.trim().is_empty() => {
                turn_notices.insert(text.trim().to_owned());
                // A watched command's end reads as its step, not as the sentence the agent got.
                let block = match notice_kind {
                    Some(NoticeKind::Watch(watch)) => Block::Watched(Box::new(watch)),
                    _ => Block::Notice(text.clone()),
                };
                let slot = blocks.place((seq, block), None);
                account.notice(&text, slot);
            }
            WbEvent::AgentSwitched { text, .. } if !text.trim().is_empty() => {
                blocks.place((seq, Block::Notice(text)), None);
            }
            // A voice call held in the session ended: its card, at its place (`workspace/session_voice.rs`).
            WbEvent::VoiceCall(call) => {
                blocks.place((seq, Block::Voice(Box::new(call.into()))), None);
            }
            // An approved purchase's receipt, at its place (`side/browser/agent/purchase.rs`).
            WbEvent::Receipt(receipt) => {
                blocks.place((seq, Block::Notice(receipt.line())), None);
            }
            WbEvent::Connection { connection } => account.connected(&connection, seq, &mut blocks),
            WbEvent::ModeChanged { agent, mode, .. } => {
                blocks.place((seq, Block::Notice(mode_marker(agent, mode))), None);
            }
            WbEvent::QueueEdit { seq, text } => {
                if let Some(Block::User { text: previous, .. }) = users
                    .get(&seq)
                    .and_then(|slot| blocks.get_mut(*slot).map(|(_, block)| block))
                {
                    *previous = text;
                }
            }
            _ => {}
        }
        for block in inbox.take_at(seq) {
            blocks.place(block, None);
        }
    }
    let undone = |seq: i64| taken_back.iter().any(|&(after, at)| seq > after && seq < at);
    for (seq, slot) in &users {
        if let Some(Block::User { rewound, .. }) = blocks.get_mut(*slot).map(|(_, block)| block) {
            *rewound = undone(*seq);
        }
    }
    for slot in turns {
        if let Some(Block::Turn { seq, reverted, .. }) = blocks.get_mut(slot).map(|(_, block)| block) {
            *reverted = undone(*seq);
        }
    }
    // On its way and not read yet, a message goes last, after the work it was sent during.
    for seq in queue.sending.iter().map(|message| message.seq) {
        move_to_end(&mut blocks, &mut users, seq);
    }
    // Taken back, a message leaves the conversation; still waiting, it moves to the dock.
    let gone: HashSet<Slot> = queue
        .cancelled
        .iter()
        .chain(queue.waiting.iter().map(|(seq, _)| seq))
        .filter_map(|seq| users.get(seq).copied())
        .collect();
    for slot in gone {
        blocks.remove(slot);
    }
    blocks.extend_top(
        queue
            .waiting
            .into_iter()
            .map(|(seq, text)| (seq, Block::Queued { seq, text })),
    );
    blocks.extend_top(plan.visible().map(|plan| (i64::MAX, Block::Plan(plan))));
    blocks.extend_top(inbox.into_pinned());
    let (blocks, starts) = subagents::flatten_at(blocks);
    let (blocks, starts) = place_pages(blocks, starts);
    let (blocks, starts) = mark_model_switches(blocks, starts);
    (blocks, starts, running.then_some(spent.0))
}

/// The transcript's one line where a session's mode changed, in the words its picker used: "Mode: Manual".
pub fn mode_marker(agent: SessionAgent, mode: PermissionMode) -> String {
    format!("Mode: {}", mode_words(agent, mode).0)
}

/// Moves the person's message `seq` to the end of the transcript's top level, where the next block will follow it.
fn move_to_end(blocks: &mut Nest<(i64, Block)>, users: &mut HashMap<i64, Slot>, seq: i64) {
    let Some(slot) = users.get(&seq).copied() else {
        return;
    };
    let Some(entry) = blocks.get_mut(slot).map(|entry| entry.clone()) else {
        return;
    };
    blocks.remove(slot);
    users.insert(seq, blocks.place(entry, None));
}

/// A tool call in one line: the command, file, pattern or address it was given.
/// The file a file tool's input names, as the Nexus app's `fileAuthors` reads it.
fn edited_file(name: &str, input: &Value) -> Option<String> {
    if !FILE_TOOLS.contains(&name) {
        return None;
    }
    ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|key| input.get(key).and_then(Value::as_str))
        .filter(|path| !path.is_empty())
        .map(str::to_string)
}

/// Where the agent's work in progress ends: the last block drawn, past the person's messages. A message sent into the
/// running turn lands after the call the agent is in, and does not end that call. Nor does another session's message.
pub fn work_tail(blocks: &[Block]) -> Option<usize> {
    blocks.iter().rposition(|block| {
        !matches!(
            block,
            Block::Queued { .. } | Block::Plan(_) | Block::User { .. } | Block::Inbox(_)
        )
    })
}

/// The question the agent waits on, if any: the latest unanswered one.
pub fn pending_approval(blocks: &[Block]) -> Option<&Block> {
    blocks
        .iter()
        .rev()
        .find(|block| matches!(block, Block::Approval { answer: None, .. }))
}

/// What the planning session is told when its plan goes to a new session (`plan.ts`'s `MOVED_ON`); its plan's row
/// then reads "Moved to a new session".
pub const MOVED_ON: &str =
    "The user is implementing this plan in a new session. Do not implement it here. Stop and wait.";

/// A message's time as the Nexus app shows it under the message (Nexus UI's `relativeMessageTime`): "Just now",
/// "5 minutes ago", "1 hour ago", "3 days ago".
pub fn message_time(at_ms: i64, now_ms: i64) -> String {
    let seconds = (now_ms - at_ms).max(0) / 1000;
    if seconds < 60 {
        return "Just now".into();
    }
    let (size, unit) = [
        (31_536_000, "year"),
        (2_592_000, "month"),
        (86_400, "day"),
        (3_600, "hour"),
        (60, "minute"),
    ]
    .into_iter()
    .find(|(size, _)| seconds >= *size)
    .unwrap_or((60, "minute"));
    let count = seconds / size;
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

/// A message's exact time, for its tooltip (`MessageTime`'s `dateStyle: "full", timeStyle: "short"`):
/// "Friday, November 6, 2026 at 3:04 PM".
pub fn message_time_exact(at_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(at_ms)
        .map(|at| {
            at.with_timezone(&chrono::Local)
                .format("%A, %B %-d, %Y at %-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

/// How long ago, as the sidebar's mono ages say it: `now`, `5m`, `3h`, `2d`, `4w`.
/// How long ago, as the Nexus app's `shortAgo` (`status.tsx`): "now", "5m", "3h", "6d", then the
/// local date ("Oct 26").
pub fn age(updated_at_ms: i64, now_ms: i64) -> String {
    let minutes = (now_ms - updated_at_ms).max(0) / 60_000;
    match minutes {
        0 => "now".into(),
        1..=59 => format!("{minutes}m"),
        60..=1439 => format!("{}h", minutes / 60),
        1440..=10079 => format!("{}d", minutes / 1440),
        _ => chrono::DateTime::from_timestamp_millis(updated_at_ms)
            .map(|at| at.with_timezone(&chrono::Local).format("%b %-d").to_string())
            .unwrap_or_default(),
    }
}

/// `blocks` with a one-line notice ("Switched to Opus 5.5") after the person's message that opens a turn on another
/// model than the turn before it. The notice takes the message's event, so it keeps its place as the list updates. A
/// turn still running names no model yet, so its notice comes when it ends. Only the top level counts: a sub-agent's
/// own model is not a switch.
fn mark_model_switches(blocks: Vec<Block>, starts: Vec<i64>) -> (Vec<Block>, Vec<i64>) {
    // Each top-level turn's model, as a name, by the index of the message that opens it.
    let mut opened_on: HashMap<usize, String> = HashMap::new();
    let mut opener: Option<usize> = None;
    for (ix, block) in blocks.iter().enumerate() {
        match block {
            Block::User { from: None, .. } => opener = Some(ix),
            Block::Turn { model, .. } => {
                if let (Some(at), Some(model)) = (opener.take(), model.as_deref()) {
                    opened_on.insert(at, model_label(model));
                }
            }
            _ => {}
        }
    }
    let mut marked = Vec::with_capacity(blocks.len());
    let mut marked_starts = Vec::with_capacity(starts.len());
    let mut last: Option<&String> = None;
    for (ix, (block, start)) in blocks.into_iter().zip(starts).enumerate() {
        marked.push(block);
        marked_starts.push(start);
        let Some(model) = opened_on.get(&ix) else {
            continue;
        };
        if last.is_some_and(|last| last != model) {
            marked.push(Block::Notice(format!("Switched to {model}")));
            marked_starts.push(start);
        }
        last = Some(model);
    }
    (marked, marked_starts)
}

/// `blocks` with a card after each answer for the pages it links to, and one card per page in a turn: a later one
/// (a new version, or a link to a page already written) updates the first.
fn place_pages(blocks: Vec<Block>, starts: Vec<i64>) -> (Vec<Block>, Vec<i64>) {
    let mut placed: Vec<Block> = Vec::with_capacity(blocks.len());
    let mut placed_starts = Vec::with_capacity(starts.len());
    let mut cards: HashMap<(Vec<String>, String), usize> = HashMap::new();
    for (block, start) in blocks.into_iter().zip(starts) {
        let (path, block) = match block {
            Block::Inside { path, block } => (path, *block),
            block => (Vec::new(), block),
        };
        match block {
            Block::User { .. } | Block::Turn { .. } => {
                cards.retain(|(owner, _), _| owner != &path);
                placed.push(in_agent(&path, block));
            }
            Block::Page { .. } => place_page(&mut placed, &mut cards, &path, block),
            Block::Text(text) => {
                let linked = page_links::page_links_in(&text);
                placed.push(in_agent(&path, Block::Text(text)));
                for page in linked {
                    let card = Block::Page {
                        page_id: page.page_id,
                        title: page.label,
                        turn: 0,
                        seq: 0,
                        written: false,
                    };
                    place_page(&mut placed, &mut cards, &path, card);
                }
            }
            block => placed.push(in_agent(&path, block)),
        }
        placed_starts.resize(placed.len(), start);
    }
    (placed, placed_starts)
}

fn in_agent(path: &[String], block: Block) -> Block {
    if path.is_empty() {
        block
    } else {
        Block::Inside {
            path: path.to_vec(),
            block: Box::new(block),
        }
    }
}

/// Add the page card `card`, or update the turn's card for the same page.
fn place_page(
    placed: &mut Vec<Block>,
    cards: &mut HashMap<(Vec<String>, String), usize>,
    path: &[String],
    card: Block,
) {
    let Block::Page {
        page_id,
        title,
        turn,
        seq,
        written,
    } = card
    else {
        return;
    };
    let key = (path.to_vec(), page_id.clone());
    let first = cards
        .get(&key)
        .and_then(|ix| placed.get_mut(*ix))
        .map(|block| match block {
            Block::Inside { block, .. } => block.as_mut(),
            block => block,
        });
    let Some(Block::Page {
        title: first_title,
        turn: first_turn,
        seq: first_seq,
        written: first_written,
        ..
    }) = first
    else {
        cards.insert(key, placed.len());
        placed.push(in_agent(
            path,
            Block::Page {
                page_id,
                title,
                turn,
                seq,
                written,
            },
        ));
        return;
    };
    // A call's title is the page's; a link's text only names a page that has none yet.
    if written {
        (*first_turn, *first_seq, *first_written) = (turn, seq, true);
        if title.is_some() {
            *first_title = title;
        }
    } else if first_title.is_none() {
        *first_title = title;
    }
}
