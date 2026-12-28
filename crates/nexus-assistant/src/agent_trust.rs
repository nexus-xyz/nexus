//! Per-person trust on Approvals: how freely the Assistant may message each colleague, bounded by the organization's
//! cap. The strict read is the kit's `trustOf`; the rows, the picker and the words are Nexus UI's `trustRows`,
//! `trustAddable`, `trustOptions` and `trustLede` (`lib/agent-approvals.ts`).

use serde_json::{Value, json};

/// One level, lowest first. A first message, a message outside the organization and a payment always ask, whatever
/// the level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrustLevel {
    Never,
    AskFirst,
    Replies,
    Trusted,
}

impl TrustLevel {
    pub const ALL: [TrustLevel; 4] = [
        TrustLevel::Never,
        TrustLevel::AskFirst,
        TrustLevel::Replies,
        TrustLevel::Trusted,
    ];

    pub fn of(wire: &str) -> Option<TrustLevel> {
        TrustLevel::ALL.into_iter().find(|level| level.wire() == wire)
    }

    pub fn wire(self) -> &'static str {
        match self {
            TrustLevel::Never => "never",
            TrustLevel::AskFirst => "ask_first",
            TrustLevel::Replies => "replies",
            TrustLevel::Trusted => "trusted",
        }
    }

    /// The kit's `AGENT_TRUST_TEXT`: the same words on every surface.
    pub fn label(self) -> &'static str {
        match self {
            TrustLevel::Never => "Never",
            TrustLevel::AskFirst => "Ask first",
            TrustLevel::Replies => "Replies",
            TrustLevel::Trusted => "Trusted",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TrustLevel::Never => "Never messages them.",
            TrustLevel::AskFirst => "Every message waits for your OK.",
            TrustLevel::Replies => "A follow-up in a thread it already wrote to them in goes without asking.",
            TrustLevel::Trusted => "Messages go without asking, once it has written to them before.",
        }
    }
}

/// The cap when the agent API names none.
pub const DEFAULT_CAP: TrustLevel = TrustLevel::Replies;

/// One person the person set a level for. `effective` is below `level` when the cap lowered it.
#[derive(Debug, Clone, PartialEq)]
pub struct TrustEntry {
    pub user_id: String,
    pub level: TrustLevel,
    pub effective: TrustLevel,
    pub since: String,
}

/// The view's trust fields, read strictly: a bad cap is left out (Never is no cap), and so is an entry that is not one.
/// The list is None when the agent API sent none, as an older one does.
pub fn trust_of(body: &Value) -> (Option<TrustLevel>, Option<Vec<TrustEntry>>) {
    let cap = body
        .get("trustCap")
        .and_then(Value::as_str)
        .and_then(TrustLevel::of)
        .filter(|cap| *cap != TrustLevel::Never);
    let trust = body.get("trust").and_then(Value::as_array).map(|entries| {
        entries
            .iter()
            .filter_map(|entry| {
                let text = |key: &str| entry.get(key).and_then(Value::as_str);
                let level = |key: &str| text(key).and_then(TrustLevel::of);
                Some(TrustEntry {
                    user_id: text("userId").filter(|id| !id.is_empty())?.to_string(),
                    level: level("level")?,
                    effective: level("effective")?,
                    since: text("since")?.to_string(),
                })
            })
            .collect()
    });
    (cap, trust)
}

/// A member of the organization, from `GET /v1/orgs/members`: their id and the name the list shows (their name, else
/// their email). A member with neither is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct TrustMember {
    pub user_id: String,
    pub name: String,
    pub email: String,
}

pub fn trust_members(body: &Value) -> Vec<TrustMember> {
    let rows = body.get("members").and_then(Value::as_array);
    rows.into_iter()
        .flatten()
        .filter_map(|row| {
            let text = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
            let (user_id, email) = (text("userId"), text("email"));
            let name = Some(text("name"))
                .filter(|name| !name.is_empty())
                .unwrap_or(email.clone());
            (!user_id.is_empty() && !name.is_empty()).then_some(TrustMember { user_id, name, email })
        })
        .collect()
}

