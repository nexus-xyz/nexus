//! The task that keeps the connection: it opens the socket, says hello, moves frames, and starts over when it drops.

use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::task::{Context, Poll};
use std::time::Duration;

use futures::channel::mpsc;
use futures::future::{Either, select};
use futures::{FutureExt, StreamExt};
use nexus_protocol::error::ErrorObject;
use nexus_protocol::hello::{ClientHello, PROTOCOL_VERSION};
use nexus_protocol::{ClientFrame, ServerFrame, ServerHello};

use crate::config::Config;
use crate::connection::{Command, Connection};
use crate::hello::read_answer;
use crate::marker::BoxFuture;
use crate::reconnect::{End, Next, Reconnect};
use crate::runtime::Runtime;
use crate::shared::{Shared, Status};
use crate::transport::{Incoming, Socket, Transport};

/// Keeps one client's connection. Run it as one task: natively on tokio, in a browser on the app's executor.
pub struct Driver {
    config: Config,
    transport: Box<dyn Transport>,
    runtime: Box<dyn Runtime>,
    commands: mpsc::UnboundedReceiver<Command>,
    connection: Connection,
    shared: Shared,
    timer: Option<(Duration, BoxFuture<()>)>,
}

/// How a wait ended.
enum Waited<T> {
    Done(T),
    /// The app asked to connect now.
    Reconnect,
    /// The app closed the client, or dropped every handle.
    Close,
}

/// The server's answer to the hello.
enum Answer {
    Accepted(Socket, ServerHello),
    /// The close comes after it.
    Refused(Socket, Box<ErrorObject>),
}

/// How a connection ended.
enum Served {
    Ended(End),
    Close,
}

/// What happens with or without a connection.
enum AppEvent {
    /// `None`: every handle is gone.
    Command(Option<Command>),
    Timer,
}

/// What happens while connected.
enum Event {
    App(AppEvent),
    Incoming(Option<Incoming>),
    Token(Result<String, String>),
}

impl Driver {
    pub(crate) fn new(
        config: Config,
        transport: Box<dyn Transport>,
        runtime: Box<dyn Runtime>,
        commands: mpsc::UnboundedReceiver<Command>,
        shared: Shared,
    ) -> Self {
        Driver {
            connection: Connection::new(config.timings),
            config,
            transport,
            runtime,
            commands,
            shared,
            timer: None,
        }
    }

    /// Connects, and stays connected until the app closes the client or drops every handle.
    pub async fn run(mut self) {
        self.connect_until_closed().await;
        self.connection.stop();
        self.shared.set(Status::Closed);
    }

    async fn connect_until_closed(&mut self) {
        let mut reconnect = Reconnect::default();
        loop {
            self.shared.set(Status::Connecting);
            let mut opening = self.open(reconnect.fresh_token);
            let opened = loop {
                match self.wait_for(&mut opening).await {
                    Waited::Done(opened) => break opened,
                    // It connects already.
                    Waited::Reconnect => {}
                    Waited::Close => return,
                }
            };
            let end = match opened {
                Ok((socket, hello)) => {
                    reconnect.accepted(&hello.limits);
                    let since = self.runtime.now();
                    self.connection.up(&hello, since);
                    self.shared.up(hello);
                    let served = self.serve(socket).await;
                    reconnect.was_up(self.runtime.now().saturating_sub(since));
                    match served {
                        Served::Ended(end) => end,
                        Served::Close => return,
                    }
                }
                Err(end) => end,
            };
            self.connection.down(end.code == Some(1009));
            match self.wait_to_retry(&mut reconnect, end).await {
                Waited::Done(()) => {}
                Waited::Reconnect => reconnect.start_over(),
                Waited::Close => return,
            }
        }
    }

    async fn wait_to_retry(&mut self, reconnect: &mut Reconnect, end: End) -> Waited<()> {
        match reconnect.after(&end, self.runtime.jitter()) {
            Next::After(wait) => {
                if !wait.is_zero() {
                    self.shared.set(Status::Waiting {
                        code: end.code,
                        retry_in: wait,
                    });
                }
                let sleep = self.runtime.sleep(wait);
                self.wait_for(sleep).await
            }
            Next::Stop => {
                self.connection.stop();
                self.shared.set(Status::Stopped {
                    code: end.code,
                    error: end.error,
                });
                self.wait_stopped().await
            }
        }
    }

