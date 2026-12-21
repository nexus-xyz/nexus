//! `nexus sessions` while Nexus for desktop is closed: the app's own background service (nexus-host's `local` mode,
//! `nexus-desktop-gpui service`) runs the same sessions tools (`host_sessions_tool`, nexus-desktop-sessions'
//! `outside::service_tool`). The CLI reaches it as the app does (nexus-remote's `local` module): its WebSocket on its
//! Unix socket, or on Windows the named pipe in `run/host.pipe` (an older service's loopback port in `run/host.port`),
//! with the token in the app's data folder in the
//! hello. Reading that token is the CLI's access: only this person's account can, so no consent prompt asks.
//!
//! With no service running, the CLI starts one from the installed app's binary, as the app starts it.
//!
//! Its calls' hello declares no capability (nexus-host's `ui_routes`), so the service sends them none of its agents'
//! calls. `wait --interactive` holds one more connection that declares `secret`: the agents' `request_secret` calls are
//! asked on the terminal while the app is closed ([`Place::answer_secrets`]).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{self, Message};

use crate::Context;

/// The call that runs one sessions tool on the service (nexus-remote's `local::SESSIONS_TOOL_CALL`).
const TOOL_CALL: &str = "host_sessions_tool";
/// The app's identifier: its data folder's and its socket's folder's name.
const APP_ID: &str = "xyz.nexus.desktop";
/// How long a new service has to start listening (nexus-remote's `local::START_TIMEOUT`).
const START_WAIT: Duration = Duration::from_secs(20);
/// How long a service the CLI started stays with no client and nothing busy (nexus-host's `local::IDLE_EXIT`).
const IDLE_EXIT_SECS: u64 = 15 * 60;

#[cfg(unix)]
type Stream = std::os::unix::net::UnixStream;
/// The service's named pipe (a file here), or an older service's loopback port.
#[cfg(not(unix))]
type Stream = Box<dyn Duplex>;

#[cfg(not(unix))]
pub(crate) trait Duplex: std::io::Read + std::io::Write + Send {}
#[cfg(not(unix))]
impl<T: std::io::Read + std::io::Write + Send> Duplex for T {}

/// How `nexus sessions` reaches the sessions.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Way {
    /// The app's outside access, as before: the app answers, or nothing says the service could (its errors say why).
    App,
    /// The running background service.
    Service,
    /// No service runs and the app holds no sessions: start the service from this binary.
    Start(PathBuf),
    /// Nothing that runs Code sessions is installed here.
    NotInstalled,
}

/// The way for what this computer has now: the app answering its socket, the service's folder (`located`), the service
/// running, the app holding the sessions itself (its store's lock), and the installed app's binary. The app wins, so
/// nothing changes while it runs; a running app that holds the sessions itself keeps its own answer (outside access off).
pub(crate) fn way(
    app_answers: bool,
    located: bool,
    service_running: bool,
    app_holds_sessions: bool,
    binary: Option<PathBuf>,
) -> Way {
    if app_answers || !located || (app_holds_sessions && !service_running) {
        return Way::App;
    }
    if service_running {
        return Way::Service;
    }
    binary.map_or(Way::NotInstalled, Way::Start)
}

/// The service's files, in the app's data folder (nexus-host's `files.rs` layout).
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub data: PathBuf,
    /// Its Unix socket: in the runtime folder when there is one, else the data folder. Unused on Windows.
    pub socket: PathBuf,
}

impl Place {
    /// Where the app keeps its data for this person: None when the environment names no home.
    pub fn here(ctx: &Context) -> Option<Place> {
        let home = ctx.var("HOME").or_else(|| ctx.var("USERPROFILE")).map(PathBuf::from);
        let env = |name: &str| ctx.var(name).map(PathBuf::from);
        let data = nexus_workbench::accounts::desktop_data_dir(home.as_deref(), &env)?;
        let socket = match env("XDG_RUNTIME_DIR").filter(|dir| dir.is_absolute() && dir.is_dir()) {
            Some(dir) => dir.join(APP_ID).join("service.sock"),
            None => data.join("run").join("service.sock"),
        };
        Some(Place { data, socket })
    }

    fn run(&self, name: &str) -> PathBuf {
        self.data.join("run").join(name)
    }

    /// Whether the service runs: it holds its lock.
    pub fn running(&self) -> bool {
        held(&self.run("host.lock"))
    }

