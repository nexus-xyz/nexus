//! The Assistant's child cards for a native shell (`ASSISTANT.md`, "Child cards"): the sessions a conversation started,
//! as Gateway lists them (`GET /v1/agents/conversations/{id}/children`), read strictly. The words and rules are those
//! of Nexus UI's `lib/agent-children.ts`; `tests/fixtures/assistant_children.json` is the response both read.
//!
//! The lifecycle names are those of `lifecycles.yaml`. Every rule below is a `match` over [`Lifecycle`] with no
//! wildcard arm, so a new state does not compile until each rule names it. A state Gateway does not send is
//! `None`: the card says *Unknown* and offers no action.

use nexus_client::agent_routes;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    Starting,
    Running,
    NeedsYou,
    Idle,
    Asleep,
    Failed,
    Stopped,
}

impl Lifecycle {
    pub const ALL: [Lifecycle; 7] = [
        Lifecycle::Starting,
        Lifecycle::Running,
        Lifecycle::NeedsYou,
        Lifecycle::Idle,
        Lifecycle::Asleep,
        Lifecycle::Failed,
        Lifecycle::Stopped,
    ];

    /// The id in `lifecycles.yaml` and on the wire.
    pub const fn id(self) -> &'static str {
        match self {
            Lifecycle::Starting => "starting",
            Lifecycle::Running => "running",
            Lifecycle::NeedsYou => "needs-you",
            Lifecycle::Idle => "idle",
            Lifecycle::Asleep => "asleep",
            Lifecycle::Failed => "failed",
            Lifecycle::Stopped => "stopped",
        }
    }

    fn parse(id: &str) -> Option<Lifecycle> {
        Lifecycle::ALL.into_iter().find(|state| state.id() == id)
    }

    pub const fn word(self) -> &'static str {
        match self {
            Lifecycle::Starting => "Starting",
            Lifecycle::Running => "Running",
            Lifecycle::NeedsYou => "Needs you",
            Lifecycle::Idle => "Idle",
            Lifecycle::Asleep => "Asleep",
            Lifecycle::Failed => "Failed",
            Lifecycle::Stopped => "Stopped",
        }
    }

    /// The card stays open while the session works or waits; a resting or ended one collapses to its outcome.
    pub const fn open(self) -> bool {
        match self {
            Lifecycle::Starting | Lifecycle::Running | Lifecycle::NeedsYou => true,
            Lifecycle::Idle | Lifecycle::Asleep | Lifecycle::Failed | Lifecycle::Stopped => false,
        }
    }

    /// Stop has something to stop while the session works or waits.
    pub const fn can_stop(self) -> bool {
        self.open()
    }

    /// A message reaches a working, waiting, idle or sleeping session; sending work wakes it (`wake`).
    pub const fn can_tell(self) -> bool {
        match self {
            Lifecycle::Running | Lifecycle::NeedsYou | Lifecycle::Idle | Lifecycle::Asleep => true,
            Lifecycle::Starting | Lifecycle::Failed | Lifecycle::Stopped => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    /// `cs_` and 40 hex digits.
    pub id: String,
    pub title: String,
    pub agent: String,
    pub model: Option<String>,
    /// Who pays: `nexus`, `plan` or `key`.
    pub payer: String,
    pub repo: Option<String>,
    pub lifecycle: Option<Lifecycle>,
    pub error: Option<String>,
}

impl Child {
    pub fn word(&self) -> &'static str {
        self.lifecycle.map_or("Unknown", Lifecycle::word)
    }

    pub fn open(&self) -> bool {
        self.lifecycle.is_some_and(Lifecycle::open)
    }

    pub fn can_stop(&self) -> bool {
        self.lifecycle.is_some_and(Lifecycle::can_stop)
    }

    pub fn can_tell(&self) -> bool {
        self.lifecycle.is_some_and(Lifecycle::can_tell)
    }

    /// The card's one line: why it failed, else its state. Never a step log.
    pub fn line(&self) -> String {
        match (self.lifecycle, &self.error) {
            (Some(Lifecycle::Failed), Some(error)) => error.clone(),
            _ => self.word().to_string(),
        }
    }

    /// Agent and model, as the header says them.
    pub fn who(&self) -> String {
        match &self.model {
            Some(model) => format!("{} · {model}", self.agent),
            None => self.agent.clone(),
        }
    }
}