    /// Opens a socket and says hello, within the connect time.
    fn open(&self, fresh_token: bool) -> BoxFuture<Result<(Socket, ServerHello), End>> {
        let token = self.config.tokens.token(fresh_token);
        let socket = self.transport.open();
        let client = self.config.client.clone();
        let opening = async move {
            // A failed token or socket is a failed connection: wait and try again.
            let token = token.await.map_err(|_| End::default())?;
            let mut socket = socket.await.map_err(|_| End::default())?;
            let hello = ClientFrame::Hello {
                hello: ClientHello {
                    protocol: PROTOCOL_VERSION,
                    token: Some(token.into()),
                    client: Some(client),
                    // The client takes no `uiRequest` yet, so it offers no screen work.
                    features: Vec::new(),
                },
            };
            let mut outbox = serde_json::to_string(&hello).into_iter().collect();
            loop {
                match poll_fn(|cx| socket.poll(cx, &mut outbox)).await {
                    Some(Incoming::Text(text)) => match read_answer(&text) {
                        Ok(ServerFrame::Hello { hello }) => return Ok(Answer::Accepted(socket, hello)),
                        Ok(ServerFrame::Error { error, .. }) => return Ok(Answer::Refused(socket, Box::new(error))),
                        _ => return Err(End::default()),
                    },
                    Some(Incoming::Activity) => {}
                    Some(Incoming::Closed(code)) => return Err(End { code, error: None }),
                    None => return Err(End::default()),
                }
            }
        };
        let timeout = self.runtime.sleep(self.config.timings.connect);
        Box::pin(async move {
            let (mut socket, error, timeout) = match select(pin!(opening), timeout).await {
                Either::Left((Ok(Answer::Refused(socket, error)), timeout)) => (socket, error, timeout),
                Either::Left((Ok(Answer::Accepted(socket, hello)), _)) => return Ok((socket, hello)),
                Either::Left((Err(end), _)) => return Err(end),
                Either::Right(_) => return Err(End::default()),
            };
            // A server that never closes still said why it refused, and that says what to do next.
            let code = match select(pin!(close_code(&mut socket)), timeout).await {
                Either::Left((code, _)) => code,
                Either::Right(_) => None,
            };
            Err(End {
                code,
                error: Some(error),
            })
        })
    }

    /// Waits for `future` with no connection. Calls and subscriptions queue up meanwhile, and calls still time out.
    async fn wait_for<T>(&mut self, mut future: impl Future<Output = T> + Unpin) -> Waited<T> {
        loop {
            let now = self.runtime.now();
            // Offline there is no `ping` to miss.
            let _ = self.connection.tick(now);
            self.arm(now);
            let event = poll_fn(|cx| match future.poll_unpin(cx) {
                Poll::Ready(done) => Poll::Ready(Ok(done)),
                Poll::Pending => self.poll_app(cx).map(Err),
            })
            .await;
            match event {
                Ok(done) => return Waited::Done(done),
                Err(AppEvent::Timer) => {}
                Err(AppEvent::Command(Some(Command::Reconnect))) => return Waited::Reconnect,
                Err(AppEvent::Command(None | Some(Command::Close))) => return Waited::Close,
                Err(AppEvent::Command(Some(command))) => self.obey(command),
            }
        }
    }

    /// Waits for the app's word after the server refused it. Calls fail at once: nothing will send them.
    async fn wait_stopped(&mut self) -> Waited<()> {
        while let Some(command) = self.commands.next().await {
            match command {
                Command::Reconnect => return Waited::Reconnect,
                Command::Close => break,
                other => {
                    self.obey(other);
                    self.connection.stop();
                }
            }
        }
        Waited::Close
    }