/// One row of the list: who, the level set, and why it acts lower when the cap lowered it.
#[derive(Debug, Clone, PartialEq)]
pub struct TrustRow {
    pub user_id: String,
    pub name: String,
    pub level: TrustLevel,
    /// The line under the name: the level's hint, or what the cap left of it.
    pub note: String,
}

/// The rows, by name, so a row stays put when its level changes. `members` is None while they load or when they
/// cannot be read.
pub fn trust_rows(trust: &[TrustEntry], members: Option<&[TrustMember]>) -> Vec<TrustRow> {
    let mut rows: Vec<TrustRow> = trust
        .iter()
        .map(|entry| {
            let member = members.and_then(|members| members.iter().find(|member| member.user_id == entry.user_id));
            let name = match (member, members) {
                (Some(member), _) => member.name.clone(),
                (None, Some(_)) => "Someone no longer in your organization".to_string(),
                (None, None) => "A member of your organization".to_string(),
            };
            let note = if entry.effective == entry.level {
                entry.level.hint().to_string()
            } else {
                let acts = entry.effective.label();
                format!("Your organization allows up to {acts}, so it acts as {acts}.")
            };
            TrustRow {
                user_id: entry.user_id.clone(),
                name,
                level: entry.level,
                note,
            }
        })
        .collect();
    rows.sort_by_key(|row| row.name.to_lowercase());
    rows
}

/// The members the person can add: everyone else not on the list yet, by name. The person is `self_id`, else the
/// member with `self_email`.
pub fn trust_addable<'a>(
    trust: &[TrustEntry],
    members: &'a [TrustMember],
    self_id: Option<&str>,
    self_email: &str,
) -> Vec<&'a TrustMember> {
    let mut addable: Vec<&TrustMember> = members
        .iter()
        .filter(|member| match self_id {
            Some(id) => member.user_id != id,
            None => self_email.is_empty() || !member.email.eq_ignore_ascii_case(self_email),
        })
        .filter(|member| !trust.iter().any(|entry| entry.user_id == member.user_id))
        .collect();
    addable.sort_by_key(|member| member.name.to_lowercase());
    addable
}

/// Whether a level is above the cap: it shows, and cannot be picked.
pub fn above_cap(level: TrustLevel, cap: Option<TrustLevel>) -> bool {
    level > cap.unwrap_or(DEFAULT_CAP)
}

/// The line under the list's title: the default, the cap, and what always asks.
pub fn trust_lede(cap: Option<TrustLevel>) -> String {
    let cap = cap.unwrap_or(DEFAULT_CAP).label();
    format!(
        "Everyone you have not named is Ask first. Your organization allows up to {cap}. A first message, a message outside your organization and a payment always ask."
    )
}

