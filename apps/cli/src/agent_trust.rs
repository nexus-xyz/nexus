//! `nexus agent trust`: how freely the person's Nexus may message each colleague for them, on the agent API's
//! approvals settings. The server keeps the levels and applies the organization's cap; the CLI only shows and sets.

use serde_json::{Value, json};

use crate::agent_chat::Failure;
use crate::cli::Cmd;
use crate::error::{CliError, Result, usage};
use crate::json::{pretty, s};
use crate::safe_text::safe_text;

/// `GET` answers the settings with `trustCap` and `trust`; `PUT { trust: { <userId>: <level> } }` sets them.
pub const SETTINGS_PATH: &str = "/agent/approvals/settings";
/// The same settings through Gateway.
pub const GATEWAY_SETTINGS_PATH: &str = "/v1/agent/approvals/settings";
const SET_USAGE: &str = "Usage: nexus agent trust set <email|userId> <never|ask_first|replies|trusted>";

#[derive(Debug, PartialEq)]
pub enum Action {
    List,
    Set { person: String, level: &'static str },
}

/// The arguments after `trust`.
pub fn parse(args: &[String]) -> Result<Action> {
    match args {
        [] => Ok(Action::List),
        [list] if list == "list" => Ok(Action::List),
        [set, person, level] if set == "set" => match level_of(level) {
            Some(level) => Ok(Action::Set {
                person: person.clone(),
                level,
            }),
            None => usage(SET_USAGE, Some("The level is never, ask_first, replies or trusted.")),
        },
        [set, ..] if set == "set" => usage(SET_USAGE, Some("Name one person and one level.")),
        _ => usage(
            "Usage: nexus agent trust [list] | nexus agent trust set <email|userId> <level>",
            None,
        ),
    }
}

/// The wire level a typed one names: `ask-first` is `ask_first`.
pub fn level_of(typed: &str) -> Option<&'static str> {
    match typed.trim().to_lowercase().replace('-', "_").as_str() {
        "never" => Some("never"),
        "ask_first" => Some("ask_first"),
        "replies" => Some("replies"),
        "trusted" => Some("trusted"),
        _ => None,
    }
}

/// The level's label and hint, the product's shared text.
pub fn label(level: &str) -> (&str, &str) {
    match level {
        "never" => ("Never", "Never messages them."),
        "ask_first" => ("Ask first", "Every message waits for your OK."),
        "replies" => (
            "Replies",
            "A follow-up in a thread it already wrote to them in goes without asking.",
        ),
        "trusted" => (
            "Trusted",
            "Messages go without asking, once it has written to them before.",
        ),
        other => (other, ""),
    }
}

/// The entry's level, and "(acts as X: ...)" when the cap lowered it.
pub fn level_text(entry: &Value) -> String {
    let level = s(entry, "level").unwrap_or("ask_first");
    let effective = s(entry, "effective").unwrap_or(level);
    if effective == level {
        return label(level).0.to_string();
    }
    let acts = label(effective).0;
    format!(
        "{} (acts as {acts}: your organization allows up to {acts})",
        label(level).0
    )
}

/// The member's name and email, or whichever it has, or the id itself.
fn who(members: &[Value], user_id: &str) -> String {
    let member = members.iter().find(|member| s(member, "userId") == Some(user_id));
    let name = member
        .and_then(|member| s(member, "name"))
        .filter(|name| !name.is_empty());
    let email = member
        .and_then(|member| s(member, "email"))
        .filter(|email| !email.is_empty());
    safe_text(&match (name, email) {
        (Some(name), Some(email)) => format!("{name} ({email})"),
        (Some(one), None) | (None, Some(one)) => one.to_string(),
        (None, None) => user_id.to_string(),
    })
}

/// The member a typed person names: their user id, or their email in any case.
pub fn resolve<'a>(members: &'a [Value], person: &str) -> Option<&'a Value> {
    let email = person.trim().to_lowercase();
    members
        .iter()
        .find(|member| s(member, "userId") == Some(person))
        .or_else(|| {
            members
                .iter()
                .find(|member| s(member, "email").is_some_and(|known| known.to_lowercase() == email))
        })
}

/// The list's lines: the cap, when the server names one, then each entry, or that everyone is Ask first.
pub fn list_lines(cmd: &Cmd, view: &Value, members: &[Value]) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(cap) = s(view, "trustCap") {
        lines.push(format!("Your organization allows up to {}.", label(cap).0));
    }
    let empty = Vec::new();
    let entries = view["trust"].as_array().unwrap_or(&empty);
    if entries.is_empty() {
        lines.push("Everyone is Ask first: every message waits for your OK.".to_string());
    }
    for entry in entries {
        let user_id = s(entry, "userId").unwrap_or("");
        lines.push(format!("  {}  {}", who(members, user_id), level_text(entry)));
    }
    lines.push(
        cmd.style
            .dim("Change one with `nexus agent trust set <email|userId> <level>`."),
    );
    lines
}

