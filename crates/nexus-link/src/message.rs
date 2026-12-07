//! The link's JSON messages (LINK.md, Messages). A message of an unknown `type` reads as [`Message::Unknown`] and is
//! ignored; unknown fields are ignored. `request`, `reply` and `action` carry the same JSON as the mailbox's sealed
//! bodies, so they stay JSON here and the workbench reads them with its own types.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Message {
    #[serde(rename = "auth")]
    Auth(Auth),
    #[serde(rename = "hello")]
    Hello(Hello),
    #[serde(rename = "ping")]
    Ping { t: i64 },
    #[serde(rename = "pong")]
    Pong { t: i64 },
    #[serde(rename = "request")]
    Request { id: String, request: Value },
    #[serde(rename = "reply")]
    Reply { id: String, reply: Value },
    #[serde(rename = "command")]
    Command(Command),
    #[serde(rename = "command.state")]
    CommandState(CommandState),
    #[serde(rename = "watch")]
    Watch(Watch),
    #[serde(rename = "events")]
    Events(Events),
    #[serde(rename = "thread")]
    Thread(Thread),
    #[serde(rename = "unwatch")]
    Unwatch {
        #[serde(rename = "threadId")]
        thread_id: String,
    },
    #[serde(rename = "control")]
    Control(Control),
    #[serde(rename = "error")]
    Error(ErrorMessage),
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Auth {
    pub device: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    pub sig: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    pub name: String,
    pub generation: i64,
    pub capabilities: Vec<String>,
    pub direct: Vec<String>,
    pub server_time: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub id: String,
    pub thread_id: String,
    pub action: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandState {
    pub id: String,
    /// `claimed`, `completed` or `rejected`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    pub thread_id: String,
    /// The last event number the phone has; none or a negative number for the whole session.
    #[serde(default)]
    pub after: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Events {
    pub thread_id: String,
    pub events: Vec<Value>,
}

/// A session's summary: its id, then whatever the computer says (`title`, `status`, `lastSeq`, …).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub thread_id: String,
    #[serde(flatten)]
    pub summary: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Control {
    pub thread_id: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The watch the error is about (`unknown_thread`, `content_stays`, a watch that ended): the phone drops it.
    #[serde(default, rename = "threadId", skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// The most events one `events` message holds.
pub const EVENTS_PER_MESSAGE: usize = 100;

impl Message {
    /// Reads one joined document. An unknown `type` reads as [`Message::Unknown`]. A known type whose fields do not
    /// fit, or JSON that is not such an object, is an error.
    pub fn read(json: &[u8]) -> Result<Message, serde_json::Error> {
        serde_json::from_slice(json)
    }

    pub fn error(id: Option<String>, code: &str, message: Option<&str>) -> Message {
        Message::Error(ErrorMessage {
            id,
            thread_id: None,
            code: code.into(),
            message: message.map(String::from),
        })
    }

    /// An error about the watch of `thread`: the phone drops that watch.
    pub fn watch_error(thread: &str, code: &str, message: &str) -> Message {
        Message::Error(ErrorMessage {
            id: None,
            thread_id: Some(thread.into()),
            code: code.into(),
            message: Some(message.into()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn messages_read_and_write_as_the_contract_names_them() {
        let state = Message::CommandState(CommandState {
            id: "c1".into(),
            state: "claimed".into(),
            reason: None,
        });
        assert_eq!(
            serde_json::to_value(&state).expect("json"),
            json!({"type":"command.state","id":"c1","state":"claimed"})
        );
        let watch = Message::read(br#"{"type":"watch","threadId":"t","after":4,"extra":true}"#).expect("watch");
        assert_eq!(
            watch,
            Message::Watch(Watch {
                thread_id: "t".into(),
                after: Some(4)
            })
        );
        assert_eq!(
            Message::read(br#"{"type":"someday","x":1}"#).expect("unknown"),
            Message::Unknown
        );
        let hello = serde_json::to_value(Message::Hello(Hello {
            name: "Mac".into(),
            generation: 3,
            capabilities: vec!["start".into()],
            direct: vec![],
            server_time: "2026-12-04T10:00:00.000Z".into(),
        }))
        .expect("json");
        assert_eq!(hello["serverTime"], "2026-12-04T10:00:00.000Z");
        let thread = serde_json::to_value(Message::Thread(Thread {
            thread_id: "t".into(),
            summary: serde_json::from_value(json!({"title":"A","lastSeq":3})).expect("map"),
        }))
        .expect("json");
        assert_eq!(thread, json!({"type":"thread","threadId":"t","title":"A","lastSeq":3}));
        assert_eq!(
            serde_json::to_value(Message::error(None, "auth_failed", None)).expect("json"),
            json!({"type":"error","code":"auth_failed"})
        );
        assert_eq!(
            serde_json::to_value(Message::watch_error("t", "unknown_thread", "No such session.")).expect("json"),
            json!({"type":"error","threadId":"t","code":"unknown_thread","message":"No such session."})
        );
    }
}
