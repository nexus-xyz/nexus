//! The strip under the composer's box. The box keeps one line: attach, the text, and the buttons that act on it
//! (`composer.rs`). Everything that says where the work runs and who runs it moves here, under the box: where on the
//! left (project, workspace, machine), how on the right (account, model and effort, permissions, usage, stash).
//! In a Code session the left holds the activity pill instead, since the session's title names where it runs.
//!
//! This file decides which strip shows; `Workspace::render_composer_strip` (`composer.rs`) draws it.

/// Which strip the composer draws, by the view it serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StripKind {
    /// A new session's Home: the where line, then the launch chips (account, model, effort, mode) and usage.
    Home { plain: bool },
    /// An empty chat on its own screen: "No project" and the machine, then the chat's model chips.
    NewChat,
    /// An open chat, or the Nexus panel's: the chat's model and team chips.
    Chat,
    /// A Code session: the activity pill, then the session's model, effort and mode chips and usage.
    Session,
    /// No strip.
    None,
}

/// The facts the strip's kind follows from, read from the Workspace (`Workspace::strip_facts`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StripFacts {
    pub view: StripView,
    /// Home with no project: the where line reads "No project".
    pub plain: bool,
    /// The chat has no messages yet (and is not still loading them).
    pub empty_chat: bool,
    /// The composer is the Nexus panel's.
    pub panel: bool,
}

/// The views a composer serves, as the strip tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StripView {
    Home,
    Chat,
    Code,
    Other,
}

/// The strip a composer draws.
pub(super) fn strip_kind(facts: StripFacts) -> StripKind {
    match facts.view {
        StripView::Home => StripKind::Home { plain: facts.plain },
        StripView::Chat if facts.empty_chat && !facts.panel => StripKind::NewChat,
        StripView::Chat => StripKind::Chat,
        StripView::Code => StripKind::Session,
        StripView::Other => StripKind::None,
    }
}

/// The strip that leaves while a session just started trades the home's chips for its own: a chat's start leaves the
/// new chat's strip, a Code session's start the home's.
pub(super) fn leaving_kind(arriving: StripKind, plain: bool) -> StripKind {
    match arriving {
        StripKind::Chat | StripKind::NewChat => StripKind::NewChat,
        _ => StripKind::Home { plain },
    }
}

/// Whether Send shows in the box's line. At rest it comes only once there is something to send (text, a file, a
/// reply, a diff comment), as Claude's composer does; it may still be faded then (a block or a budget, which its
/// tooltip names). While a turn runs, a Code session's Send queues, so it shows once it can send; a chat's Queue
/// stands in its place. A session just started keeps the home's Send while the home's chips leave (`trading`).
pub(super) fn send_shown(has_draft: bool, busy: bool, code: bool, enabled: bool, trading: bool) -> bool {
    trading || if busy { code && enabled } else { has_draft }
}

#[cfg(test)]
#[path = "composer_strip_tests.rs"]
mod tests;