    async fn serve(&mut self, mut socket: Socket) -> Served {
        let mut token: Option<BoxFuture<Result<String, String>>> = None;
        loop {
            let now = self.runtime.now();
            if self.connection.tick(now).is_err() {
                return Served::Ended(End::default());
            }
            if self.connection.refresh_due(now) {
                token = Some(self.config.tokens.token(true));
            }
            self.arm(now);
            let event = poll_fn(|cx| {
                if let Poll::Ready(event) = self.poll_app(cx) {
                    return Poll::Ready(Event::App(event));
                }
                if let Poll::Ready(incoming) = socket.poll(cx, &mut self.connection.outbox) {
                    return Poll::Ready(Event::Incoming(incoming));
                }
                match token.as_mut().map(|token| token.poll_unpin(cx)) {
                    Some(Poll::Ready(answer)) => Poll::Ready(Event::Token(answer)),
                    _ => Poll::Pending,
                }
            })
            .await;
            let now = self.runtime.now();
            match event {
                Event::App(AppEvent::Timer) => {}
                Event::App(AppEvent::Command(Some(Command::Reconnect))) => self.connection.check(now),
                Event::App(AppEvent::Command(None | Some(Command::Close))) => {
                    self.close(socket).await;
                    return Served::Close;
                }
                Event::App(AppEvent::Command(Some(command))) => self.obey(command),
                Event::Incoming(Some(Incoming::Text(text))) => {
                    if self.connection.frame(&text, now).is_err() {
                        return Served::Ended(End::default());
                    }
                }
                Event::Incoming(Some(Incoming::Activity)) => self.connection.heard(now),
                Event::Incoming(Some(Incoming::Closed(code))) => return Served::Ended(End { code, error: None }),
                Event::Incoming(None) => return Served::Ended(End::default()),
                Event::Token(answer) => {
                    token = None;
                    // Without a new token the server closes with 4001 when the old one ends, and the client asks again.
                    if let Ok(answer) = answer {
                        self.connection.refresh_auth(answer, now);
                    }
                }
            }
        }
    }

    /// Sends what waits and closes with 1000, but does not wait long for a server that no longer reads.
    async fn close(&mut self, mut socket: Socket) {
        let mut outbox = std::mem::take(&mut self.connection.outbox);
        let closing = poll_fn(move |cx| socket.poll_close(cx, &mut outbox));
        let timeout = self.runtime.sleep(Duration::from_secs(1));
        select(pin!(closing), timeout).await;
    }

    fn obey(&mut self, command: Command) {
        let now = self.runtime.now();
        match command {
            Command::Call(call) => self.connection.call(call, now),
            Command::Watch(watch) => self.connection.watch(watch, now),
            Command::Unwatch(key) => self.connection.drop_watch(key, now),
            Command::CaughtUp(key) => self.connection.caught_up(key, now),
            // The loops above read these two.
            Command::Reconnect | Command::Close => {}
        }
    }

    /// Sets the timer for the connection's next deadline.
    fn arm(&mut self, now: Duration) {
        let Some(at) = self.connection.deadline() else {
            self.timer = None;
            return;
        };
        // A timer that fires early is harmless, and keeps a busy stream from making one timer per frame.
        if self
            .timer
            .as_ref()
            .is_none_or(|(armed, _)| at < *armed || *armed <= now)
        {
            self.timer = Some((at, self.runtime.sleep(at.saturating_sub(now))));
        }
    }

    /// A command or the timer, whichever is ready.
    fn poll_app(&mut self, cx: &mut Context<'_>) -> Poll<AppEvent> {
        if let Poll::Ready(command) = self.commands.poll_next_unpin(cx) {
            return Poll::Ready(AppEvent::Command(command));
        }
        if let Some((_, timer)) = &mut self.timer
            && Pin::new(timer).poll(cx).is_ready()
        {
            self.timer = None;
            return Poll::Ready(AppEvent::Timer);
        }
        Poll::Pending
    }
}

/// Waits for the server's close, and gives its code.
async fn close_code(socket: &mut Socket) -> Option<u16> {
    let mut outbox = VecDeque::new();
    loop {
        match poll_fn(|cx| socket.poll(cx, &mut outbox)).await {
            Some(Incoming::Closed(code)) => return code,
            Some(_) => {}
            None => return None,
        }
    }
}