    /// Whether some process holds the sessions' store: the service, or the app running them itself.
    pub fn store_held(&self) -> bool {
        held(&self.run("workbench.lock"))
    }

    fn token(&self) -> Option<String> {
        let token = std::fs::read_to_string(self.data.join("token")).ok()?;
        Some(token.trim().to_string()).filter(|token| token.len() >= 32)
    }

    fn listening(&self) -> bool {
        if cfg!(unix) {
            self.socket.exists()
        } else {
            self.pipe().is_some() || self.port().is_some()
        }
    }

    /// The service's named pipe on Windows (nexus-host's `run/host.pipe`).
    fn pipe(&self) -> Option<String> {
        let name = std::fs::read_to_string(self.run("host.pipe")).ok()?;
        let name = name.trim();
        name.starts_with(r"\\.\pipe\").then(|| name.to_string())
    }

    fn port(&self) -> Option<u16> {
        std::fs::read_to_string(self.run("host.port"))
            .ok()?
            .trim()
            .parse()
            .ok()
            .filter(|port| *port > 0)
    }

    #[cfg(unix)]
    fn connect(&self) -> std::io::Result<Stream> {
        Stream::connect(&self.socket)
    }

    /// Its named pipe, opened as a file: identification only, so the service cannot act as this person. An older
    /// service wrote only its loopback port.
    #[cfg(not(unix))]
    fn connect(&self) -> std::io::Result<Stream> {
        use std::os::windows::fs::OpenOptionsExt as _;
        const SECURITY_SQOS_PRESENT: u32 = 0x0010_0000;
        const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
        const PIPE_BUSY: i32 = 231;
        let Some(name) = self.pipe() else {
            let port = self
                .port()
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no pipe or port file"))?;
            return Ok(Box::new(std::net::TcpStream::connect(("127.0.0.1", port))?));
        };
        let mut tries = 0;
        loop {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .security_qos_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
                .open(&name)
            {
                Err(error) if error.raw_os_error() == Some(PIPE_BUSY) && tries < 50 => tries += 1,
                opened => return Ok(Box::new(opened?)),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Starts the service from the app's binary `program`, as the app does (nexus-remote's `LocalService::spawn`):
    /// detached, its errors in `service.log`, and waits until it listens.
    pub fn start(&self, program: &Path) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("Could not start Nexus for desktop's background service: {e}");
        std::fs::create_dir_all(self.data.join("run")).map_err(failed)?;
        let log = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.data.join("service.log"))
            .map_err(failed)?;
        let mut command = std::process::Command::new(program);
        command
            .arg("service")
            .arg("--data")
            .arg(&self.data)
            .arg("--socket")
            .arg(&self.socket)
            .args(["--idle-exit", &IDLE_EXIT_SECS.to_string()])
            .arg("--app-program")
            .arg(program)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(log);
        // Not waited for: it outlives this command.
        drop(spawn_detached(&mut command).map_err(failed)?);
        let started = Instant::now();
        while started.elapsed() < START_WAIT {
            if self.running() && self.listening() && self.token().is_some() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(format!(
            "Nexus for desktop's background service did not start. See {}.",
            self.data.join("service.log").display()
        ))
    }

    /// Runs sessions tool `name` on the service: its structured answer, or its error. `wait` bounds the whole call.
    #[cfg(unix)]
    pub fn call(&self, name: &str, arguments: &Value, wait: Duration) -> Result<Value, String> {
        self.call_on(name, arguments, wait)
    }

    /// A pipe opened as a file takes no timeouts: the call runs on a thread of its own, given up on after `wait`.
    #[cfg(not(unix))]
    pub fn call(&self, name: &str, arguments: &Value, wait: Duration) -> Result<Value, String> {
        let (place, name, arguments) = (self.clone(), name.to_string(), arguments.clone());
        let (answer, answered) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = answer.send(place.call_on(&name, &arguments, wait));
        });
        answered
            .recv_timeout(wait)
            .unwrap_or_else(|_| Err("Nexus for desktop's background service did not answer in time.".into()))
    }

