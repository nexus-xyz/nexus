//! Where a mentioned session runs, and whether the agent that gets the message can message it.
//!
//! Each `<session>` entry of the block says `where` ("local", "cloud", or the other computer's id) and `reach`
//! (`direct`, `held` or `none`, by the checks a send makes). When the agent can message the session, the entry's last
//! line says how: agents already message sessions with `inbox_send`, so this needs no tool of its own.

use super::{attribute, escape, exchange_lines};

/// Where a mentioned session runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A session of this computer's store.
    Local,
    /// A cloud session.
    Cloud,
    /// A session on another of the person's computers, by that computer's id.
    Computer(String),
}

impl Place {
    fn attribute(&self) -> &str {
        match self {
            Place::Local => "local",
            Place::Cloud => "cloud",
            Place::Computer(id) => id,
        }
    }
}

/// Whether the agent that gets the message can message a mentioned session now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// A message goes to it now.
    Direct,
    /// A message waits until it is back: it is on a computer that is offline, or asleep.
    Held,
    /// A send would be refused.
    Unreachable,
}

impl Reach {
    /// The reach of a session elsewhere whose send checks pass, by the directory's own word for it
    /// (`direct`, `held` or `ended`). An ended session takes no message.
    pub fn listed(directory_reach: &str) -> Reach {
        match directory_reach {
            "direct" => Reach::Direct,
            "held" => Reach::Held,
            _ => Reach::Unreachable,
        }
    }

    fn attribute(self) -> &'static str {
        match self {
            Reach::Direct => "direct",
            Reach::Held => "held",
            Reach::Unreachable => "none",
        }
    }
}

/// An entry's opening tag. `reach` is None when no session gets the message yet: a new session's first message.
pub(super) fn open_tag(id: &str, place: &Place, reach: Option<Reach>) -> String {
    let reach = reach.map_or_else(String::new, |reach| format!(" reach=\"{}\"", reach.attribute()));
    format!(
        "<session id=\"{}\" where=\"{}\"{reach}>",
        attribute(id),
        attribute(place.attribute())
    )
}

/// How to message the session, when the agent can.
pub(super) fn reach_line(id: &str, reach: Option<Reach>) -> Option<String> {
    let ask = format!("To ask it something, call inbox_send with session_id \"{id}\".");
    match reach? {
        Reach::Direct => Some(ask),
        Reach::Held => Some(format!("{ask} It is not online now, so the message waits for it.")),
        Reach::Unreachable => None,
    }
}

/// A mentioned session that this computer's store does not hold: what the app knows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elsewhere {
    pub id: String,
    pub title: String,
    pub agent: Option<String>,
    pub status: Option<String>,
    pub project: Option<String>,
    pub place: Place,
    /// Its last exchanges, when Gateway's copy of its history was read. None: the app holds none of its conversation.
    pub said: Option<Vec<(String, Option<String>)>>,
}

/// The entry of a session elsewhere: its title and state, and its last exchanges or where its conversation stays.
pub fn elsewhere_entry(session: &Elsewhere, reach: Option<Reach>) -> String {
    let mut lines = vec![format!("Title: {}", session.title)];
    if let Some(agent) = &session.agent {
        lines.push(format!("Its agent: {agent}"));
    }
    if let Some(status) = &session.status {
        lines.push(format!("Status: {status}"));
    }
    if let Some(project) = &session.project {
        lines.push(format!("Project: {project}"));
    }
    match (&session.said, &session.place) {
        (Some(said), _) => lines.extend(exchange_lines(said)),
        (None, Place::Cloud) => {
            lines.push("Its conversation stays on its cloud machine: this computer does not hold it.".into())
        }
        (None, _) => lines.push("Its conversation stays on that computer: this computer does not hold it.".into()),
    }
    lines.extend(reach_line(&session.id, reach));
    format!(
        "{}\n{}\n</session>",
        open_tag(&session.id, &session.place, reach),
        escape(&lines.join("\n"))
    )
}

#[cfg(test)]
#[path = "sessions_tests.rs"]
mod tests;
