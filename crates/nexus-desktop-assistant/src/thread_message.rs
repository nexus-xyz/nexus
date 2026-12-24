//! One message of the Assistant's reply, for every app that draws the thread, and the answer while it is written.
//! The page is the host ([`Thread`]): it holds what the messages read, and adds the cards only it has.

use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::thread::{body, bubble, card, card_title, link, notice_error, open_link};
use crate::thread_cards::{Approval, Decides, approval_card, connect_card};
use crate::thread_links::{Links, StepLine, TurningArc, session_card, session_key};
use nexus_assistant::agent::{self as rules, Message};
use nexus_assistant::agent_cards as cards;
use nexus_assistant::pane::Draft;
use nexus_desktop_settings::kit as ui;
use nexus_desktop_ui::motion::TypingDots;
use nexus_desktop_ui::palette::Palette;

/// A message's place in the thread: its entry, and its place in the reply.
pub type Key = (usize, usize);

/// The page that shows the thread.
pub trait Thread: Decides {
    /// The Assistant's name.
    fn name(&self) -> &SharedString;
    /// What the replies carry, read when the thread changed.
    fn links(&self) -> &Links;
    /// The turning arc of the session card `key` ([`session_key`]), while its session runs.
    fn arc(&self, key: &str) -> Option<&Entity<TurningArc>>;
    /// An answer's Markdown view, made once ([`answer`]).
    fn answer_view(&mut self, key: Key, text: &str, cx: &mut Context<Self>) -> Entity<TextViewState>;
    /// A session card's desktop link was clicked.
    fn open_draft(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>);

    /// Nexus's bubble in its place. Desktop adds the tapbacks.
    fn framed(&self, _: Key, bubble: Div, _: Palette, _: &mut Context<Self>) -> AnyElement {
        bubble.into_any_element()
    }

    /// The cards under an answer that only this app has.
    fn own_cards(&mut self, _: Key, _: Palette, _: &mut Context<Self>) -> Vec<AnyElement> {
        Vec::new()
    }

    /// The notice `message`, when this app draws it another way than as a bubble.
    fn own_notice(&mut self, _: Key, _message: &Message, _: Palette, _: &mut Context<Self>) -> Option<AnyElement> {
        None
    }
}

/// An answer's Markdown view, with its long links shown short.
pub fn answer(text: &str, cx: &mut App) -> Entity<TextViewState> {
    cx.new(|cx| TextViewState::markdown(&nexus_desktop_ui::short_links::short_links(text), cx))
}

/// An answer's session cards (A1·5), as the thread read them.
fn session_cards<V: Thread>(view: &V, key: Key, palette: Palette, cx: &mut Context<V>) -> Vec<Stateful<Div>> {
    let Some(links) = view.links().messages.get(&key) else {
        return Vec::new();
    };
    links
        .sessions
        .iter()
        .enumerate()
        .map(|(ix, session)| {
            let arc = view.arc(&session_key(&session.url));
            session_card(
                (key.0 * 100 + key.1) * 10 + ix,
                session,
                arc,
                palette,
                cx.listener(|view: &mut V, url: &String, window, cx| view.open_draft(url, window, cx)),
            )
        })
        .collect()
}

