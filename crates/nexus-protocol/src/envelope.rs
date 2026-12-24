//! The four message shapes, told apart by their keys (version 1's words): `hello`, a call (`id` + `call`), an answer
//! (`id` + `ok` or `error`) and a push (`event`). One JSON object per WebSocket text frame.

use schemars::JsonSchema;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::error::ErrorObject;
use crate::hello::{ClientHello, ServerHello};
use crate::ops::{ChangeMcpServer, Operation as _, RefreshAuth};

/// A call's number: the app picks it, unique on its connection. Answers can come back in any order.
pub type CallId = u64;

/// A subscription's number, from the answer to a `watch…` call.
pub type SubId = u32;

/// A frame from an app to a server.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ClientFrame {
    Hello { hello: ClientHello },
    Call(Call),
}

/// One call. Missing `args` means `{}`.
#[derive(Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Call {
    #[schemars(range(max = 9_007_199_254_740_991u64))]
    pub id: CallId,
    /// An operation's name, such as `sendSessionMessage`.
    pub call: String,
    #[serde(default)]
    pub args: Map<String, Value>,
}

/// Leaves out the arguments of `refreshAuth` and `changeMcpServer`: they hold a token or a secret.
impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut call = f.debug_struct("Call");
        call.field("id", &self.id).field("call", &self.call);
        if [RefreshAuth::INFO.name, ChangeMcpServer::INFO.name].contains(&self.call.as_str()) {
            return call.finish_non_exhaustive();
        }
        call.field("args", &self.args).finish()
    }
}

/// A frame from a server to an app.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ServerFrame {
    Hello {
        hello: ServerHello,
    },
    Ok {
        #[schemars(range(max = 9_007_199_254_740_991u64))]
        id: CallId,
        ok: Map<String, Value>,
    },
    /// An answer that failed. With no `id`, it refuses the hello (`protocol_unsupported`, or a refused token).
    Error {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schemars(range(max = 9_007_199_254_740_991u64))]
        id: Option<CallId>,
        error: ErrorObject,
    },
    Push(Push),
}

/// A message the server sends on its own. A push of a subscription carries its `sub`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Push {
    /// The push's name, such as `sessionEvents`.
    pub event: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<SubId>,
    pub payload: Value,
}

impl<'de> Deserialize<'de> for ClientFrame {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut frame = Map::deserialize(deserializer)?;
        if let Some(hello) = frame.remove("hello") {
            return Ok(ClientFrame::Hello {
                hello: ClientHello::deserialize(hello).map_err(D::Error::custom)?,
            });
        }
        if frame.contains_key("call") {
            return Call::deserialize(Value::Object(frame))
                .map(ClientFrame::Call)
                .map_err(D::Error::custom);
        }
        Err(D::Error::custom("a client frame has `hello` or `call`"))
    }
}

impl<'de> Deserialize<'de> for ServerFrame {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut frame = Map::deserialize(deserializer)?;
        let id = |frame: &Map<String, Value>| -> Result<Option<CallId>, D::Error> {
            frame
                .get("id")
                .map(|id| id.as_u64().ok_or_else(|| D::Error::custom("`id` is a whole number")))
                .transpose()
        };
        if let Some(hello) = frame.remove("hello") {
            let hello = ServerHello::deserialize(hello).map_err(D::Error::custom)?;
            return Ok(ServerFrame::Hello { hello });
        }
        if let Some(error) = frame.remove("error") {
            let error = ErrorObject::deserialize(error).map_err(D::Error::custom)?;
            return Ok(ServerFrame::Error { id: id(&frame)?, error });
        }
        if let Some(ok) = frame.remove("ok") {
            let Value::Object(ok) = ok else {
                return Err(D::Error::custom("`ok` is an object"));
            };
            let id = id(&frame)?.ok_or_else(|| D::Error::custom("an answer has an `id`"))?;
            return Ok(ServerFrame::Ok { id, ok });
        }
        if frame.contains_key("event") {
            return Push::deserialize(Value::Object(frame))
                .map(ServerFrame::Push)
                .map_err(D::Error::custom);
        }
        Err(D::Error::custom("a server frame has `hello`, `ok`, `error` or `event`"))
    }
}