    /// A connection to the service after its hello, which declares `capabilities` (`nexus_host::ui_routes`). `wait`
    /// bounds each read on Unix; None: reads wait for as long as it takes.
    fn open(&self, capabilities: &[&str], wait: Option<Duration>) -> Result<tungstenite::WebSocket<Stream>, String> {
        let deadline = Instant::now() + wait.unwrap_or(START_WAIT);
        let token = self
            .token()
            .ok_or("Nexus for desktop's background service has no token yet.")?;
        let unreachable = |e: String| format!("Could not reach Nexus for desktop's background service: {e}");
        let stream = self.connect().map_err(|e| unreachable(e.to_string()))?;
        #[cfg(unix)]
        if let Some(wait) = wait {
            let _ = stream.set_read_timeout(Some(wait));
            let _ = stream.set_write_timeout(Some(wait.min(Duration::from_secs(5))));
        }
        let (mut socket, _) =
            tungstenite::client::client("ws://localhost/", stream).map_err(|e| unreachable(e.to_string()))?;
        let protocol = nexus_workbench::api::PROTOCOL;
        let hello = json!({"hello": {"token": token, "protocol": protocol, "capabilities": capabilities}});
        send(&mut socket, &hello).map_err(unreachable)?;
        let hello = read(&mut socket, deadline, |answer| {
            answer.get("hello").is_some() || answer.get("error").is_some()
        })
        .map_err(unreachable)?;
        if let Some(error) = hello["error"].as_str() {
            return Err(format!(
                "Nexus for desktop's background service refused the nexus CLI: {error}"
            ));
        }
        Ok(socket)
    }

    /// `nexus sessions wait --interactive`: until the service closes the connection, the agents' `request_secret`
    /// calls come here (the connection declares `secret`), and `ask(name, reason)` asks the person: their value, or
    /// None to decline. The service writes the value to the agent's file, as for the app's.
    pub fn answer_secrets(&self, ask: &dyn Fn(&str, &str) -> Option<String>) -> Result<(), String> {
        let secret = nexus_workbench::app_socket::Capability::Secret.name();
        let mut socket = self.open(&[secret], None)?;
        let mut next = 1;
        loop {
            let text = match socket.read() {
                Ok(Message::Text(text)) => text,
                Ok(Message::Close(_)) | Err(_) => {
                    return Err("Nexus for desktop's background service closed the connection.".into());
                }
                Ok(_) => continue,
            };
            let Ok(push) = serde_json::from_str::<Value>(text.as_str()) else {
                continue;
            };
            if let Some((id, message)) = secret_call(&push) {
                let arguments = &message["params"]["arguments"];
                let text = |key: &str| arguments[key].as_str().unwrap_or_default().to_string();
                let value = ask(&text("name"), &text("reason"));
                send(&mut socket, &secret_answer(next, id, message, &text("name"), value))?;
                next += 1;
            }
        }
    }

    fn call_on(&self, name: &str, arguments: &Value, wait: Duration) -> Result<Value, String> {
        let deadline = Instant::now() + wait;
        let unreachable = |e: String| format!("Could not reach Nexus for desktop's background service: {e}");
        // It declares no capability: the service sends this short connection none of the agents' calls.
        let mut socket = self.open(&[], Some(wait))?;
        let request = json!({"id": 1, "call": TOOL_CALL, "args": {"name": name, "arguments": arguments}});
        send(&mut socket, &request).map_err(unreachable)?;
        let reply = read(&mut socket, deadline, |answer| answer["id"] == 1)?;
        let _ = socket.close(None);
        match reply.get("error") {
            Some(error) => Err(error.as_str().unwrap_or("The sessions tool failed.").to_string()),
            None => Ok(reply["ok"].clone()),
        }
    }
}

/// The `request_secret` call in a pushed event: its id, and its MCP message. None for any other push.
pub(crate) fn secret_call(push: &Value) -> Option<(u64, &Value)> {
    let payload = &push["payload"];
    let wanted = push["event"] == nexus_workbench::app_socket::CALL_EVENT
        && payload["tools"] == nexus_workbench::mcp_servers::SECRET_TOOLS
        && payload["message"]["params"]["name"] == "request_secret";
    Some((payload["id"].as_u64()?, &payload["message"])).filter(|_| wanted)
}

