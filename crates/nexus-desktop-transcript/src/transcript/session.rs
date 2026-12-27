//! The rows the session page draws its own way, for a host that is one ([`TranscriptHost::SESSION`]): tool calls with
//! their counts, output box and folded diffs, a failed call, a sub-agent and its end, a setup script, a watched
//! command, another session's message, and a turn's footer with its time.

use std::rc::Rc;

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;
use nexus_desktop_ui::i18n::tr;
use nexus_desktop_ui::motion;
use nexus_desktop_ui::palette::Palette;
use nexus_session_types::event::{Sender, SessionAgent};

use super::rows::toggle;
use super::{TranscriptHost, copy};
use crate::app_action_row::{Clicks, UndoLook, app_action_row, words};
use crate::code_blocks::Block;
use crate::code_turns::turn_answer;
use crate::rows::{FailedTool, agent_row, failed_tool, mark_view, render_agent_end};
use crate::setup_row::{SetupState, setup_row};
use crate::turn_footer::{Look, TurnFooter, turn_footer};
use crate::watched_row::watched_row;
use crate::{diff_fold, message_fold as fold, read, tool_call};

/// A click no row takes: what a host leaves out does not show.
type NoClick = fn(&ClickEvent, &mut Window, &mut App);

pub(super) fn setup_key(id: &str) -> String {
    format!("setup:{id}")
}

fn app_action_key(at_ms: i64) -> String {
    format!("app-action:{at_ms}")
}

pub(super) fn message_key(seq: i64) -> String {
    format!("message:{seq}")
}

pub(super) fn inbox_key(id: i64) -> String {
    format!("inbox:{id}")
}

/// Block `ix` as the session page draws it, or None when every transcript draws it the same way.
pub(super) fn draw<H: TranscriptHost>(
    host: &H,
    ix: usize,
    block: &Block,
    palette: Palette,
    cx: &mut Context<H>,
) -> Option<AnyElement> {
    let row = match block {
        Block::Tool {
            name,
            summary,
            call,
            error,
            ..
        } => match error {
            Some(error) => failed(host, ix, (name, summary), &call.id, error, palette, cx),
            None => call_row(host, ix, (name, summary), call, palette, cx),
        },
        Block::Agent(row) => {
            let call = row.call_id.clone();
            agent_row(
                row,
                host.state().agents.contains(&call),
                mark_view(row.mark(), palette),
                palette,
                None::<NoClick>,
                cx.listener(move |this, _, _, cx| {
                    let agents = &mut this.state_mut().agents;
                    if !agents.remove(&call) {
                        agents.insert(call.clone());
                    }
                    cx.notify();
                }),
            )
            .into_any_element()
        }
        Block::AgentEnd(end) => render_agent_end(end, None, palette),
        Block::Setup(row) => {
            let key = setup_key(&row.id);
            setup_row(
                ix,
                row,
                SetupState {
                    open: host.state().open.contains(&key),
                    stopping: false,
                    scroll: None,
                },
                palette,
                cx.listener(move |this, _, _, cx| toggle(this, &key, cx)),
                None::<NoClick>,
            )
        }
        Block::Watched(notice) => watched_row(ix, notice, palette, None::<NoClick>),
        // Here the row only says what the agent did, and whether it was undone: the window that runs the session
        // offers its Undo and opens what it touched (`workspace/app_action_row.rs`).
        Block::AppAction { notice, undone } => {
            let key = app_action_key(notice.at_ms);
            let look = if *undone { UndoLook::Undone } else { UndoLook::Quiet };
            app_action_row(
                ix,
                &words(notice, |_| None),
                host.state().open.contains(&key),
                look,
                palette,
                Clicks {
                    toggle: Some(cx.listener(move |this, _, _, cx| toggle(this, &key, cx))),
                    undo: None::<NoClick>,
                    open: Vec::new(),
                },
            )
        }
        Block::User {
            seq,
            at,
            text,
            images,
            from: Some(Sender::Session { thread_id, title }),
            ..
        } => linked(
            host,
            Linked {
                key: message_key(*seq),
                id: *seq,
                at: *at,
                text,
                images: *images,
                session: thread_id,
                title,
                agent: None,
            },
            palette,
            cx,
        ),
        Block::Inbox(message) => {
            let Sender::Session { thread_id, title } = &message.from;
            linked(
                host,
                Linked {
                    key: inbox_key(message.inbox_id),
                    // Its own keys in the copied and hovered slots, apart from the events' seqs and the turns' keys.
                    id: i64::MIN / 2 + message.inbox_id,
                    at: message.at,
                    text: &message.text,
                    images: 0,
                    session: thread_id,
                    title,
                    agent: message.agent,
                },
                palette,
                cx,
            )
        }
        Block::Turn { .. } => turn(host, ix, block, palette, cx)?,
        // The agent's to-do list and the messages that wait are in the dock.
        Block::Plan(_) | Block::Queued { .. } => div().into_any_element(),
        _ => return None,
    };
    Some(row)
}

