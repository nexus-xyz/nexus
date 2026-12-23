//! The live event feed, `GET /events` over SSE. The board pings every 15 s and closes the stream after about 280 s;
//! every reconnect waits, even after a clean close. The feed resumes with `Last-Event-ID` from
//! the last cursor it read, so nothing is skipped or repeated.

use std::collections::VecDeque;
use std::time::Duration;

use futures::{Stream, StreamExt as _};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Method, Url};

use crate::error::transport;
use crate::platform::{self, Chunks, sleep};
use crate::sse::{Frame, Parser};
use crate::{Board, Error, Event, Result};

/// The wait after a first failure, doubled after each failure in a row up to [`MAX_BACKOFF`], as Board's own client.
const FIRST_BACKOFF: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

pub(crate) struct Feed {
    board: Board,
    url: Url,
    /// The last `id` the board sent: where the next connection resumes.
    cursor: Option<String>,
    response: Option<Chunks>,
    parser: Parser,
    ready: VecDeque<Result<Event>>,
    /// Failures in a row: the next connection waits for them.
    failures: u32,
    done: bool,
}

impl Feed {
    pub(crate) fn new(board: Board, url: Url, cursor: Option<String>) -> Feed {
        Feed {
            board,
            url,
            cursor,
            response: None,
            parser: Parser::default(),
            ready: VecDeque::new(),
            failures: 0,
            done: false,
        }
    }

    pub(crate) fn into_stream(self) -> impl Stream<Item = Result<Event>> + 'static {
        futures::stream::unfold(
            self,
            |mut feed| async move { feed.next().await.map(|item| (item, feed)) },
        )
    }

    async fn next(&mut self) -> Option<Result<Event>> {
        loop {
            if let Some(item) = self.ready.pop_front() {
                return Some(item);
            }
            if self.done {
                return None;
            }
            let Some(response) = self.response.as_mut() else {
                if self.failures > 0 {
                    sleep(backoff(self.failures)).await;
                }
                match self.connect().await {
                    Ok(response) => {
                        self.parser = Parser::default();
                        self.response = Some(response);
                    }
                    Err(error) => {
                        self.failures = self.failures.saturating_add(1);
                        self.done = error.is_final();
                        return Some(Err(error));
                    }
                }
                continue;
            };
            match response.next().await {
                Some(Ok(bytes)) => {
                    for frame in self.parser.push(&bytes) {
                        self.read(frame);
                    }
                }
                // The board ended the stream, as it does every ~280 s.
                None => {
                    // A successful handshake can still be an empty proxy response.
                    self.response = None;
                    self.failures = self.failures.saturating_add(1);
                }
                // A drop, or 45 s without even a ping (`platform.rs`).
                Some(Err(error)) => {
                    self.response = None;
                    self.failures = self.failures.saturating_add(1);
                    return Some(Err(error));
                }
            }
        }
    }

    async fn connect(&mut self) -> Result<Chunks> {
        let mut request = self
            .board
            .request(Method::GET, self.url.clone())
            .header(ACCEPT, "text/event-stream");
        if let Some(cursor) = &self.cursor {
            request = request.header("last-event-id", cursor);
        }
        let response = self.board.answer(request).await?;
        let stream = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|header| header.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("text/event-stream"));
        if !stream || response.status() == reqwest::StatusCode::NO_CONTENT {
            return Err(transport("expected a Board event stream"));
        }
        Ok(platform::chunks(response))
    }

    fn read(&mut self, frame: Frame) {
        self.failures = 0;
        if let Some(id) = frame.id.filter(|id| !id.is_empty()) {
            self.cursor = Some(id);
        }
        if frame.event == "board" && !frame.data.is_empty() {
            let event = serde_json::from_str(&frame.data)
                .map_err(|error| Error::Transport(format!("the board sent an unreadable event: {error}")));
            self.ready.push_back(event);
        }
    }
}

fn backoff(failures: u32) -> Duration {
    FIRST_BACKOFF
        .saturating_mul(1 << failures.saturating_sub(1).min(6))
        .min(MAX_BACKOFF)
}