/// Runs the action against the settings `call` reaches (`None`: `GET`, `Some(body)`: `PUT`); `fail` prints a failure.
pub fn run(
    action: Action,
    cmd: &Cmd,
    call: &dyn Fn(Option<Value>) -> std::result::Result<Value, Failure>,
    fail: &dyn Fn(Failure) -> i32,
) -> Result<i32> {
    let roster = || -> Result<Vec<Value>> {
        let response = cmd.core.get("/v1/orgs/members")?;
        Ok(response["members"].as_array().cloned().unwrap_or_default())
    };
    let (body, members) = match action {
        Action::List => (None, None),
        Action::Set { person, level } => {
            let members = roster()?;
            let Some(member) = resolve(&members, &person) else {
                return Err(CliError::hint(
                    format!("{} is not a member of this organization.", safe_text(&person)),
                    "`nexus members` lists who is.",
                )
                .into());
            };
            let user_id = s(member, "userId").unwrap_or("").to_string();
            let whoami = cmd.core.get("/v1/auth/whoami")?;
            if s(&whoami, "userId") == Some(user_id.as_str()) {
                return Err(CliError::hint(
                    "You cannot set trust for yourself.",
                    "Trust is how freely Nexus may message a colleague for you.",
                )
                .into());
            }
            (Some((user_id, level)), Some(members))
        }
    };
    let view = match call(body.as_ref().map(|(id, level)| json!({ "trust": { id: level } }))) {
        Ok(view) => view,
        Err(failure) => return Ok(fail(failure)),
    };
    if cmd.json {
        cmd.ctx.io.out(&pretty(&view));
        return Ok(0);
    }
    let Some((user_id, level)) = body else {
        let listed = view["trust"].as_array().is_some_and(|entries| !entries.is_empty());
        let members = if listed { roster()? } else { Vec::new() };
        cmd.lines(list_lines(cmd, &view, &members));
        return Ok(0);
    };
    let members = members.unwrap_or_default();
    let entry = view["trust"]
        .as_array()
        .and_then(|entries| {
            entries
                .iter()
                .find(|entry| s(entry, "userId") == Some(user_id.as_str()))
        })
        .cloned()
        .unwrap_or_else(|| json!({ "userId": user_id, "level": level }));
    let set = s(&entry, "level").unwrap_or(level);
    cmd.lines(vec![
        format!(
            "{} {} is now {}.",
            cmd.style.ok,
            who(&members, &user_id),
            level_text(&entry)
        ),
        cmd.style.dim(label(set).1),
    ]);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(args: &[&str]) -> Vec<String> {
        args.iter().map(|arg| arg.to_string()).collect()
    }

    #[test]
    fn parses_list_and_set_with_the_level_aliases() {
        assert_eq!(parse(&[]).ok(), Some(Action::List));
        assert_eq!(parse(&strings(&["list"])).ok(), Some(Action::List));
        for (typed, wire) in [
            ("never", "never"),
            ("ask_first", "ask_first"),
            ("ask-first", "ask_first"),
            ("Replies", "replies"),
            ("trusted", "trusted"),
        ] {
            let action = parse(&strings(&["set", "ana@acme.test", typed])).ok();
            let expected = Action::Set {
                person: "ana@acme.test".into(),
                level: wire,
            };
            assert_eq!(action, Some(expected), "{typed}");
        }
        assert!(parse(&strings(&["set", "ana@acme.test", "always"])).is_err());
        assert!(parse(&strings(&["set", "ana@acme.test"])).is_err());
        assert!(parse(&strings(&["remove", "ana@acme.test"])).is_err());
    }

    #[test]
    fn resolves_an_email_in_any_case_or_a_user_id() {
        let members = vec![
            json!({ "userId": "u_ana", "email": "Ana@Acme.test", "name": "Ana" }),
            json!({ "userId": "u_bo", "email": "bo@acme.test" }),
        ];
        assert_eq!(
            s(resolve(&members, "ana@acme.TEST").expect("ana"), "userId"),
            Some("u_ana")
        );
        assert_eq!(s(resolve(&members, "u_bo").expect("bo"), "userId"), Some("u_bo"));
        assert!(resolve(&members, "cy@acme.test").is_none());
        assert_eq!(who(&members, "u_ana"), "Ana (Ana@Acme.test)");
        assert_eq!(who(&members, "u_bo"), "bo@acme.test");
        assert_eq!(who(&members, "u_gone"), "u_gone");
    }

    #[test]
    fn a_capped_level_says_what_it_acts_as() {
        let capped = json!({ "userId": "u", "level": "trusted", "effective": "replies" });
        assert_eq!(
            level_text(&capped),
            "Trusted (acts as Replies: your organization allows up to Replies)"
        );
        let plain = json!({ "userId": "u", "level": "never", "effective": "never" });
        assert_eq!(level_text(&plain), "Never");
    }
}
