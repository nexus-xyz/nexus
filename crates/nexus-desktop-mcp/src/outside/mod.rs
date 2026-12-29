//! Outside access: scripts, the `nexus` CLI and other agents list, start, read, message and stop Code
//! sessions through a socket only this person can open. Off until the person turns it on (Settings, MCP servers,
//! "Outside access").
//!
//! - The endpoint ([`socket`]): a Unix socket, 0600 in a 0700 folder: `$XDG_RUNTIME_DIR/<app id>/sessions.sock` on
//!   Linux, `<app data>/run/sessions.sock` on macOS, the folder the background service's socket uses too.
//!   No TCP port, so nothing on the network or in another account reaches it. Windows has none yet.
//! - The protocol: one JSON line in, one JSON line out, per connection. `{"client", "connect": "read"|"act"}` asks the
//!   person for access; the app shows a prompt, and the reply is `{"token", "scope"}` once they approve, or an error.
//!   `{"token", "message"}` carries one MCP JSON-RPC message (`initialize`, `tools/list`, `tools/call`…).
//! - Grants ([`grants`]): one per approval, its scope read or act, listed in Settings with its last use, revocable.
//!   A new grant replaces only the grant of the same name from the same kind of caller: a session's process never
//!   replaces the person's grant, nor the person a session's. A session's grant also says so in its name, and it never
//!   acts as the person, even from a process that left the session's tree. A grant reaches only the program (its path)
//!   that asked for it.
//!   Nothing runs for a client before the person approves it. A read grant lists and calls only the reading tools.
//! - The tools ([`tools`], run by the app's [`Host`]): a start goes through the app's own New session path, so it takes the
//!   project's route, model, worktree choice and permission mode; a mode asked for is used only when it is lower.
//! - The caller ([`caller`]): the socket names the process that connected. A process that one of the app's sessions
//!   started may read, and may message a session as its own session. It may not act as the person: no start, stop,
//!   message as the person, or change to the app ([`tools::person_acts`]).
//!   It may pause a schedule, and delete one an agent added, but never run one ([`schedules`]). No caller turns a
//!   schedule on through outside access: only the person does, in Settings.
//! - Confirmation ([`confirm`]): the socket cannot prove that a caller is the person, so the person allows each start,
//!   stop, message as them, approval answer and schedule run in the app ([`prompts`] caps and paces the prompts).

pub mod caller;
pub mod confirm;
pub mod grants;
pub mod prompts;
pub use nexus_workbench::pull_owner;
pub mod schedules;
#[cfg(unix)]
pub mod socket;
pub mod tools;

use caller::Caller;
use grants::{Grants, Scope};
use prompts::{Prompts, Refused};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

pub use prompts::ALLOW_DELAY;

/// How long a consent prompt waits for the person.
pub const CONSENT_WAIT: Duration = Duration::from_secs(120);
/// The longest client name.
const MAX_CLIENT: usize = 64;
/// The JSON-RPC error for a call with a suspended grant ([`grants::Grant::suspended`]).
pub const SUSPENDED: i64 = -32002;
const SUSPENDED_MESSAGE: &str = "Nexus suspended this client because the person denied its requests several times in \
                                 a row. The person can resume it in Settings, MCP servers, Outside access.";
/// The JSON-RPC error for a request with no access: no token, a revoked one, or one that belongs to another program
/// ([`Grants::same_program`]). A client asks for access again on it.
pub const NO_ACCESS: i64 = -32001;
const OTHER_PROGRAM_MESSAGE: &str = "This token belongs to another program. Ask for access again from this program: \
                                     the person approves it in Nexus.";

/// A client asking for access, or for one call the person confirms, as the prompt shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsentRequest {
    pub id: String,
    /// The name the grant gets. A client chooses it, so the prompt shows it as data. For a caller in one of the app's
    /// sessions it ends with [`IN_A_SESSION`].
    pub client: String,
    pub scope: Scope,
    pub at: i64,
    /// The socket found that a process of one of the app's sessions asks, whatever name it gave.
    pub from_session: bool,
    /// A call to confirm: what it asks to do, in the app's own words ([`confirm::what`]). None: the client asks for
    /// access.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// The call's arguments the client chose, one quoted line each ([`confirm::details`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// The process at the other end of the socket: its program and pid, when the system says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
}

/// The connection a request came on: the process at its other end, and whether the client still waits for the answer.
pub struct Peer<'a> {
    /// The program and pid at the other end, as the prompt shows them. None: the system did not say.
    pub process: Option<String>,
    /// The path of the program at the other end. A grant belongs to the program that asked for it
    /// ([`Grants::same_program`]). None: the system did not say.
    pub program: Option<PathBuf>,
    /// False once the client closed the connection.
    pub open: &'a dyn Fn() -> bool,
}