/// Who pays, as the card says it.
pub fn payer_line(payer: &str) -> &'static str {
    match payer {
        "plan" => "Paid by Your plan",
        "key" => "Paid by Your key",
        _ => "Paid by Nexus",
    }
}

/// A session's id: `cs_` and 40 lowercase hex digits. Nothing else gets an action.
pub fn valid_id(id: &str) -> bool {
    id.strip_prefix("cs_")
        .is_some_and(|rest| rest.len() == 40 && rest.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

fn text(row: &Value, key: &str) -> Option<String> {
    row.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// One child, or `None` for a row that is not one: a row with a bad id never gets an action.
pub fn child_of(row: &Value) -> Option<Child> {
    let id = text(row, "id").filter(|id| valid_id(id))?;
    Some(Child {
        id,
        title: text(row, "title")?,
        agent: text(row, "agent")?,
        payer: text(row, "payer")?,
        model: text(row, "model"),
        repo: text(row, "repo"),
        lifecycle: row.get("lifecycle").and_then(Value::as_str).and_then(Lifecycle::parse),
        error: text(row, "error"),
    })
}

/// `{ "children": [...] }` as Gateway answers, or `None` for any other body: a failed read keeps the cards.
pub fn children_of(body: &Value) -> Option<Vec<Child>> {
    Some(body.get("children")?.as_array()?.iter().filter_map(child_of).collect())
}

/// `POST /v1/sessions/{id}/stop`, for a valid id.
pub fn stop_path(id: &str) -> Option<String> {
    valid_id(id).then(|| agent_routes::session_stop(id))
}

/// `POST /v1/sessions/{id}/messages` and its body `{ "text" }`, for a valid id and a non-blank text of at most
/// [`MAX_TEXT_CHARS`].
pub fn tell(id: &str, text: &str) -> Option<(String, Value)> {
    let fits = !text.trim().is_empty() && text.chars().count() <= MAX_TEXT_CHARS;
    (valid_id(id) && fits).then(|| (agent_routes::session_messages(id), serde_json::json!({ "text": text })))
}

/// The longest message a session takes from Nexus (`SESSION_PROMPT_CHARS` of the agents service).
pub const MAX_TEXT_CHARS: usize = 8_000;

/// Where `GET` lists a conversation's children, or `None` for an id that is not a conversation's.
pub fn children_path(conversation: &str) -> Option<String> {
    let fits = !conversation.is_empty()
        && conversation.len() <= 128
        && conversation
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'));
    fits.then(|| agent_routes::conversation_children(conversation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FIXTURE: &str = include_str!("../tests/fixtures/assistant_children.json");
    const ID: &str = "cs_dddddddddddddddddddddddddddddddddddddddd";

    fn child(lifecycle: Option<Lifecycle>) -> Child {
        Child {
            id: ID.into(),
            title: "Job".into(),
            agent: "claude".into(),
            model: None,
            payer: "nexus".into(),
            repo: None,
            lifecycle,
            error: None,
        }
    }

    fn ids(pick: impl Fn(Lifecycle) -> bool) -> Vec<&'static str> {
        Lifecycle::ALL
            .into_iter()
            .filter(|state| pick(*state))
            .map(Lifecycle::id)
            .collect()
    }

    #[test]
    fn every_state_has_its_word_in_the_specs_order() {
        let words: Vec<_> = Lifecycle::ALL.map(Lifecycle::word).into();
        assert_eq!(
            words,
            [
                "Starting",
                "Running",
                "Needs you",
                "Idle",
                "Asleep",
                "Failed",
                "Stopped"
            ]
        );
        assert_eq!(
            Lifecycle::ALL.map(Lifecycle::id),
            [
                "starting",
                "running",
                "needs-you",
                "idle",
                "asleep",
                "failed",
                "stopped"
            ]
        );
    }

    #[test]
    fn a_card_is_open_while_the_session_works_or_waits() {
        assert_eq!(ids(Lifecycle::open), ["starting", "running", "needs-you"]);
    }

    #[test]
    fn stop_applies_while_it_works_or_waits_and_tell_reaches_every_session_a_message_wakes() {
        assert_eq!(ids(Lifecycle::can_stop), ["starting", "running", "needs-you"]);
        assert_eq!(ids(Lifecycle::can_tell), ["running", "needs-you", "idle", "asleep"]);
    }

    #[test]
    fn an_unknown_state_says_unknown_and_offers_nothing() {
        let unknown = child(None);
        assert_eq!(
            (unknown.word(), unknown.open(), unknown.can_stop(), unknown.can_tell()),
            ("Unknown", false, false, false)
        );
    }

    #[test]
    fn a_failed_child_says_why_and_any_other_says_its_state() {
        let failed = Child {
            error: Some("The machine failed.".into()),
            ..child(Some(Lifecycle::Failed))
        };
        assert_eq!(failed.line(), "The machine failed.");
        let running = Child {
            error: Some("ignored".into()),
            ..child(Some(Lifecycle::Running))
        };
        assert_eq!(running.line(), "Running");
    }

    #[test]
    fn the_shared_fixture_reads_as_three_children() {
        let children =
            children_of(&serde_json::from_str(FIXTURE).expect("the fixture is JSON")).expect("the fixture is a list");
        assert_eq!(children.len(), 3);
        let first = &children[0];
        assert_eq!(
            (first.title.as_str(), first.who().as_str(), first.lifecycle),
            (
                "Fix the failing decoder tests",
                "claude · claude-opus-5-5",
                Some(Lifecycle::NeedsYou)
            )
        );
        assert_eq!(first.repo.as_deref(), Some("acme/cortex-sim"));
        assert_eq!(payer_line(&first.payer), "Paid by Your plan");
        assert_eq!(
            (children[1].lifecycle, children[1].line().as_str()),
            (
                Some(Lifecycle::Failed),
                "The session's cloud machine failed or was deleted."
            )
        );
        assert_eq!(children[2].lifecycle, None);
    }

    #[test]
    fn a_row_that_is_not_a_child_or_has_a_bad_id_is_dropped() {
        let good = json!({ "id": ID, "title": "T", "agent": "claude", "payer": "nexus", "lifecycle": "running" });
        let body = json!({ "children": [good, { "id": "cs_nope", "title": "T", "agent": "a", "payer": "p" }, { "id": ID, "title": "", "agent": "a", "payer": "p" }, null, "x"] });
        assert_eq!(children_of(&body).expect("a list").len(), 1);
    }

    #[test]
    fn a_body_that_is_not_a_list_is_none_so_a_failed_read_keeps_the_cards() {
        for body in [json!({}), json!({ "children": "x" }), json!(null)] {
            assert_eq!(children_of(&body), None);
        }
        assert_eq!(children_of(&json!({ "children": [] })), Some(vec![]));
    }

    #[test]
    fn the_calls_name_a_valid_session_and_a_real_text_only() {
        assert_eq!(stop_path(ID).as_deref(), Some(&*format!("/v1/sessions/{ID}/stop")));
        assert_eq!(stop_path("cs_x"), None);
        assert_eq!(stop_path(&format!("{ID}/../x")), None);
        let (path, body) = tell(ID, "Use the staging DB.").expect("a valid id and text");
        assert_eq!(
            (path.as_str(), body),
            (
                &*format!("/v1/sessions/{ID}/messages"),
                json!({ "text": "Use the staging DB." })
            )
        );
        assert_eq!(tell(ID, "  "), None);
        assert_eq!(tell(ID, &"x".repeat(MAX_TEXT_CHARS + 1)), None);
        assert_eq!(tell("cs_x", "hi"), None);
    }

    #[test]
    fn a_conversation_id_with_a_slash_names_no_path() {
        assert_eq!(
            children_path("c_1").as_deref(),
            Some("/v1/agents/conversations/c_1/children")
        );
        assert_eq!(children_path("a/../b"), None);
        // `:` is allowed, and goes on the wire percent-encoded.
        assert_eq!(
            children_path("c:1").as_deref(),
            Some("/v1/agents/conversations/c%3A1/children")
        );
        assert_eq!(children_path(""), None);
    }
}