fn failed<H: TranscriptHost>(
    host: &H,
    ix: usize,
    (name, summary): (&str, &str),
    id: &str,
    error: &str,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    let call = id.to_string();
    failed_tool(
        FailedTool {
            ix,
            call_id: id,
            name,
            summary,
            error,
            open: host.state().open.contains(id),
            marks: Vec::new(),
            couldnt_start: false,
        },
        palette,
        cx.listener(move |this, _, _, cx| toggle(this, &call, cx)),
        None::<NoClick>,
    )
}

fn call_row<H: TranscriptHost>(
    host: &H,
    ix: usize,
    (name, summary): (&str, &str),
    call: &read::ToolCall,
    palette: Palette,
    cx: &mut Context<H>,
) -> AnyElement {
    let state = host.state();
    let (hover, open, all) = (call.id.clone(), call.id.clone(), call.id.clone());
    let this = cx.weak_entity();
    let row = tool_call::CallRow {
        ix,
        name,
        summary,
        call,
        running: call.output.is_none() && host.running(ix),
        open: state.open.contains(&call.id),
        hovered: state.hovered_tool.as_ref() == Some(&call.id),
        all: state.all_output.contains(&call.id),
        shown_diffs: &state.shown_diffs,
        marks: Vec::new(),
        under: Vec::new(),
    };
    let clicks = tool_call::Clicks {
        hover: Box::new(cx.listener(move |this, hovered: &bool, _, cx| {
            let slot = &mut this.state_mut().hovered_tool;
            if *hovered {
                *slot = Some(hover.clone());
            } else if slot.as_ref() == Some(&hover) {
                *slot = None;
            }
            cx.notify();
        })),
        row: Box::new(cx.listener(move |this, _, _, cx| toggle(this, &open, cx))),
        show_all: Box::new(cx.listener(move |this, _, _, cx| {
            this.state_mut().all_output.insert(all.clone());
            cx.notify();
        })),
        diff: Rc::new(move |key, action, _, cx| {
            // The view may be gone by now: then there is no diff to open.
            this.update(cx, |this, cx| {
                diff_fold::apply(&mut this.state_mut().shown_diffs, key, action);
                cx.notify();
            })
            .ok();
        }),
        changes: None,
    };
    tool_call::call_row(row, clicks, palette)
}

/// Another session's message, however it came.
struct Linked<'a> {
    /// The key its fold opens by, in `RowState::open`.
    key: String,
    /// Its key in the hovered and copied slots.
    id: i64,
    at: i64,
    text: &'a str,
    images: usize,
    session: &'a str,
    title: &'a str,
    agent: Option<SessionAgent>,
}