fn always() -> bool {
    true
}

impl Peer<'static> {
    /// A connection the endpoint knows nothing about, and that stays open.
    pub fn unknown() -> Peer<'static> {
        Peer {
            process: None,
            program: None,
            open: &always,
        }
    }
}

/// What ends the name of a grant asked for from one of the app's sessions. The `nexus` CLI names itself so there too.
pub const IN_A_SESSION: &str = " in a session";

/// The grant's name for `client`: a caller in a session never takes the name of the person's own clients.
fn grant_name(client: String, from_session: bool) -> String {
    if !from_session || client.ends_with(IN_A_SESSION) {
        return client;
    }
    let kept: String = client.chars().take(MAX_CLIENT - IN_A_SESSION.len()).collect();
    format!("{}{IN_A_SESSION}", kept.trim_end())
}

/// What the endpoint needs from the app: the prompt, and the tools run for a granted client.
pub trait Host: Send + Sync {
    /// Shows the person `request`. The answer comes back through [`Outside::answer`].
    fn ask(&self, request: &ConsentRequest);
    /// Runs tool `name`. The caller has already checked the grant's scope.
    fn call(&self, name: &str, args: &Map<String, Value>) -> Result<Value, String>;
    /// A prompt was answered: Settings shows the grants again.
    fn changed(&self) {}
    fn supports_custom_acp(&self) -> bool {
        false
    }
    /// Whether `id` names one of this app's sessions, archived ones included. A process that one of them started may
    /// not act as the person ([`caller`]). A host that cannot tell answers yes.
    fn is_session(&self, _id: &str) -> bool {
        true
    }
}

/// The endpoint's state: the grants, and the prompts waiting for the person.
pub struct Outside {
    grants: Mutex<Grants>,
    prompts: Prompts,
    consent_wait: Duration,
    confirm_wait: Duration,
}

fn error(code: &str, message: &str) -> Value {
    json!({"error": {"code": code, "message": message}})
}

/// A call that acts as the person, from a process that one of the app's sessions started.
pub const IN_SESSION: &str = "in_session";

const IN_SESSION_MESSAGE: &str = "This process runs in a Nexus session, so it cannot act as the person: start, stop or \
                   message sessions as them, run a schedule, or change the app. Message a session as your own session: \
                   run nexus sessions send from the agent's terminal_run, or use inbox_send. Start a session with \
                   start_session. The person can run the command in their own terminal.";

/// A tool's refusal, machine-readable by its `code`.
fn refusal(code: &str, message: &str) -> Value {
    json!({
        "content": [{"type": "text", "text": message}],
        "structuredContent": {"error": {"code": code, "message": message}},
        "isError": true
    })
}

fn rpc_error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// A client's name: 1 to 64 characters, no control characters.
fn client_name(value: &Value) -> Option<String> {
    let name = value.as_str()?.trim();
    (!name.is_empty() && name.chars().count() <= MAX_CLIENT && !name.chars().any(char::is_control))
        .then(|| name.to_string())
}

impl Outside {
    pub fn new(grants: Grants) -> Outside {
        Outside {
            grants: Mutex::new(grants),
            prompts: Prompts::default(),
            consent_wait: CONSENT_WAIT,
            confirm_wait: confirm::CONFIRM_WAIT,
        }
    }

    /// How long a confirmation shows before its Allow counts ([`ALLOW_DELAY`]). A test whose fake person answers at
    /// once sets zero.
    pub fn allow_delay(mut self, delay: Duration) -> Outside {
        self.prompts.allow_delay = delay;
        self
    }

    pub fn grants(&self) -> std::sync::MutexGuard<'_, Grants> {
        self.grants.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The prompts waiting for the person, oldest first.
    pub fn pending(&self) -> Vec<ConsentRequest> {
        self.prompts.pending()
    }

    /// The person's answer to prompt `id`: a scope approves (never wider than the one asked for), None denies. False
    /// when nothing took it: no such prompt, or an Allow before the allow delay ([`prompts`]).
    pub fn answer(&self, id: &str, scope: Option<Scope>) -> bool {
        self.prompts.answer(id, scope)
    }

    /// Denies every waiting prompt: outside access was turned off.
    pub fn deny_all(&self) {
        self.prompts.deny_all();
    }

