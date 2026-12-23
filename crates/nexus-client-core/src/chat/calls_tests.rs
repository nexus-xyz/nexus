use std::cell::RefCell;

use futures::executor::block_on;
use futures::stream::{self, Iter};
use serde_json::json;

use super::*;
use crate::error::{Error, Transport};
use crate::http::{Exchange, Streamed};

/// One request as the fake Gateway got it: method, path, extra headers and JSON body.
type Sent = (Method, String, Vec<(String, String)>, Option<Value>);

/// A Gateway that answers every request with one canned status, headers and body, and notes what it was sent.
struct Canned {
    status: u16,
    headers: Vec<(String, String)>,
    chunks: Vec<&'static [u8]>,
    sent: RefCell<Vec<Sent>>,
}

impl Canned {
    fn new(status: u16, content_type: &str, chunks: Vec<&'static [u8]>) -> Canned {
        Canned {
            status,
            headers: vec![("content-type".into(), content_type.into())],
            chunks,
            sent: RefCell::default(),
        }
    }

    fn note(&self, method: Method, path: &str, extra: &[(String, String)], body: Option<Bytes>) {
        let body = body.map(|body| serde_json::from_slice(&body).expect("a JSON body"));
        self.sent
            .borrow_mut()
            .push((method, path.to_string(), extra.to_vec(), body));
    }
}

impl Http for Canned {
    type Body = Iter<std::vec::IntoIter<Result<Bytes>>>;

    async fn exchange(
        &self,
        method: Method,
        path: &str,
        extra: &[(String, String)],
        body: Option<Bytes>,
    ) -> Result<Exchange> {
        self.note(method, path, extra, body);
        Ok(Exchange {
            status: self.status,
            headers: self.headers.clone(),
            body: Bytes::from(self.chunks.concat()),
        })
    }

    async fn stream(
        &self,
        method: Method,
        path: &str,
        extra: &[(String, String)],
        body: Option<Bytes>,
    ) -> Result<Streamed<Self::Body>> {
        self.note(method, path, extra, body);
        let chunks = self
            .chunks
            .iter()
            .map(|chunk| Ok(Bytes::from_static(chunk)))
            .collect::<Vec<_>>();
        Ok(Streamed {
            status: self.status,
            headers: self.headers.clone(),
            body: stream::iter(chunks),
        })
    }
}

#[test]
fn reads_the_list_and_a_chat_leniently() {
    let gateway = Canned::new(
        200,
        "application/json",
        vec![br#"{"sessions":[{"id":"cs_1","title":"Plans","updatedAt":"2026-12-18T10:00:00Z"},{"id":"cs_2"}]}"#],
    );
    let list = block_on(chats(&gateway)).expect("a list");
    assert_eq!(list[1].title, "");
    assert_eq!(gateway.sent.borrow()[0].1, RECENT);

    let gateway = Canned::new(
        200,
        "application/json",
        vec![br#"{"id":"cs 1","title":"Plans","messages":[{"role":"user","content":"hi","status":"complete"}]}"#],
    );
    let chat = block_on(open(&gateway, "cs 1")).expect("a chat");
    assert_eq!(chat.summary.title, "Plans");
    assert_eq!(
        chat.messages,
        vec![ChatMessage {
            role: "user".into(),
            content: "hi".into()
        }]
    );
    assert_eq!(gateway.sent.borrow()[0].1, "/v1/chat/sessions/cs%201");
}

#[test]
fn an_error_status_is_gateways_error_and_a_wrong_shape_is_unreadable() {
    let gateway = Canned::new(
        402,
        "application/json",
        vec![br#"{"error":{"message":"Budget reached"}}"#],
    );
    let Err(Error::Core(error)) = block_on(start(&gateway, None)) else {
        panic!("Gateway's error")
    };
    assert_eq!((error.status, error.message.as_str()), (402, "Budget reached"));
    assert_eq!(gateway.sent.borrow()[0].0, Method::POST);

    let gateway = Canned::new(200, "application/json", vec![br#"{"chats":[]}"#]);
    assert!(matches!(
        block_on(chats(&gateway)),
        Err(Error::Transport(Transport::Other(_)))
    ));
}

#[test]
fn streams_an_answer_split_anywhere_and_asks_for_a_stream() {
    let gateway = Canned::new(
        200,
        "text/event-stream; charset=utf-8",
        vec![
            b"data: {\"nexus\":{\"question\":{\"id\":\"q\"}}}\n\ndata: {\"choices\":[{\"del",
            b"ta\":{\"content\":\"Hel\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n",
            b"\ndata: {\"nexus\":{\"session\":{\"title\":\"Hi\"},\"message\":{\"id\":\"m\"}}}\n\ndata: [DONE]\n\n",
        ],
    );
    let mut text = String::new();
    let outcome = block_on(send_message(
        &gateway,
        "cs_1",
        json!({ "content": "hi" }),
        Some("k1"),
        |chunk| {
            text.push_str(crate::sse::delta(chunk).unwrap_or(""));
        },
    ))
    .expect("an answer");
    assert_eq!(text, "Hello");
    assert_eq!(outcome.message, json!({ "id": "m" }));
    let sent = gateway.sent.borrow();
    let (_, path, extra, body) = &sent[0];
    assert_eq!(path, "/v1/chat/sessions/cs_1/messages");
    assert_eq!(body.as_ref(), Some(&json!({ "content": "hi", "stream": true })));
    assert!(extra.contains(&("idempotency-key".to_string(), "k1".to_string())));
}

#[test]
fn a_busy_model_keeps_its_retry_after() {
    let mut gateway = Canned::new(529, "application/json", vec![br#"{"error":{"message":"busy"}}"#]);
    gateway.headers.push(("Retry-After".into(), "7".into()));
    let Err(Error::Core(error)) = block_on(send_message(&gateway, "cs_1", json!({}), None, |_| {})) else {
        panic!("Gateway's error")
    };
    assert_eq!((error.message.as_str(), error.interval), ("busy", Some(7.0)));
}
