//! What an app tells the client: who it is, where its token comes from, and the timings.

use std::time::Duration;

use nexus_protocol::hello::ClientInfo;

use crate::marker::{BoxFuture, MaybeSend};

/// Where the client gets the token for its hello.
pub trait Tokens: MaybeSend + 'static {
    /// The token to use now. `fresh`: the server refused the last one or it ends soon, so do not answer from a cache.
    /// An error counts as a failed connection: the client waits, then asks again.
    fn token(&self, fresh: bool) -> BoxFuture<Result<String, String>>;
}

/// A token that never changes, such as the local engine's.
impl Tokens for String {
    fn token(&self, _: bool) -> BoxFuture<Result<String, String>> {
        Box::pin(std::future::ready(Ok(self.clone())))
    }
}

pub struct Config {
    /// The app's name and version, for the server's logs and for consent on an engine.
    pub client: ClientInfo,
    pub tokens: Box<dyn Tokens>,
    pub timings: Timings,
}

impl Config {
    pub fn new(name: impl Into<String>, version: impl Into<String>, tokens: impl Tokens) -> Self {
        Config {
            client: ClientInfo {
                name: name.into(),
                version: version.into(),
            },
            tokens: Box::new(tokens),
            timings: Timings::default(),
        }
    }
}

/// How long the client waits for what. The waits for a ping and before a reconnect are not here: the server's hello
/// sets them in its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timings {
    /// Opening the socket, and the server's hello after it.
    pub connect: Duration,
    /// A call's answer. `getTurn` adds its `waitMs`.
    pub answer: Duration,
    /// How long before the token ends a Gateway connection gets a new one.
    pub refresh_before: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Timings {
            connect: Duration::from_secs(20),
            answer: Duration::from_secs(30),
            refresh_before: Duration::from_secs(60),
        }
    }
}