/// `PUT /agent/approvals/settings`'s body for one person. Ask first stays an entry; it is not a delete.
pub fn trust_body(user_id: &str, level: TrustLevel) -> Option<String> {
    (!user_id.is_empty()).then(|| json!({ "trust": { user_id: level.wire() } }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(user_id: &str, level: TrustLevel, effective: TrustLevel) -> TrustEntry {
        TrustEntry {
            user_id: user_id.into(),
            level,
            effective,
            since: "2026-12-01T09:00:00Z".into(),
        }
    }

    fn members() -> Vec<TrustMember> {
        trust_members(&json!({ "members": [
            { "userId": "u-zoe", "name": "Zoe", "email": "zoe@example.test" },
            { "userId": "u-me", "name": "Me", "email": "Me@Example.test" },
            { "userId": "u-ann", "name": "", "email": "ann@example.test" },
            { "userId": "u-bob", "name": "bob", "email": "bob@example.test" },
            { "userId": "", "name": "No id" },
            { "userId": "u-blank" }
        ] }))
    }

    #[test]
    fn reads_trust_strictly_and_leaves_bad_parts_out() {
        let (cap, trust) = trust_of(&json!({
            "trustCap": "trusted",
            "trust": [
                { "userId": "u-zoe", "level": "trusted", "effective": "trusted", "since": "2026-12-01T09:00:00Z" },
                { "userId": "u-bob", "level": "ask_first", "effective": "ask_first", "since": "2026-12-01T09:00:00Z" },
                { "userId": "", "level": "never", "effective": "never", "since": "x" },
                { "userId": "u-x", "level": "always", "effective": "never", "since": "x" },
                { "userId": "u-y", "level": "never", "effective": "never" },
                null
            ]
        }));
        assert_eq!(cap, Some(TrustLevel::Trusted));
        let trust = trust.expect("a list");
        assert_eq!(trust.len(), 2, "four malformed entries are left out");
        assert_eq!(trust[1].level, TrustLevel::AskFirst, "Ask first stays an entry");
        assert_eq!(trust_of(&json!({})), (None, None), "an older agent API sends neither");
        assert_eq!(trust_of(&json!({ "trustCap": "never", "trust": "x" })), (None, None));
        assert_eq!(trust_of(&json!({ "trustCap": 3, "trust": [] })), (None, Some(vec![])));
    }

    #[test]
    fn members_show_a_name_else_an_email() {
        let names: Vec<_> = members().into_iter().map(|member| member.name).collect();
        assert_eq!(names, ["Zoe", "Me", "ann@example.test", "bob"]);
    }

    #[test]
    fn rows_sort_by_name_and_say_when_the_cap_lowered_them() {
        let trust = [
            entry("u-zoe", TrustLevel::Trusted, TrustLevel::Replies),
            entry("u-bob", TrustLevel::Never, TrustLevel::Never),
            entry("u-gone", TrustLevel::AskFirst, TrustLevel::AskFirst),
        ];
        let members = members();
        let rows = trust_rows(&trust, Some(&members));
        assert_eq!(
            rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
            ["bob", "Someone no longer in your organization", "Zoe"]
        );
        assert_eq!(rows[0].note, "Never messages them.");
        assert_eq!(
            rows[2].note,
            "Your organization allows up to Replies, so it acts as Replies."
        );
        assert_eq!(rows[2].level, TrustLevel::Trusted, "the row shows the level set");
        let loading = trust_rows(&trust, None);
        assert!(loading.iter().all(|row| row.name == "A member of your organization"));
    }

    #[test]
    fn the_person_can_add_everyone_else_not_listed() {
        let trust = [entry("u-zoe", TrustLevel::Replies, TrustLevel::Replies)];
        let members = members();
        let names = |self_id, self_email| {
            trust_addable(&trust, &members, self_id, self_email)
                .into_iter()
                .map(|member| member.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(Some("u-me"), ""), ["ann@example.test", "bob"]);
        assert_eq!(names(None, "me@example.TEST"), ["ann@example.test", "bob"]);
        assert_eq!(names(None, ""), ["ann@example.test", "bob", "Me"]);
    }

    #[test]
    fn levels_above_the_cap_cannot_be_picked() {
        let above = |cap| {
            TrustLevel::ALL
                .into_iter()
                .filter(|level| above_cap(*level, cap))
                .collect::<Vec<_>>()
        };
        assert_eq!(above(None), [TrustLevel::Trusted], "the default cap is Replies");
        assert_eq!(
            above(Some(TrustLevel::AskFirst)),
            [TrustLevel::Replies, TrustLevel::Trusted]
        );
        assert!(above(Some(TrustLevel::Trusted)).is_empty());
        assert_eq!(
            trust_lede(None),
            "Everyone you have not named is Ask first. Your organization allows up to Replies. A first message, a message outside your organization and a payment always ask."
        );
    }

    #[test]
    fn the_body_sets_one_person_and_keeps_ask_first() {
        assert_eq!(
            trust_body("u-zoe", TrustLevel::AskFirst).as_deref(),
            Some(r#"{"trust":{"u-zoe":"ask_first"}}"#)
        );
        assert_eq!(trust_body("", TrustLevel::Never), None);
        for level in TrustLevel::ALL {
            assert_eq!(TrustLevel::of(level.wire()), Some(level));
        }
    }
}