fn linked<H: TranscriptHost>(host: &H, message: Linked<'_>, palette: Palette, cx: &mut Context<H>) -> AnyElement {
    let Linked {
        key,
        id,
        at,
        text,
        images,
        session,
        title,
        agent,
    } = message;
    let state = host.state();
    // A short message with no images shows whole; it has nothing to fold.
    let folds = images > 0 || fold::foldable(text);
    let open = !folds || state.open.contains(&key);
    let copied = state.copied == Some(id);
    let shown = copied || state.hovered_message == Some(id);
    let group = format!("session-message-{id}");
    let actions = h_flex()
        .flex_none()
        .gap(px(2.))
        .when(host.opens(session), |actions| {
            let session = session.to_string();
            actions.child(
                fold::icon_button(
                    ("session-message-open", id as u64),
                    Lucide::ArrowUpRight,
                    tr("Open session"),
                    palette,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.open_session(&session, window, cx);
                })),
            )
        })
        .child({
            let text = text.to_string();
            let (icon, tip) = if copied {
                (Lucide::Check, tr("Copied"))
            } else {
                (Lucide::Copy, tr("Copy agent message"))
            };
            fold::icon_button(("session-message-copy", id as u64), icon, tip, palette).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    copy(this, id, text.clone(), cx);
                },
            ))
        });
    let head = fold::fold_head(group.clone(), folds.then_some(open), palette)
        .child(fold::label(
            SharedString::from(tr("Message from ").trim_end().to_string()),
            group,
            palette,
        ))
        .child(fold::session_title(title, palette))
        .when_some(agent, |row, agent| row.child(fold::tag(agent.label(), palette)))
        .child(div().flex_1())
        .child(motion::fade_to(
            actions,
            ("session-message-actions", id as u64),
            if shown { 1. } else { 0. },
        ))
        // Folded, the row says how many lines and images wait inside.
        .when(!open, |row| row.children(fold::lines_count(text, palette)))
        .when(!open && images > 0, |row| row.child(fold::image_count(images, palette)))
        .when(at > 0, |row| {
            row.child(fold::facts(read::age(at, read::now_ms()), palette))
        })
        .when(folds, |row| {
            row.on_click(cx.listener(move |this, _, _, cx| toggle(this, &key, cx)))
        });
    fold::text_fold(id, head, text, open, None, palette)
        .id(("session-message", id as u64))
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            let slot = &mut this.state_mut().hovered_message;
            if *hovered {
                *slot = Some(id);
            } else if *slot == Some(id) {
                *slot = None;
            }
            cx.notify();
        }))
        .into_any_element()
}

fn turn<H: TranscriptHost>(
    host: &H,
    ix: usize,
    block: &Block,
    palette: Palette,
    cx: &mut Context<H>,
) -> Option<AnyElement> {
    let Block::Turn {
        seq,
        at,
        status,
        duration_ms,
        cost_usd,
        tokens,
        model,
        agent,
        reverted,
    } = block
    else {
        return None;
    };
    let copy_key = -seq - 1;
    let copied = host.state().copied == Some(copy_key);
    let action = host.turn_action(ix, palette, cx);
    let hovered = host.state().hovered_turn.is_some_and(|(_, turn)| turn == *seq);
    let shown = copied || action.is_some() || hovered;
    let turn = TurnFooter {
        seq: *seq,
        at: *at,
        status: *status,
        duration_ms: *duration_ms,
        cost_usd: *cost_usd,
        tokens: *tokens,
        model: model.clone(),
        agent: *agent,
        reverted: *reverted,
        answer: turn_answer(host.blocks(), ix),
    };
    let answer = turn.answer.clone().unwrap_or_default();
    let look = Look {
        shown,
        copied,
        frame: host.state().footer_frame(copy_key, shown, cx),
        cost: host.shows_cost(),
        agent: Some(agent.unwrap_or_else(|| host.agent(ix))),
    };
    let copy = cx.listener(move |this, _, _, cx| copy(this, copy_key, answer.clone(), cx));
    Some(turn_footer(&turn, look, action.into_iter().collect(), palette, copy).into_any_element())
}
