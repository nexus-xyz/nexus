use std::io;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite, AsyncWriteExt};

use crate::lines::{Lines, MAX_LINE};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    Number(i64),
    Text(String),
}

#[derive(Debug, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

#[derive(Debug)]
pub enum Message {
    Response { id: Id, result: Result<Value, RpcError> },
    Notification { method: String, params: Value },
    Request { id: Id, method: String, params: Value },
}

/// Reads and writes MSP frames without assigning a meaning to server methods.
pub struct Connection<R, W> {
    reader: Lines<R>,
    writer: W,
    buffer: Vec<u8>,
    next_id: i64,
}

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> Connection<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader: Lines::new(reader, MAX_LINE, "Muse Code"),
            writer,
            buffer: Vec::new(),
            next_id: 1,
        }
    }

    /// The returned ID identifies this request even when replies arrive out of order.
    pub async fn request(&mut self, method: &str, params: Option<Value>) -> io::Result<Id> {
        let id = Id::Number(self.next_id);
        self.next_id += 1;
        let mut frame = json!({"jsonrpc": "2.0", "method": method, "id": id});
        if let Some(params) = params {
            frame["params"] = params;
        }
        self.send(frame).await?;
        Ok(id)
    }

    /// MSP commands that change state also carry a UUIDv7 command ID in their parameters.
    pub async fn command(&mut self, method: &str, mut params: Map<String, Value>) -> io::Result<Id> {
        params.insert("commandId".into(), json!(uuid::Uuid::now_v7().to_string()));
        self.request(method, Some(Value::Object(params))).await
    }

    pub async fn notify(&mut self, method: &str, params: Option<Value>) -> io::Result<()> {
        let mut frame = json!({"jsonrpc": "2.0", "method": method});
        if let Some(params) = params {
            frame["params"] = params;
        }
        self.send(frame).await
    }

    async fn send(&mut self, frame: Value) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(&frame)?;
        bytes.push(b'\n');
        self.writer.write_all(&bytes).await?;
        self.writer.flush().await
    }

    /// Keeps a partial frame across cancellation. An invalid frame is consumed and reported once.
    pub async fn receive(&mut self) -> io::Result<Message> {
        if self.reader.next(&mut self.buffer).await? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Muse Code closed its connection.",
            ));
        }
        let frame = serde_json::from_slice(&self.buffer);
        self.buffer.clear();
        frame
            .ok()
            .and_then(decode)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Muse Code sent a malformed MSP message."))
    }

    /// Used during setup, before there are any other requests in flight.
    pub(super) async fn call(&mut self, method: &str, params: Option<Value>) -> Result<Value, String> {
        let expected = self.request(method, params).await.map_err(|error| error.to_string())?;
        loop {
            match self.receive().await.map_err(|error| error.to_string())? {
                Message::Response { id, result } if id == expected => {
                    return result.map_err(|error| {
                        if error.code == -32601 {
                            format!("Muse Code does not support the {method} method.")
                        } else {
                            format!("Muse Code returned error {} for {method}.", error.code)
                        }
                    });
                }
                Message::Request { .. } => return Err(format!("Muse Code sent a request while handling {method}.")),
                Message::Response { .. } | Message::Notification { .. } => {}
            }
        }
    }
}

fn decode(mut frame: Map<String, Value>) -> Option<Message> {
    if frame.get("jsonrpc")?.as_str()? != "2.0" {
        return None;
    }
    let id: Option<Id> = frame.remove("id").map(serde_json::from_value).transpose().ok()?;
    let result = frame.remove("result");
    let error = frame.remove("error");
    match (frame.remove("method"), id, result, error) {
        (Some(Value::String(method)), id, None, None) => {
            let params = frame.remove("params").unwrap_or(Value::Null);
            Some(match id {
                Some(id) => Message::Request { id, method, params },
                None => Message::Notification { method, params },
            })
        }
        (None, Some(id), Some(result), None) => Some(Message::Response { id, result: Ok(result) }),
        (None, Some(id), None, Some(error)) => Some(Message::Response {
            id,
            result: Err(serde_json::from_value(error).ok()?),
        }),
        _ => None,
    }
}
