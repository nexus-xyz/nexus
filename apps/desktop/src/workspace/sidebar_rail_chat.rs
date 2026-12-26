//! The new design's Chat tab (`sidebar_rail.rs`): every conversation in one list. The organization's channels and
//! direct messages come first, drawn by the channels' own view, and the chats with Nexus after them, newest first.
//! Without channels (no organization, or one without them) the chats are the whole list.

use gpui_kit::assets::IconName as Lucide;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Sidebar;
use super::rail::{column, empty, list_head};
use crate::i18n::tr;
use crate::palette::Palette;
use crate::ui::buttons::{focusable, icon_slot};
use crate::workspace::channels::ChannelsOpen;
use crate::workspace::{View, Workspace, glyph};

pub(super) fn list(ws: &Workspace, sb: &Sidebar, palette: Palette, cx: &mut Context<Workspace>) -> AnyElement {
    let channels = ChannelsOpen::available(ws, cx);
    let list = column("rail-chat-list").child(list_head(tr("Chat")));
    let now = crate::code::now_ms();
    let mut chats = ws.chat_sessions.rows(cx).to_vec();
    chats.sort_by_key(|chat| std::cmp::Reverse(chat.at_ms.unwrap_or(i64::MIN)));
    let line = chats
        .is_empty()
        .then(|| no_chats(ws.account_gateway().is_some(), ws.chat_sessions.state(cx)))
        .map(|line| empty(line, palette));
    if !channels {
        let rows = chats
            .iter()
            .map(|chat| ws.render_chat_row(sb, chat, false, false, now, palette, cx));
        return list.children(rows).children(line).into_any_element();
    }
    let folded = sb.chats_folded;
    let rows: Vec<AnyElement> = if folded {
        Vec::new()
    } else {
        chats
            .iter()
            .map(|chat| ws.render_chat_row(sb, chat, false, true, now, palette, cx))
            .collect()
    };
    list.map(|list| match &ws.org_scope.board {
        Some(board) => list.child(board.navigation()),
        None => list.child(empty(tr("Loading channels…"), palette)),
    })
    .child(chats_head(sb, folded, palette))
    .children(rows)
    // Under its head, as the lines of the sections above.
    .children(line.filter(|_| !folded).map(|line| div().pl(px(20.)).child(line)))
    .into_any_element()
}

/// Why the chats have no rows.
fn no_chats(account: bool, chats: &crate::workspace::chat_sessions::ChatSessions) -> SharedString {
    if !account {
        tr("Sign in to see your sessions.")
    } else if chats.error().is_some() {
        tr("Couldn't load sessions.")
    } else if !chats.loaded() {
        tr("Loading sessions…")
    } else {
        tr("No sessions yet.")
    }
}

/// The head over the chats with Nexus, as the heads over the channels and direct messages (`channels/view/navigation.rs`).
fn chats_head(sb: &Sidebar, folded: bool, palette: Palette) -> impl IntoElement {
    let name = tr("Sessions with Nexus");
    let (chevron, does) = if folded {
        (Lucide::ChevronRight, tr("Show"))
    } else {
        (Lucide::ChevronDown, tr("Hide"))
    };
    focusable(h_flex().id("rail-chats-head"), palette)
        .debug_selector(|| "rail-chats-head".into())
        .role(gpui_kit::accesskit::Role::Button)
        .aria_label(format!("{does} {name}"))
        .aria_expanded(!folded)
        .flex_none()
        .h(px(28.))
        .px(px(8.))
        .gap(px(8.))
        .rounded(px(crate::tokens::radius::CONTROL))
        .cursor_pointer()
        .hover(move |style| style.bg(palette.hover))
        .child(icon_slot(glyph(chevron, palette.secondary)))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.text_3())
                .child(name),
        )
        .on_click(sb.on(|sb, _: &ClickEvent, _, cx| {
            sb.chats_folded = !sb.chats_folded;
            cx.notify();
        }))
}

/// The Chat tab was picked: the channel or direct message last open comes back, as the Inbox tab opens the Inbox. A
/// chat with Nexus on screen is a conversation too, and stays.
pub(super) fn resume(ws: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if in_chat(ws, cx) {
        ChannelsOpen::prepare(ws, window, cx);
    } else {
        ChannelsOpen::open(ws, window, cx);
    }
}

pub(super) fn in_chat(ws: &Workspace, cx: &App) -> bool {
    matches!(ws.view, View::Chat) && ws.open_chat.head(cx).id().is_some()
}

/// The Work tab was picked: the session or page a conversation covered shows again.
pub(super) fn leave(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    if std::mem::take(&mut ws.org_scope.board_active) {
        cx.notify();
    }
}