/// The request (`id` on this connection) that answers call `call` (its MCP `message`, secret `name`) with the
/// person's `value`, or declines it: the app's answer (`nexus_desktop_mcp::secret_request::answer_remote`).
pub(crate) fn secret_answer(id: u64, call: u64, message: &Value, name: &str, value: Option<String>) -> Value {
    let (text, failed) = match value {
        Some(_) => (String::new(), false),
        None => (
            format!("The person declined to provide {name}. Go on without it, or ask them what to do."),
            true,
        ),
    };
    let mut reply = json!({"jsonrpc": "2.0", "id": message["id"],
        "result": {"content": [{"type": "text", "text": text}], "isError": failed}});
    if let Some(value) = value {
        reply[nexus_workbench::secret_files::VALUE_FIELD] = json!({"name": name, "value": value});
    }
    json!({"id": id, "call": nexus_workbench::app_socket::REPLY_CALL, "args": {"id": call, "reply": reply}})
}

/// Asks the person on this terminal for the secret `name` (why: `reason`), the agent's words shown safely. What they
/// type is not shown. None: they declined (Esc, Ctrl-C or nothing typed), or this is no terminal.
pub(crate) fn ask_on_terminal(name: &str, reason: &str) -> Option<String> {
    use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers, read};
    use std::io::IsTerminal as _;
    if !std::io::stdin().is_terminal() {
        return None;
    }
    let (name, reason) = (crate::safe_text::safe_text(name), crate::safe_text::safe_text(reason));
    eprintln!("\nAn agent asks for {name}: {reason}");
    eprint!("Type it and press Enter (Esc declines): ");
    crossterm::terminal::enable_raw_mode().ok()?;
    let mut typed = String::new();
    let answer = loop {
        match read() {
            Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Enter => break Some(typed),
                KeyCode::Esc => break None,
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break None,
                KeyCode::Backspace => {
                    typed.pop();
                }
                KeyCode::Char(c) => typed.push(c),
                _ => {}
            },
            Ok(Event::Paste(text)) => typed.push_str(&text),
            Ok(_) => {}
            Err(_) => break None,
        }
    };
    let _ = crossterm::terminal::disable_raw_mode();
    eprintln!();
    answer.filter(|value| !value.is_empty())
}

/// Gives the terminal back when `wait` ends during [`ask_on_terminal`]'s prompt: the process then exits without that
/// thread's own clean-up.
pub(crate) fn restore_terminal() {
    if crossterm::terminal::is_raw_mode_enabled().unwrap_or(false) {
        let _ = crossterm::terminal::disable_raw_mode();
        eprintln!();
    }
}

fn send(socket: &mut tungstenite::WebSocket<Stream>, message: &Value) -> Result<(), String> {
    socket
        .send(Message::text(message.to_string()))
        .map_err(|e| e.to_string())
}

/// The first JSON message that is `wanted`, past the service's pushed events.
fn read(
    socket: &mut tungstenite::WebSocket<Stream>,
    deadline: Instant,
    wanted: impl Fn(&Value) -> bool,
) -> Result<Value, String> {
    loop {
        if Instant::now() >= deadline {
            return Err("Nexus for desktop's background service did not answer in time.".into());
        }
        let text = match socket.read() {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) => return Err("Nexus for desktop's background service closed the connection.".into()),
            Ok(_) => continue,
            Err(error) => {
                return Err(format!(
                    "Nexus for desktop's background service did not answer: {error}"
                ));
            }
        };
        if let Ok(answer) = serde_json::from_str::<Value>(text.as_str())
            && wanted(&answer)
        {
            return Ok(answer);
        }
    }
}

/// Whether a process holds `lock` (nexus-host's exclusive file lock), checked without taking it.
fn held(lock: &Path) -> bool {
    let Ok(file) = std::fs::File::open(lock) else {
        return false;
    };
    matches!(file.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

/// Starts `command` apart from this one: its own process group, so a Ctrl-C in this terminal does not reach it.
#[cfg(unix)]
fn spawn_detached(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt as _;
    command.process_group(0).spawn()
}

/// Starts `command` apart from this one, as nexus-remote's `local::spawn_detached`: no console window, its own process
/// group, and out of the terminal's job unless the job refuses (access denied).
#[cfg(windows)]
fn spawn_detached(command: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    const ACCESS_DENIED: i32 = 5;
    let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
    match command.creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
        Err(error) if error.raw_os_error() == Some(ACCESS_DENIED) => command.creation_flags(flags).spawn(),
        spawned => spawned,
    }
}

#[cfg(test)]
#[path = "sessions_service_tests.rs"]
mod tests;