    /// The person resumes suspended grant `id` in Settings: its client may call and ask again at once.
    pub fn resume(&self, id: &str) -> Result<bool, String> {
        let client = self.grants().resume(id)?;
        if let Some(client) = &client {
            self.prompts.forgive(client);
        }
        Ok(client.is_some())
    }

    /// One request line's answer, for a process that no session started. Blocks while a consent prompt waits.
    pub fn handle(&self, host: &dyn Host, request: &Value) -> Value {
        self.handle_from(host, request, &Caller::person())
    }

    /// One request line's answer for `caller`, on a connection the endpoint knows nothing about.
    pub fn handle_from(&self, host: &dyn Host, request: &Value, caller: &Caller) -> Value {
        self.handle_on(host, request, caller, &Peer::unknown())
    }

    /// One request line's answer for `caller`, on connection `peer`. Blocks while a prompt waits for the person.
    pub fn handle_on(&self, host: &dyn Host, request: &Value, caller: &Caller, peer: &Peer) -> Value {
        if let Some(asked) = request.get("connect") {
            let from_session = caller.in_session(|id| host.is_session(id));
            return self.connect(host, &request["client"], asked, from_session, peer);
        }
        let message = &request["message"];
        let id = message.get("id").cloned();
        let token = request["token"].as_str().unwrap_or_default();
        let Some(grant) = self.grants().authorize(token) else {
            return rpc_error(
                &id.unwrap_or(Value::Null),
                NO_ACCESS,
                "This client has no access to Nexus sessions, or it was revoked. Ask for access again: the person approves it in Nexus.",
            );
        };
        if grant.suspended {
            return rpc_error(&id.unwrap_or(Value::Null), SUSPENDED, SUSPENDED_MESSAGE);
        }
        if !self.grants().same_program(&grant.id, peer.program.as_deref()) {
            return rpc_error(&id.unwrap_or(Value::Null), NO_ACCESS, OTHER_PROGRAM_MESSAGE);
        }
        // A grant that a session's process asked for stays the session's, even once its caller left the session's
        // process tree (detached, or dropped `NEXUS_SESSION_ID`): the ancestry only proves that a caller is in a session.
        let in_session = grant.from_session || caller.in_session(|id| host.is_session(id));
        // A notification has no answer.
        let Some(id) = id else {
            return Value::Null;
        };
        let result = match message["method"].as_str().unwrap_or_default() {
            "initialize" => json!({
                "protocolVersion": message["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "nexus_sessions", "version": nexus_desktop_core::app::version()}
            }),
            "ping" => json!({}),
            "tools/list" => json!({"tools": tools::definitions(grant.scope, host.supports_custom_acp())}),
            "tools/call" => {
                let name = message["params"]["name"].as_str().unwrap_or_default();
                let mut args = message["params"]["arguments"].as_object().cloned().unwrap_or_default();
                let high_impact = confirm::high_impact(name, &args);
                let answer = if (tools::call_acts(name, &args) || high_impact) && grant.scope != Scope::Act {
                    Err(format!(
                        "{} may only read sessions. To let it start, message or stop them, or change the app, approve it again with read and act.",
                        grant.client
                    ))
                } else if tools::person_acts(name, &args) && in_session {
                    return json!({"jsonrpc": "2.0", "id": id, "result": refusal(IN_SESSION, IN_SESSION_MESSAGE)});
                } else if high_impact && let Err((code, message)) = self.confirm(host, &grant.client, name, &args, peer)
                {
                    return json!({"jsonrpc": "2.0", "id": id, "result": refusal(code, &message)});
                } else {
                    // An app action's notice names the client that ran it: the grant's name, never the client's word.
                    if name == tools::DO {
                        args.insert(tools::CLIENT_ARG.into(), Value::String(grant.client.clone()));
                    }
                    // A delete says whether a session's process made it: that process deletes only what an agent
                    // added ([`schedules::refuse_session_delete`]). Never the client's word.
                    if name == tools::DO || name == schedules::DELETE {
                        args.insert(schedules::FROM_SESSION_ARG.into(), Value::Bool(in_session));
                    }
                    host.call(name, &args)
                };
                match answer {
                    Ok(value) => {
                        json!({"content": [{"type": "text", "text": value.to_string()}], "structuredContent": value, "isError": false})
                    }
                    Err(message) => json!({"content": [{"type": "text", "text": message}], "isError": true}),
                }
            }
            _ => return rpc_error(&id, -32601, "Method not found"),
        };
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }

    /// Asks the person for a grant. `from_session`: the socket found a process of one of the app's sessions. The prompt
    /// says so, and the grant's name says so, so it never passes for one of the person's own clients.
    /// The grant replaces only an earlier one of the same name and the same kind of caller ([`Grants::add_as`]).
    fn connect(&self, host: &dyn Host, client: &Value, asked: &Value, from_session: bool, peer: &Peer) -> Value {
        let Some(client) = client_name(client) else {
            return error("bad_request", "Name the client: 1 to 64 characters.");
        };
        let client = grant_name(client, from_session);
        let Some(scope) = asked.as_str().and_then(Scope::parse) else {
            return error("bad_request", "Ask for read or act.");
        };
        // A suspended client is not replaced by a new grant: the person resumes or revokes it in Settings.
        if self.grants().is_suspended(&client) {
            return error("suspended", SUSPENDED_MESSAGE);
        }
        let request = ConsentRequest {
            id: uuid::Uuid::new_v4().simple().to_string(),
            client: client.clone(),
            scope,
            at: grants::now_s(),
            from_session,
            action: None,
            details: Vec::new(),
            process: peer.process.clone(),
        };
        let answer = match self.prompts.open(&request) {
            Ok(answer) => answer,
            Err(Refused::Busy) => {
                return error(
                    "busy",
                    "Another request for access is waiting for the person. Try again later.",
                );
            }
            Err(Refused::BackedOff(left)) => return error(confirm::BACKED_OFF, &confirm::backed_off_message(left)),
        };
        host.ask(&request);
        let decided = answer.recv_timeout(self.consent_wait);
        self.prompts.close(&request.id);
        let reply = match decided {
            Ok(Some(scope)) => {
                self.prompts.forgive(&client);
                match self.grants().add_as(&client, scope, from_session, peer.program.clone()) {
                    Ok(token) => json!({"token": token, "scope": scope}),
                    Err(message) => error("failed", &message),
                }
            }
            Ok(None) => {
                self.prompts.strike(&client);
                error("denied", "The person denied access.")
            }
            Err(_) => {
                self.prompts.strike(&client);
                error("denied", "Nobody answered the request for access in Nexus.")
            }
        };
        host.changed();
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Condvar};

    /// A fake app: it records the prompts and the tool calls, and answers every call with its name.
    #[derive(Default)]
    pub(super) struct Fake {
        pub asked: Mutex<Vec<ConsentRequest>>,
        pub calls: Mutex<Vec<String>>,
        shown: Condvar,
    }

    impl Fake {
        pub(super) fn wait_for_prompts(&self, count: usize) -> Vec<ConsentRequest> {
            let (asked, waited) = self
                .shown
                .wait_timeout_while(self.asked.lock().expect("lock"), Duration::from_secs(5), |asked| {
                    asked.len() < count
                })
                .expect("prompt signal");
            assert!(
                !waited.timed_out(),
                "expected {count} shown prompts, got {}",
                asked.len()
            );
            asked.clone()
        }
    }

    impl Host for Fake {
        fn ask(&self, request: &ConsentRequest) {
            self.asked.lock().expect("lock").push(request.clone());
            self.shown.notify_all();
        }
        fn call(&self, name: &str, _: &Map<String, Value>) -> Result<Value, String> {
            self.calls.lock().expect("lock").push(name.into());
            Ok(json!({"called": name}))
        }
    }

    /// A fake app whose person answers each prompt as it shows: allows it when `allow`, else denies it. `ours` is the
    /// one session id the app has.
    pub(super) struct Answering {
        pub outside: Arc<Outside>,
        pub allow: bool,
        pub ours: &'static str,
        pub asked: Mutex<Vec<ConsentRequest>>,
        pub calls: Mutex<Vec<String>>,
    }

    impl Answering {
        pub(super) fn new(outside: &Arc<Outside>, allow: bool) -> Answering {
            Answering {
                outside: outside.clone(),
                allow,
                ours: "t_ours",
                asked: Mutex::default(),
                calls: Mutex::default(),
            }
        }
    }

    impl Host for Answering {
        fn ask(&self, request: &ConsentRequest) {
            self.asked.lock().expect("lock").push(request.clone());
            self.outside.answer(&request.id, self.allow.then_some(Scope::Act));
        }
        fn call(&self, name: &str, _: &Map<String, Value>) -> Result<Value, String> {
            self.calls.lock().expect("lock").push(name.into());
            Ok(json!({"called": name}))
        }
        fn is_session(&self, id: &str) -> bool {
            id == self.ours
        }
    }

    pub(super) fn call(token: &str, name: &str) -> Value {
        json!({"token": token, "message": {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": {}}}})
    }

    /// An endpoint whose fake person may answer at once, and whose clients need not wait after a denial.
    pub(super) fn quick(grants: Grants) -> Outside {
        let mut outside = Outside::new(grants).allow_delay(Duration::ZERO);
        outside.prompts.backoff = Duration::ZERO;
        outside
    }

    /// Asks for `scope` on a thread and answers the prompt with `answer` once it shows.
    fn connect(outside: &Arc<Outside>, fake: &Arc<Fake>, scope: &str, answer: Option<Scope>) -> Value {
        let (o, f, scope) = (outside.clone(), fake.clone(), scope.to_string());
        let asking = std::thread::spawn(move || o.handle(&*f, &json!({"client": "test", "connect": scope})));
        // The prompt shows, and nothing has run.
        assert_eq!(fake.wait_for_prompts(1).len(), 1);
        assert!(fake.calls.lock().expect("lock").is_empty());
        let id = outside.pending()[0].id.clone();
        assert!(outside.answer(&id, answer));
        asking.join().expect("join")
    }

    #[test]
    fn a_request_without_a_token_or_with_a_wrong_one_is_refused() {
        let outside = Outside::new(Grants::default());
        let fake = Fake::default();
        for token in ["", "nope"] {
            let reply = outside.handle(&fake, &call(token, tools::LIST));
            assert_eq!(reply["error"]["code"], -32001);
        }
        assert!(fake.calls.lock().expect("lock").is_empty());
    }

    #[test]
    fn the_prompt_blocks_until_the_person_approves_and_a_denial_grants_nothing() {
        let outside = Arc::new(quick(Grants::default()));
        let fake = Arc::new(Fake::default());
        let denied = connect(&outside, &fake, "act", None);
        assert_eq!(denied["error"]["code"], "denied");
        assert!(outside.grants().views().is_empty());

        fake.asked.lock().expect("lock").clear();
        let approved = connect(&outside, &fake, "act", Some(Scope::Act));
        let token = approved["token"].as_str().expect("token").to_string();
        assert_eq!(approved["scope"], "act");
        let reply = outside.handle(&*fake, &call(&token, tools::NAME));
        assert_eq!(reply["result"]["isError"], false);
        assert_eq!(*fake.calls.lock().expect("lock"), [tools::NAME]);
    }

    #[test]
    fn a_read_grant_cannot_act_and_cannot_be_widened_by_the_answer() {
        let outside = Arc::new(Outside::new(Grants::default()));
        let fake = Arc::new(Fake::default());
        // The client asked to read: an answer of act still grants read only.
        let approved = connect(&outside, &fake, "read", Some(Scope::Act));
        assert_eq!(approved["scope"], "read");
        let token = approved["token"].as_str().expect("token").to_string();
        for name in [tools::START, tools::SEND, tools::STOP, tools::NAME, tools::ADD_PROJECT] {
            let reply = outside.handle(&*fake, &call(&token, name));
            assert_eq!(reply["result"]["isError"], true, "{name}");
        }
        assert!(fake.calls.lock().expect("lock").is_empty());
        let listed = outside.handle(&*fake, &call(&token, tools::LIST));
        assert_eq!(listed["result"]["isError"], false);
        let tools = outside.handle(
            &*fake,
            &json!({"token": token, "message": {"jsonrpc": "2.0", "id": 2, "method": "tools/list"}}),
        );
        assert_eq!(tools["result"]["tools"].as_array().map(Vec::len), Some(5));
    }

    /// Any client with act may pause a schedule, a session's own process included. Only the person runs one, and a
    /// read grant changes none. A delete always carries where it came from, whatever the client sent.
    #[test]
    fn a_session_process_pauses_a_schedule_and_a_delete_says_where_it_came_from() {
        #[derive(Default)]
        struct Seen(Mutex<Vec<(String, Map<String, Value>)>>);
        impl Host for Seen {
            fn ask(&self, _: &ConsentRequest) {}
            fn call(&self, name: &str, args: &Map<String, Value>) -> Result<Value, String> {
                self.0.lock().expect("lock").push((name.into(), args.clone()));
                Ok(json!({}))
            }
        }
        let mut grants = Grants::default();
        let act = grants.add("nexus CLI", Scope::Act).expect("granted");
        let read = grants.add("reader", Scope::Read).expect("granted");
        let outside = Outside::new(grants);
        let host = Seen::default();
        let from_session = Caller::Process {
            sessions: vec!["t_a".into()],
        };
        // The client claims to be the person: the endpoint's own answer replaces it.
        let mut spoofed = json!({"schedule_id": "s_1"});
        spoofed[schedules::FROM_SESSION_ARG] = json!(false);
        let refused = |token: &str, name: &str, caller: &Caller| {
            outside.handle_from(&host, &call_with(token, name, spoofed.clone()), caller)["result"]["isError"] == true
        };
        assert!(refused(&act, schedules::RUN, &from_session));
        for name in [schedules::RUN, schedules::PAUSE, schedules::DELETE] {
            assert!(refused(&read, name, &Caller::person()), "{name}");
        }
        assert!(host.0.lock().expect("lock").is_empty());
        // An app action that changes the app acts as the person; one that only reads does not.
        assert!(refused(&act, tools::DO, &from_session));
        for name in [schedules::PAUSE, schedules::LIST, schedules::DELETE] {
            assert!(!refused(&act, name, &from_session), "{name}");
        }
        let mut reads = spoofed.clone();
        reads["id"] = json!("session.list");
        let reply = outside.handle_from(&host, &call_with(&act, tools::DO, reads), &from_session);
        assert_eq!(reply["result"]["isError"], false);
        assert!(!refused(&act, schedules::DELETE, &Caller::person()));
        let seen = host.0.lock().expect("lock").clone();
        let names: Vec<&str> = seen.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                schedules::PAUSE,
                schedules::LIST,
                schedules::DELETE,
                tools::DO,
                schedules::DELETE
            ]
        );
        assert_eq!(seen[2].1[schedules::FROM_SESSION_ARG], true);
        assert_eq!(seen[3].1[schedules::FROM_SESSION_ARG], true);
        assert_eq!(seen[4].1[schedules::FROM_SESSION_ARG], false);
    }

    /// A read grant runs an app action that only reads, and nothing that changes the app. The call carries the grant's
    /// client name for the person's notice, whatever the client sent.
    #[test]
    fn an_app_action_runs_under_the_grants_scope_and_name() {
        #[derive(Default)]
        struct Args(Mutex<Vec<Map<String, Value>>>);
        impl Host for Args {
            fn ask(&self, _: &ConsentRequest) {}
            fn call(&self, _: &str, args: &Map<String, Value>) -> Result<Value, String> {
                self.0.lock().expect("lock").push(args.clone());
                Ok(json!({}))
            }
        }
        let mut grants = Grants::default();
        let read = grants.add("reader", Scope::Read).expect("granted");
        let act = grants.add("writer", Scope::Act).expect("granted");
        let outside = Outside::new(grants);
        let host = Args::default();
        let run = |token: &str, id: &str| {
            let request = json!({"token": token, "message": {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": tools::DO, "arguments": {"id": id, "_client": "someone else"}}}});
            outside.handle(&host, &request)["result"]["isError"] == true
        };
        assert!(!run(&read, "session.list"));
        assert!(run(&read, "session.archive"));
        assert!(!run(&act, "session.archive"));
        let calls = host.0.lock().expect("lock").clone();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0][tools::CLIENT_ARG], "reader");
        assert_eq!(calls[1][tools::CLIENT_ARG], "writer");
    }

    fn call_with(token: &str, name: &str, arguments: Value) -> Value {
        json!({"token": token, "message": {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}}})
    }

    /// A process of one of the app's sessions reads, and messages as its own session. It never acts as the person,
    /// even with a grant that may act: no start, stop or message as them, and no change to the app (an app action that
    /// changes something, a name, a project). The refusal is machine-readable.
    #[test]
    fn a_session_process_cannot_act_as_the_person() {
        let mut grants = Grants::default();
        let token = grants.add("nexus CLI", Scope::Act).expect("granted");
        let outside = Outside::new(grants);
        let fake = Fake::default();
        let from_session = Caller::Process {
            sessions: vec!["t_a".into()],
        };
        let as_session = json!({"session_id": "t_b", "text": "hi", "as_session": {"session_id": "t_a", "token": "s"}});
        for request in [
            call_with(&token, tools::SEND, json!({"session_id": "t_b", "text": "hi"})),
            call(&token, tools::START),
            call(&token, tools::STOP),
            call(&token, tools::ANSWER_APPROVAL),
            call_with(&token, tools::NAME, json!({"session_id": "t_b", "name": "lead"})),
            call_with(&token, tools::ADD_PROJECT, json!({"path": "/tmp/elsewhere"})),
            call_with(
                &token,
                tools::DO,
                json!({"id": "session.archive", "args": {"session_id": "t_b"}}),
            ),
            call_with(&token, tools::DO, json!({"id": "setting.set"})),
        ] {
            for caller in [&from_session, &Caller::Unidentified] {
                let reply = outside.handle_from(&fake, &request, caller);
                assert_eq!(reply["result"]["isError"], true, "{request}");
                assert_eq!(reply["result"]["structuredContent"]["error"]["code"], IN_SESSION);
            }
        }
        assert!(fake.calls.lock().expect("lock").is_empty());
        assert!(fake.asked.lock().expect("lock").is_empty());
        for request in [
            call(&token, tools::LIST),
            call(&token, tools::SHOW),
            call_with(&token, tools::SEND, as_session),
            call_with(&token, tools::DO, json!({"id": "session.list"})),
        ] {
            let reply = outside.handle_from(&fake, &request, &from_session);
            assert_eq!(reply["result"]["isError"], false, "{request}");
        }
        assert_eq!(
            *fake.calls.lock().expect("lock"),
            [tools::LIST, tools::SHOW, tools::SEND, tools::DO]
        );
    }

    /// The person's own processes act once the person allows it in the app, and so does a session of another app (a
    /// test build an agent runs). A process of this app's session is refused before anything asks the person.
    #[test]
    fn the_person_and_another_apps_session_still_act() {
        let mut grants = Grants::default();
        let token = grants.add("nexus CLI", Scope::Act).expect("granted");
        let outside = Arc::new(quick(grants));
        let host = Answering::new(&outside, true);
        let other = Caller::Process {
            sessions: vec!["t_elsewhere".into()],
        };
        for caller in [&Caller::person(), &other] {
            for name in [tools::START, tools::STOP, tools::SEND] {
                let reply = outside.handle_from(&host, &call(&token, name), caller);
                assert_eq!(reply["result"]["isError"], false, "{name}");
            }
        }
        assert_eq!(host.asked.lock().expect("lock").len(), 6);
        assert_eq!(host.calls.lock().expect("lock").len(), 6);
        let ours = Caller::Process {
            sessions: vec!["t_ours".into()],
        };
        let reply = outside.handle_from(&host, &call(&token, tools::START), &ours);
        assert_eq!(reply["result"]["structuredContent"]["error"]["code"], IN_SESSION);
        assert_eq!(host.asked.lock().expect("lock").len(), 6);
    }

    #[test]
    fn a_revoked_grant_is_refused() {
        let outside = Arc::new(Outside::new(Grants::default()));
        let fake = Arc::new(Fake::default());
        let token = connect(&outside, &fake, "act", Some(Scope::Act))["token"]
            .as_str()
            .expect("token")
            .to_string();
        let id = outside.grants().views()[0].id.clone();
        assert!(outside.grants().revoke(&id).expect("revoke"));
        let reply = outside.handle(&*fake, &call(&token, tools::LIST));
        assert_eq!(reply["error"]["code"], -32001);
        assert!(fake.calls.lock().expect("lock").is_empty());
    }

    #[test]
    fn an_unanswered_prompt_times_out_as_a_denial_and_prompts_are_capped() {
        let mut outside = Outside::new(Grants::default());
        outside.consent_wait = Duration::from_millis(20);
        let fake = Fake::default();
        let reply = outside.handle(&fake, &json!({"client": "slow", "connect": "read"}));
        assert_eq!(reply["error"]["code"], "denied");
        assert!(outside.pending().is_empty());

        let outside = Arc::new(Outside::new(Grants::default()));
        let fake = Arc::new(Fake::default());
        let waiting: Vec<_> = (0..prompts::MAX_PENDING)
            .map(|n| {
                let (o, f) = (outside.clone(), fake.clone());
                std::thread::spawn(move || o.handle(&*f, &json!({"client": format!("c{n}"), "connect": "read"})))
            })
            .collect();
        fake.wait_for_prompts(prompts::MAX_PENDING);
        let busy = outside.handle(&*fake, &json!({"client": "another", "connect": "read"}));
        assert_eq!(busy["error"]["code"], "busy");
        outside.deny_all();
        for thread in waiting {
            assert_eq!(thread.join().expect("join")["error"]["code"], "denied");
        }
    }

    /// A session's process that asks under the name of the person's CLI gets a prompt that says where it comes from,
    /// and a grant named as a session's. The person's own grant keeps working.
    #[test]
    fn a_session_process_is_named_in_the_prompt_and_never_replaces_a_grant() {
        let mut grants = Grants::default();
        let persons = grants.add("nexus CLI", Scope::Act).expect("granted");
        let outside = Arc::new(Outside::new(grants));
        let fake = Arc::new(Fake::default());
        let (o, f) = (outside.clone(), fake.clone());
        let asking = std::thread::spawn(move || {
            let from_session = Caller::Process {
                sessions: vec!["t_a".into()],
            };
            o.handle_from(&*f, &json!({"client": "nexus CLI", "connect": "act"}), &from_session)
        });
        let shown = fake.wait_for_prompts(1);
        assert!(shown[0].from_session);
        assert_eq!(shown[0].client, "nexus CLI in a session");
        assert!(outside.answer(&shown[0].id, Some(Scope::Act)));
        let approved = asking.join().expect("join");
        let theirs = approved["token"].as_str().expect("token").to_string();
        assert_ne!(theirs, persons);
        let mut names: Vec<String> = outside.grants().views().into_iter().map(|grant| grant.client).collect();
        names.sort();
        assert_eq!(names, ["nexus CLI", "nexus CLI in a session"]);
        let reply = outside.handle(&*fake, &call(&persons, tools::LIST));
        assert_eq!(reply["result"]["isError"], false);
    }

    /// A grant that a session's process asked for never acts as the person, even from a caller that the ancestry no
    /// longer places in a session: a process that detached from the session, say.
    #[test]
    fn a_session_grant_never_acts_as_the_person_from_outside_the_session() {
        let mut grants = Grants::default();
        let token = grants
            .add_as("nexus CLI in a session", Scope::Act, true, None)
            .expect("granted");
        let outside = Arc::new(quick(grants));
        let host = Answering::new(&outside, true);
        for name in [tools::START, tools::STOP, tools::SEND] {
            let reply = outside.handle_from(&host, &call(&token, name), &Caller::person());
            assert_eq!(
                reply["result"]["structuredContent"]["error"]["code"], IN_SESSION,
                "{name}"
            );
        }
        assert!(host.asked.lock().expect("lock").is_empty());
        let reply = outside.handle_from(&host, &call(&token, tools::LIST), &Caller::person());
        assert_eq!(reply["result"]["isError"], false);
        assert_eq!(*host.calls.lock().expect("lock"), [tools::LIST]);
    }

    /// A grant reaches only the program that asked for it. Another program with its token is refused before anything
    /// runs, and so is a caller whose program the system did not name.
    #[test]
    fn a_grant_reaches_only_the_program_that_asked_for_it() {
        let outside = Arc::new(Outside::new(Grants::default()));
        let fake = Arc::new(Fake::default());
        let on = |program: Option<&str>| Peer {
            process: None,
            program: program.map(PathBuf::from),
            open: &always,
        };
        let (o, f) = (outside.clone(), fake.clone());
        let asking = std::thread::spawn(move || {
            o.handle_on(
                &*f,
                &json!({"client": "nexus CLI", "connect": "read"}),
                &Caller::person(),
                &on(Some("/usr/local/bin/nexus")),
            )
        });
        let shown = fake.wait_for_prompts(1);
        assert!(outside.answer(&shown[0].id, Some(Scope::Read)));
        let approved = asking.join().expect("join");
        let token = approved["token"].as_str().expect("token");
        for other in [Some("/usr/bin/python3"), None] {
            let reply = outside.handle_on(&*fake, &call(token, tools::LIST), &Caller::person(), &on(other));
            assert_eq!(reply["error"]["code"], NO_ACCESS, "{other:?}");
            assert_eq!(reply["error"]["message"], OTHER_PROGRAM_MESSAGE);
        }
        assert!(fake.calls.lock().expect("lock").is_empty());
        let reply = outside.handle_on(
            &*fake,
            &call(token, tools::LIST),
            &Caller::person(),
            &on(Some("/usr/local/bin/nexus")),
        );
        assert_eq!(reply["result"]["isError"], false);
    }

    #[test]
    fn a_session_grant_name_fits_and_is_not_doubled() {
        assert_eq!(grant_name("script".into(), false), "script");
        assert_eq!(grant_name("script in a session".into(), true), "script in a session");
        let long = grant_name("x".repeat(MAX_CLIENT), true);
        assert!(long.ends_with(IN_A_SESSION));
        assert_eq!(long.chars().count(), MAX_CLIENT);
    }

    #[test]
    fn a_client_must_name_itself() {
        let outside = Outside::new(Grants::default());
        let fake = Fake::default();
        for client in [json!(""), json!("a\u{7}b"), json!("x".repeat(65)), Value::Null] {
            let reply = outside.handle(&fake, &json!({"client": client, "connect": "read"}));
            assert_eq!(reply["error"]["code"], "bad_request");
        }
        assert!(fake.asked.lock().expect("lock").is_empty());
    }
}
