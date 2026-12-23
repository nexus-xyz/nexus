use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use nexus_agents::Agent;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout};

use crate::probe::{self, End};

pub(super) async fn spawn(
    agent: Agent,
    command: Command,
    deadline: Instant,
) -> io::Result<(probe::Child, Peer<ChildStdin, BufReader<ChildStdout>>)> {
    let command = probe::command_async(agent, command, false, deadline, End::Immediate).await?;
    let mut child = probe::spawn(
        tokio::process::Command::from(command)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
        deadline,
        End::Immediate,
    )?;
    let (Some(input), Some(output)) = (child.take_stdin(), child.take_stdout()) else {
        return Err(io::Error::other("Could not connect to the agent."));
    };
    Ok((child, Peer::new(input, BufReader::new(output))))
}

pub(super) struct Reply(Option<Value>);

impl Reply {
    pub(super) fn result(self) -> Option<Value> {
        self.0?.as_object_mut()?.remove("result")
    }

    #[cfg(feature = "vibe")]
    pub(super) fn error(&self) -> Option<&Value> {
        self.0.as_ref()?.get("error")
    }
}

pub(super) struct Peer<W, R> {
    input: W,
    output: Lines<R>,
    next_id: u64,
}

impl<W: AsyncWrite + Unpin, R: AsyncBufRead + Unpin> Peer<W, R> {
    pub(super) fn new(input: W, output: R) -> Self {
        Self {
            input,
            output: output.lines(),
            next_id: 0,
        }
    }

    pub(super) async fn ask(&mut self, method: &str, params: Value) -> io::Result<Reply> {
        self.next_id += 1;
        let request = json!({"jsonrpc":"2.0","id":self.next_id,"method":method,"params":params});
        self.input.write_all(format!("{request}\n").as_bytes()).await?;
        while let Some(line) = self.output.next_line().await? {
            if let Ok(reply) = serde_json::from_str::<Value>(&line)
                && reply.get("id").and_then(Value::as_u64) == Some(self.next_id)
                && reply.get("method").is_none()
            {
                return Ok(Reply(Some(reply)));
            }
        }
        Ok(Reply(None))
    }

    pub(super) async fn initialize(&mut self, capabilities: Value) -> io::Result<Option<Value>> {
        Ok(self
            .ask(
                "initialize",
                json!({"protocolVersion":1,"clientCapabilities":capabilities}),
            )
            .await?
            .result())
    }

    pub(super) async fn open(&mut self, cwd: &Path) -> io::Result<Reply> {
        self.ask("session/new", json!({"cwd":cwd,"mcpServers":[]})).await
    }
}

pub(super) fn setting<'a>(reply: &'a Value, id: &str) -> Option<&'a Value> {
    reply["configOptions"]
        .as_array()?
        .iter()
        .find(|option| option["id"] == id)
}