/// One message of the agent's reply, as Nexus UI's `AgentReplyView`, with the desktop's own write card. An answer
/// or a note is a bubble; a card only when it carries an action (A1·A rules).
pub fn message<V: Thread>(
    view: &mut V,
    key: Key,
    message: &Message,
    tail: bool,
    palette: Palette,
    cx: &mut Context<V>,
) -> AnyElement {
    match message {
        Message::Answer {
            text,
            sources,
            ai_notice,
            ..
        } => {
            let words = view.answer_view(key, text, cx);
            let sources: Vec<(String, String)> = sources
                .iter()
                .filter_map(|source| {
                    let url = rules::safe_url(&source.url)?;
                    let title = if source.title.is_empty() {
                        nexus_desktop_ui::short_links::short_url(&url, nexus_desktop_ui::short_links::SHORT_URL_CHARS)
                    } else {
                        source.title.clone()
                    };
                    Some((title, url))
                })
                .collect();
            let answer = bubble(palette, tail).child(nexus_desktop_ui::prose::prose(
                nexus_desktop_ui::external_link::text_view(&words)
                    .selectable(true)
                    .on_link_click(|href, _, _, cx| open_link(href, cx)),
                palette,
            ));
            v_flex()
                .w_full()
                .items_start()
                .gap(px(4.))
                .child(view.framed(key, answer, palette, cx))
                .when(!sources.is_empty(), |column| {
                    column.child(
                        v_flex()
                            .pl(px(4.))
                            .pt(px(2.))
                            .gap(px(2.))
                            .child(ui::label("Sources", palette))
                            .children(sources.into_iter().enumerate().map(|(ix, (title, url))| {
                                link(
                                    ("agent-source", key.0 * 1000 + key.1 * 100 + ix),
                                    format!("{}. {title}", ix + 1),
                                    url,
                                    palette,
                                )
                            })),
                    )
                })
                .when(*ai_notice, |column| {
                    column.child(ui::note("AI can make mistakes. Check what matters.", palette).pl(px(4.)))
                })
                .children(
                    cards::answer_connects(message)
                        .into_iter()
                        .enumerate()
                        .map(|(ix, connect)| {
                            connect_card((key.0 * 100 + key.1) * 10 + ix, connect, view.name(), palette)
                        }),
                )
                .children(session_cards(view, key, palette, cx))
                .children(view.own_cards(key, palette, cx))
                .into_any_element()
        }
        Message::Refused { detail, billing_url } => card(palette)
            .child(card_title("Refused", palette))
            .child(body(detail.clone(), palette))
            .when_some(billing_url.as_deref().and_then(rules::safe_url), |card, url| {
                card.child(link(
                    ("agent-billing", key.0 * 100 + key.1),
                    "Open billing",
                    url,
                    palette,
                ))
            })
            .into_any_element(),
        Message::PendingAction { .. } => match Approval::of(view.decisions().resolve(message)) {
            Some(approval) => approval_card(view, key.0 * 100 + key.1, approval, cx).into_any_element(),
            None => div().into_any_element(),
        },
        Message::Notice { text, .. } => {
            if let Some(own) = view.own_notice(key, message, palette, cx) {
                return own;
            }
            view.framed(key, bubble(palette, tail).child(text.clone()), palette, cx)
        }
        Message::Insight { text, url } => match rules::safe_url(url) {
            Some(url) => card(palette)
                .child(body(text.clone(), palette))
                .child(link(("agent-insight", key.0 * 100 + key.1), "Open it", url, palette))
                .into_any_element(),
            None => view.framed(key, bubble(palette, tail).child(text.clone()), palette, cx),
        },
        Message::Memories { enabled, notes } => {
            let heading = nexus_assistant::agent_memory::thread_memory_heading(*enabled, notes.is_empty(), view.name());
            let bubble = bubble(palette, tail);
            let bubble = if *enabled && !notes.is_empty() {
                bubble.child(
                    v_flex()
                        .child(heading)
                        .children(notes.iter().map(|note| format!("• {}", note.text))),
                )
            } else {
                bubble.child(heading)
            };
            view.framed(key, bubble, palette, cx)
        }
        Message::Forgotten { count, notes } => {
            let lines = nexus_assistant::agent_memory::thread_forgotten_lines(u64::from(*count), notes);
            view.framed(key, bubble(palette, tail).child(v_flex().children(lines)), palette, cx)
        }
        Message::Error { request_id, cut } => {
            let what = if *cut {
                "The answer was cut off before it finished.".to_string()
            } else {
                format!("{} could not finish this answer.", view.name())
            };
            let request = request_id
                .as_deref()
                .map(|id| format!(" Request {id}."))
                .unwrap_or_default();
            notice_error(format!("{what}{request}"), palette).into_any_element()
        }
        Message::Unknown => div().into_any_element(),
    }
}

/// The answer while it is written: the live step line, then the typing dots, then its words in `view`.
pub fn draft(
    draft: &Draft,
    view: Option<&Entity<TextViewState>>,
    step: &Entity<StepLine>,
    typing: &Entity<TypingDots>,
    palette: Palette,
) -> AnyElement {
    match view.filter(|_| !draft.text.is_empty()) {
        // Thinking (A1·C b): the breathing mark and the live step line, no bubble.
        _ if draft.thinking_line().is_some() => div()
            .h(px(34.))
            .flex()
            .items_center()
            .child(step.clone())
            .into_any_element(),
        Some(view) => bubble(palette, true)
            .child(nexus_desktop_ui::prose::prose(
                nexus_desktop_ui::external_link::text_view(view)
                    .selectable(true)
                    .stream_fade(true),
                palette,
            ))
            .into_any_element(),
        // Typing (A1·C·c), once the answer has a model and no tool runs: three dots in a 34 px bubble.
        None => h_flex()
            .h(px(34.))
            .px(px(14.))
            .rounded_tl(px(18.))
            .rounded_tr(px(18.))
            .rounded_br(px(18.))
            .rounded_bl(px(6.))
            .bg(palette.selected)
            .child(typing.clone())
            .into_any_element(),
    }
}
