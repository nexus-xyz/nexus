//! The answer of a call that does not stream, put together from its chunks.

use futures::StreamExt as _;
use futures::channel::mpsc::UnboundedReceiver;
use serde_json::Value;

use crate::pane::Chunk;

/// The answer of one call: its status and its JSON body, when it had one.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Option<Value>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// The chunks of one answer, gathered into a [`Reply`]. A body that broke off reads as a 502.
#[derive(Debug, Default)]
pub struct Gather {
    status: Option<u16>,
    bytes: Vec<u8>,
}

impl Gather {
    /// The next chunk; the reply once the answer ended.
    pub fn push(&mut self, chunk: Chunk) -> Option<Reply> {
        match chunk {
            Chunk::Head { status, .. } => self.status = Some(status),
            Chunk::Data(bytes) => self.bytes.extend_from_slice(&bytes),
            Chunk::Broken => {
                return Some(Reply {
                    status: 502,
                    body: None,
                });
            }
            Chunk::End => {
                return Some(Reply {
                    status: self.status.unwrap_or(502),
                    body: serde_json::from_slice(&self.bytes).ok(),
                });
            }
        }
        None
    }
}

/// The whole answer that arrives on `chunks`. An answer that stops with no end reads as a 502.
pub async fn whole(chunks: &mut UnboundedReceiver<Chunk>) -> Reply {
    let mut gather = Gather::default();
    while let Some(chunk) = chunks.next().await {
        if let Some(reply) = gather.push(chunk) {
            return reply;
        }
    }
    Reply {
        status: 502,
        body: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gathers_an_answer_and_reads_a_broken_one_as_a_502() {
        let mut gather = Gather::default();
        assert_eq!(
            gather.push(Chunk::Head {
                status: 200,
                content_type: "application/json".into()
            }),
            None
        );
        assert_eq!(gather.push(Chunk::Data(br#"{"ok":"#.to_vec())), None);
        assert_eq!(gather.push(Chunk::Data(b"true}".to_vec())), None);
        assert_eq!(
            gather.push(Chunk::End),
            Some(Reply {
                status: 200,
                body: Some(serde_json::json!({ "ok": true }))
            })
        );
        assert_eq!(
            Gather::default().push(Chunk::Broken),
            Some(Reply {
                status: 502,
                body: None
            })
        );
        assert_eq!(Gather::default().push(Chunk::End).map(|reply| reply.status), Some(502));
    }
}
