use super::*;
use nexus_client::CoreError;
use std::sync::Mutex;

/// A log in memory: each thread's event bodies, numbered from 1, and the archived ones. The threads in `unknown` have
/// an agent this build does not know, as the store lists them.
#[derive(Default)]
struct Memory {
    threads: Mutex<Vec<(String, Vec<String>, bool)>>,
    unknown: Mutex<HashSet<String>>,
    /// The threads Gateway owns (a bot's conversation).
    owned: Mutex<HashSet<String>>,
}

impl Memory {
    fn with(threads: &[(&str, usize, bool)]) -> Memory {
        Memory {
            threads: Mutex::new(
                threads
                    .iter()
                    .map(|(id, count, archived)| {
                        let bodies = (1..=*count)
                            .map(|seq| format!(r#"{{"kind":"user","n":{seq}}}"#))
                            .collect();
                        (id.to_string(), bodies, *archived)
                    })
                    .collect(),
            ),
            unknown: Mutex::default(),
            owned: Mutex::default(),
        }
    }
}

impl Log for Memory {
    fn threads(&self) -> Result<Vec<LoggedThread>> {
        let unknown = self.unknown.lock().map_err(|_| "poisoned")?;
        let owned = self.owned.lock().map_err(|_| "poisoned")?;
        Ok(self
            .threads
            .lock()
            .map_err(|_| "poisoned")?
            .iter()
            .map(|(id, bodies, archived)| LoggedThread {
                id: id.clone(),
                last_seq: bodies.len() as i64,
                archived: *archived,
                known: !unknown.contains(id),
                gateway_owned: owned.contains(id),
            })
            .collect())
    }

    fn events_after(&self, thread_id: &str, after: i64, limit: usize) -> Result<Vec<EventText>> {
        let threads = self.threads.lock().map_err(|_| "poisoned")?;
        let bodies = threads
            .iter()
            .find(|(id, _, _)| id == thread_id)
            .map(|(_, bodies, _)| bodies.clone())
            .unwrap_or_default();
        Ok(bodies
            .into_iter()
            .enumerate()
            .map(|(index, body)| EventText {
                seq: index as i64 + 1,
                at: 1_000 + index as i64,
                body,
            })
            .skip(after as usize)
            .take(limit)
            .collect())
    }
}

/// Gateway in memory, with the routes' rules: contiguous, idempotent, and off when told.
#[derive(Default)]
struct Fake {
    stored: Mutex<HashMap<String, Vec<Value>>>,
    /// What each thread sent while the history was off: Gateway reads it and stores none of it.
    unstored: Mutex<HashMap<String, Vec<Value>>>,
    off: Mutex<bool>,
    down: Mutex<bool>,
    calls: Mutex<Vec<String>>,
    /// Threads whose appends fail with this error, and store nothing.
    failing: Mutex<HashMap<String, Error>>,
    /// The next append stores its events, and then its answer is lost.
    lose_answer: Mutex<bool>,
}

fn refused(status: u16, code: &str) -> Error {
    Error::Core(Box::new(CoreError {
        status,
        message: code.into(),
        code: Some(code.into()),
        interval: None,
        details: None,
    }))
}

impl Remote for Fake {
    fn marks(&self) -> BoxFuture<'_, std::result::Result<Option<HashMap<String, i64>>, Error>> {
        Box::pin(async move {
            self.calls.lock().expect("calls").push("list".into());
            if *self.down.lock().expect("down") {
                return Err(Error::Transport(nexus_client::Transport::Timeout));
            }
            if *self.off.lock().expect("off") {
                return Ok(None);
            }
            let stored = self.stored.lock().expect("stored");
            Ok(Some(
                stored
                    .iter()
                    .map(|(id, events)| (id.clone(), events.len() as i64))
                    .collect(),
            ))
        })
    }

    fn append<'a>(
        &'a self,
        thread_id: &'a str,
        events: Vec<Value>,
    ) -> BoxFuture<'a, std::result::Result<Option<i64>, Error>> {
        Box::pin(async move {
            self.calls
                .lock()
                .expect("calls")
                .push(format!("append {thread_id} {}", events.len()));
            if *self.down.lock().expect("down") {
                return Err(Error::Transport(nexus_client::Transport::Timeout));
            }
            if *self.off.lock().expect("off") {
                let mut unstored = self.unstored.lock().expect("unstored");
                unstored.entry(thread_id.to_string()).or_default().extend(events);
                return Ok(None);
            }
            if let Some(error) = self.failing.lock().expect("failing").get(thread_id) {
                return Err(error.clone());
            }
            let mut stored = self.stored.lock().expect("stored");
            let have = stored.entry(thread_id.to_string()).or_default();
            // All or nothing, as Gateway's transaction.
            let mut next = have.clone();
            for event in events {
                let seq = event["seq"].as_i64().expect("seq");
                let at = usize::try_from(seq - 1).expect("from 1");
                match next.get(at) {
                    Some(kept) if *kept == event => {}
                    Some(_) => return Err(refused(409, "event_conflict")),
                    None if at == next.len() => next.push(event),
                    None => return Err(refused(409, "seq_gap")),
                }
            }
            *have = next;
            if std::mem::take(&mut *self.lose_answer.lock().expect("lose")) {
                return Err(Error::Transport(nexus_client::Transport::Timeout));
            }
            Ok(Some(have.len() as i64))
        })
    }

    fn delete<'a>(&'a self, thread_id: &'a str) -> BoxFuture<'a, std::result::Result<(), Error>> {
        Box::pin(async move {
            self.calls.lock().expect("calls").push(format!("delete {thread_id}"));
            self.stored.lock().expect("stored").remove(thread_id);
            Ok(())
        })
    }
}

fn stored(pusher: &Pusher<Memory, Fake>, id: &str) -> usize {
    pusher.remote.stored.lock().expect("stored").get(id).map_or(0, Vec::len)
}

fn calls(pusher: &Pusher<Memory, Fake>) -> Vec<String> {
    std::mem::take(&mut *pusher.remote.calls.lock().expect("calls"))
}

#[tokio::test]
async fn upload_redacts_current_and_previous_values_only_in_the_sent_copy() {
    const PREVIOUS: &str = "fake-previous-github-token";
    const CURRENT: &str = "fake-current-github-token";
    let secrets = HistorySecrets::default();
    let folder = tempfile::tempdir().expect("host folder");
    let env = folder.path().join(nexus_credentials::AGENT_ENV_FILE);
    let files = AgentFiles::new(folder.path().to_path_buf()).with_history_secrets(Some(secrets.clone()));
    crate::files::save_private(&env, &format!("GH_TOKEN={PREVIOUS}\n")).expect("previous credentials");
    let _ = files.agent_env();
    let (url, seen) = crate::test_http::gateway(1, |_, _| json!({ "enabled": true, "lastSeq": 1 })).await;
    let log = Memory::with(&[("a", 1, false)]);
    let body = json!({
        "kind": "tool",
        "input": { "items": [{ "token": PREVIOUS }, CURRENT] },
    });
    log.threads.lock().expect("threads")[0].1[0] = body.to_string();
    let gateway = Gateway {
        client: crate::gateway::TokenClient::new(&url, Some("fake-machine-key".into())),
        machine_id: "machine".into(),
    };
    let mut pusher = Pusher::with_secrets(log, gateway, secrets);
    pusher.agent_files = Some(Arc::new(files));
    pusher.marks = Some(HashMap::new());
    crate::files::save_private(&env, &format!("GH_TOKEN={CURRENT}\n")).expect("current credentials");

    assert_eq!(pusher.round().await, Outcome::Done);

    let [(route, bytes)] = seen
        .await
        .expect("Gateway received request")
        .try_into()
        .expect("one request");
    assert_eq!(route, "POST /v1/cloud/machines/machine/history/a/events");
    let sent = String::from_utf8(bytes).expect("JSON text");
    assert!(!sent.contains(PREVIOUS) && !sent.contains(CURRENT));
    let request: Value = serde_json::from_str(&sent).expect("request JSON");
    let uploaded = &request["events"][0];
    let sent_body: Value = serde_json::from_str(uploaded["body"].as_str().expect("body")).expect("event");
    assert_eq!(
        sent_body["input"]["items"],
        json!([{ "token": "[redacted]" }, "[redacted]"])
    );
    assert_eq!(
        pusher.log.events_after("a", 0, 1).expect("events")[0].body,
        body.to_string()
    );
}

#[tokio::test]
async fn backfills_from_gateways_last_number_in_batches() {
    let fake = Fake::default();
    // Gateway already has the first 10 of `a`, from before the machine slept.
    let earlier = Memory::with(&[("a", 10, false)]);
    let mut first = Pusher::new(earlier, fake);
    assert_eq!(first.round().await, Outcome::Done);
    let fake = first.remote;
    fake.calls.lock().expect("calls").clear();

    let mut pusher = Pusher::new(
        Memory::with(&[("a", 50, false), ("b", 3, false), ("off", 2, true)]),
        fake,
    );
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(
        (stored(&pusher, "a"), stored(&pusher, "b"), stored(&pusher, "off")),
        (50, 3, 0)
    );
    // From 11, 32 at a time, with `b` between the two batches of `a`. Gateway has no history of the archived
    // thread, so none starts.
    assert_eq!(calls(&pusher), ["list", "append a 32", "append b 3", "append a 8"]);

    // Nothing new: no call at all.
    assert_eq!(pusher.round().await, Outcome::Done);
    assert!(calls(&pusher).is_empty());
}

/// A thread whose calls fail waits on its own, from 2 seconds up: the others are sent at once, and so is each round's
/// new work.
#[tokio::test(start_paused = true)]
async fn a_failing_thread_waits_alone_and_the_others_go_on() {
    let fake = Fake::default();
    fake.failing
        .lock()
        .expect("failing")
        .insert("a".into(), refused(500, "internal"));
    let mut pusher = Pusher::new(Memory::with(&[("a", 3, false), ("b", 2, false)]), fake);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!((stored(&pusher, "a"), stored(&pusher, "b")), (0, 2));
    calls(&pusher);

    pusher.log.threads.lock().expect("threads")[1].1.push("{}".into());
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["append b 1"], "`a` waits");

    tokio::time::advance(FIRST_BACKOFF).await;
    pusher.remote.failing.lock().expect("failing").clear();
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["append a 3"]);
    assert_eq!(stored(&pusher, "a"), 3);
}

/// Gateway out of reach is no thread's fault: the round stops, and the task waits as a whole.
#[tokio::test]
async fn a_failure_waits_and_the_retry_sends_nothing_twice() {
    let fake = Fake::default();
    *fake.down.lock().expect("down") = true;
    let mut pusher = Pusher::new(Memory::with(&[("a", 4, false)]), fake);
    assert_eq!(pusher.round().await, Outcome::Failed);
    let mut backoff = FIRST_BACKOFF;
    assert_eq!(wait(Outcome::Failed, &mut backoff), Duration::from_secs(2));
    assert_eq!(wait(Outcome::Failed, &mut backoff), Duration::from_secs(4));
    for _ in 0..20 {
        wait(Outcome::Failed, &mut backoff);
    }
    assert_eq!(backoff, MOST_BACKOFF);
    assert_eq!(wait(Outcome::Done, &mut backoff), TICK);
    assert_eq!(backoff, FIRST_BACKOFF);

    *pusher.remote.down.lock().expect("down") = false;
    assert_eq!(pusher.round().await, Outcome::Done);
    // Marks lost (a restart): the batch goes again and Gateway stores it once.
    pusher.marks = Some(HashMap::new());
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(stored(&pusher, "a"), 4);
}

/// A secret learned after a batch went out, whose answer was lost, does not change that batch: Gateway may keep its
/// first copy, and refuses another. Only events after it are redacted with the new secret.
#[tokio::test]
async fn a_retry_sends_the_bytes_of_the_first_try() {
    const LEARNED: &str = "fake-token-learned-later";
    let secrets = HistorySecrets::default();
    let log = Memory::with(&[("a", 1, false)]);
    log.threads.lock().expect("threads")[0].1[0] = json!({ "kind": "tool", "output": LEARNED }).to_string();
    let fake = Fake::default();
    *fake.lose_answer.lock().expect("lose") = true;
    let mut pusher = Pusher::with_secrets(log, fake, secrets.clone());
    assert_eq!(pusher.round().await, Outcome::Failed);

    secrets.remember([LEARNED]);
    pusher.log.threads.lock().expect("threads")[0]
        .1
        .push(json!({ "kind": "user", "text": LEARNED }).to_string());
    assert_eq!(pusher.round().await, Outcome::Done);

    assert_eq!(calls(&pusher), ["list", "append a 1", "append a 2"]);
    let kept = pusher.remote.stored.lock().expect("stored")["a"].clone();
    assert!(kept[0]["body"].as_str().expect("body").contains(LEARNED));
    assert!(!kept[1]["body"].as_str().expect("body").contains(LEARNED));
}

#[tokio::test(start_paused = true)]
async fn disagreements_read_the_marks_again_and_never_delete() {
    let fake = Fake::default();
    let mut pusher = Pusher::new(Memory::with(&[("a", 3, false)]), fake);
    assert_eq!(pusher.round().await, Outcome::Done);
    // The owner deleted the thread's history in an app: Gateway now has none, the pusher thinks 3.
    pusher.remote.stored.lock().expect("stored").clear();
    pusher.log.threads.lock().expect("threads")[0].1.push("{}".into());
    assert_eq!(pusher.round().await, Outcome::Resync);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(stored(&pusher, "a"), 4);

    // Gateway keeps another copy of event 1 (sent by an earlier run of the host) and the pusher lost its mark: the
    // copy stays, and the pusher goes on after Gateway's number.
    pusher
        .remote
        .stored
        .lock()
        .expect("stored")
        .insert("a".into(), vec![json!({ "seq": 1, "body": "other" })]);
    pusher.marks = Some(HashMap::new());
    calls(&pusher);
    assert_eq!(pusher.round().await, Outcome::Resync);
    assert_eq!(pusher.round().await, Outcome::Done);
    tokio::time::advance(FIRST_BACKOFF).await;
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["append a 4", "list", "append a 3"]);
    assert_eq!(stored(&pusher, "a"), 4);
    assert_eq!(pusher.remote.stored.lock().expect("stored")["a"][0]["body"], "other");
}

/// Archiving a thread keeps its history on Gateway, and its last events still go. Deleting a thread deletes it.
#[tokio::test]
async fn archived_threads_keep_their_history_and_deleted_ones_go() {
    let fake = Fake::default();
    let mut pusher = Pusher::new(Memory::with(&[("a", 2, false), ("b", 2, false)]), fake);
    assert_eq!(pusher.round().await, Outcome::Done);
    {
        let mut threads = pusher.log.threads.lock().expect("threads");
        threads[0].2 = true;
        threads[0].1.push("{}".into());
        threads.remove(1);
    }
    calls(&pusher);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["delete b", "append a 1"]);
    assert_eq!((stored(&pusher, "a"), stored(&pusher, "b")), (3, 0));

    *pusher.remote.off.lock().expect("off") = true;
    pusher.marks = None;
    pusher.log.threads.lock().expect("threads")[0].1.push("{}".into());
    assert_eq!(pusher.round().await, Outcome::Off);
    assert_eq!(pusher.round().await, Outcome::Off);
    assert_eq!(stored(&pusher, "a"), 3);
    assert!(
        pusher.remote.unstored.lock().expect("unstored").is_empty(),
        "not a session Gateway owns"
    );
    let mut backoff = FIRST_BACKOFF;
    assert_eq!(wait(Outcome::Off, &mut backoff), TICK);
}

/// A log whose thread `bot` Gateway owns and whose thread `mine` the person owns, each with a turn: the input with its
/// words, the turn's start, the agent's answer, a tool call and the turn's end.
fn two_sessions() -> Memory {
    let turn = |input: &str| {
        vec![
            json!({ "kind": "user", "text": "secret words", "inputId": input }).to_string(),
            json!({ "kind": "turnStart", "turnId": "t_1", "inputId": input }).to_string(),
            json!({ "kind": "assistant", "text": "secret answer" }).to_string(),
            json!({ "kind": "tool", "input": { "command": "cat secret.txt" } }).to_string(),
            json!({ "kind": "turnEnd", "turnId": "t_1", "status": "completed", "inputId": input, "cut": false })
                .to_string(),
        ]
    };
    let log = Memory::default();
    *log.threads.lock().expect("threads") = vec![
        ("bot".into(), turn("in_1"), false),
        ("mine".into(), turn("in_2"), false),
    ];
    log.owned.lock().expect("owned").insert("bot".into());
    log
}

fn unstored(pusher: &Pusher<Memory, Fake>, id: &str) -> Vec<Value> {
    pusher
        .remote
        .unstored
        .lock()
        .expect("unstored")
        .get(id)
        .cloned()
        .unwrap_or_default()
}

/// With the history off, a session Gateway owns sends each event as a marker with no content, and asks Gateway again
/// only after the recheck. Any other session sends nothing.
#[tokio::test(start_paused = true)]
async fn with_history_off_a_session_gateway_owns_sends_only_its_markers() {
    let fake = Fake::default();
    *fake.off.lock().expect("off") = true;
    let mut pusher = Pusher::new(two_sessions(), fake);
    assert_eq!(pusher.round().await, Outcome::Off);
    assert_eq!(calls(&pusher), ["list", "append bot 5"]);
    let sent = unstored(&pusher, "bot");
    assert_eq!(
        sent.iter()
            .map(|event| event["seq"].as_i64().expect("seq"))
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5],
        "every event's place, so Gateway sees the turn move"
    );
    let text = serde_json::to_string(&sent).expect("JSON");
    assert!(!text.contains("secret"), "no content: {text}");
    let body = |at: usize| serde_json::from_str::<Value>(sent[at]["body"].as_str().expect("body")).expect("JSON");
    assert_eq!(body(0), json!({ "kind": "user", "inputId": "in_1" }));
    assert_eq!(
        body(1),
        json!({ "kind": "turnStart", "turnId": "t_1", "inputId": "in_1" })
    );
    assert_eq!(sent[2]["omittedBytes"], 0);
    assert_eq!(
        body(4),
        json!({ "kind": "turnEnd", "turnId": "t_1", "status": "completed", "inputId": "in_1", "cut": false })
    );
    assert!(unstored(&pusher, "mine").is_empty());
    assert_eq!((stored(&pusher, "bot"), stored(&pusher, "mine")), (0, 0));

    // Nothing new: no call, not even the list.
    assert_eq!(pusher.round().await, Outcome::Off);
    assert!(calls(&pusher).is_empty());
    // A new event goes at the next round, alone.
    pusher.log.threads.lock().expect("threads")[0]
        .1
        .push(json!({ "kind": "assistant", "text": "more" }).to_string());
    assert_eq!(pusher.round().await, Outcome::Off);
    assert_eq!(calls(&pusher), ["append bot 1"]);
    // Gateway is asked again after the recheck.
    tokio::time::advance(RECHECK).await;
    assert_eq!(pusher.round().await, Outcome::Off);
    assert_eq!(calls(&pusher), ["list"]);
}

/// The organization turns its history on while markers go: the next round reads Gateway's numbers and sends every
/// session's whole history, with its content.
#[tokio::test]
async fn history_turned_on_while_markers_go_sends_the_whole_history() {
    let fake = Fake::default();
    *fake.off.lock().expect("off") = true;
    let mut pusher = Pusher::new(two_sessions(), fake);
    assert_eq!(pusher.round().await, Outcome::Off);
    *pusher.remote.off.lock().expect("off") = false;
    pusher.log.threads.lock().expect("threads")[0]
        .1
        .push(json!({ "kind": "assistant", "text": "more" }).to_string());
    calls(&pusher);
    // Gateway keeps history again and has nothing before the marker batch.
    assert_eq!(pusher.round().await, Outcome::Resync);
    assert_eq!(calls(&pusher), ["append bot 1"]);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["list", "append bot 6", "append mine 5"]);
    assert_eq!((stored(&pusher, "bot"), stored(&pusher, "mine")), (6, 5));
    let first = pusher.remote.stored.lock().expect("stored")["bot"][0].clone();
    assert!(
        first["body"].as_str().expect("body").contains("secret words"),
        "the content now"
    );
}

/// A restart forgets what Gateway took: the markers go again from the start, and Gateway's cursor ignores them.
#[tokio::test]
async fn a_restart_sends_the_markers_again_from_the_start() {
    let fake = Fake::default();
    *fake.off.lock().expect("off") = true;
    let mut pusher = Pusher::new(two_sessions(), fake);
    assert_eq!(pusher.round().await, Outcome::Off);
    assert_eq!(calls(&pusher), ["list", "append bot 5"]);
    assert_eq!(pusher.round().await, Outcome::Off);
    let mut again = Pusher::new(two_sessions(), pusher.remote);
    assert_eq!(again.round().await, Outcome::Off);
    assert_eq!(calls(&again), ["list", "append bot 5"]);
}

/// Gateway stored a new thread's first batch and its answer was lost: no mark names the thread. Deleting it on the
/// machine still deletes that history, once.
#[tokio::test]
async fn a_thread_deleted_before_its_first_answer_leaves_no_history() {
    let fake = Fake::default();
    *fake.lose_answer.lock().expect("lose") = true;
    let mut pusher = Pusher::new(Memory::with(&[("a", 2, false)]), fake);
    assert_eq!(pusher.round().await, Outcome::Failed);
    assert_eq!(stored(&pusher, "a"), 2, "Gateway has the batch");
    pusher.log.threads.lock().expect("threads").clear();
    calls(&pusher);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["delete a"]);
    assert_eq!(stored(&pusher, "a"), 0);
}

/// The organization turned its history off and on again while every thread was idle: Gateway erased what it had. The
/// pusher reads Gateway's numbers again after a while, and sends the history from its start.
#[tokio::test(start_paused = true)]
async fn history_erased_while_the_threads_were_idle_is_sent_again() {
    let mut pusher = Pusher::new(Memory::with(&[("a", 3, false)]), Fake::default());
    assert_eq!(pusher.round().await, Outcome::Done);
    pusher.remote.stored.lock().expect("stored").clear();
    calls(&pusher);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert!(calls(&pusher).is_empty(), "not at each round");
    tokio::time::advance(RECHECK).await;
    assert_eq!(pusher.round().await, Outcome::Done);
    assert_eq!(calls(&pusher), ["list", "append a 3"]);
    assert_eq!(stored(&pusher, "a"), 3);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert!(calls(&pusher).is_empty());
}

/// A thread whose agent this build does not know (a host rolled back, say) is still in the log: its history stays, and
/// none of its events go.
#[tokio::test]
async fn a_thread_of_an_unknown_agent_keeps_its_history() {
    let mut pusher = Pusher::new(Memory::with(&[("a", 2, false)]), Fake::default());
    assert_eq!(pusher.round().await, Outcome::Done);
    pusher.log.unknown.lock().expect("unknown").insert("a".into());
    pusher.log.threads.lock().expect("threads")[0].1.push("{}".into());
    calls(&pusher);
    assert_eq!(pusher.round().await, Outcome::Done);
    assert!(calls(&pusher).is_empty());
    assert_eq!(stored(&pusher, "a"), 2);
}

#[test]
fn large_bodies_go_as_their_size_and_batches_stay_under_the_limit() {
    let redactor = Redactor::default();
    let event = |seq: i64, bytes: usize| EventText {
        seq,
        at: 1,
        body: format!(r#"{{"t":"{}"}}"#, "a".repeat(bytes)),
    };
    let (big, _) = wire(&event(1, 300 * 1024), &redactor);
    assert_eq!(big["body"], Value::Null);
    assert_eq!(big["omittedBytes"], 300 * 1024 + 8);
    // A control character escapes to six bytes: a body under Gateway's cap can still be too large for one call.
    let escaped = EventText {
        seq: 2,
        at: 1,
        body: "\u{1}".repeat(MAX_EVENT_BYTES),
    };
    assert_eq!(wire(&escaped, &redactor).0["omittedBytes"], MAX_EVENT_BYTES);
    let events: Vec<EventText> = (1..=10).map(|seq| event(seq, 200 * 1024)).collect();
    let sent = batch(&events, |_| &redactor);
    assert_eq!(sent.len(), 3);
    assert!(sent.iter().map(|value| value.to_string().len()).sum::<usize>() <= BATCH_BYTES);
    assert_eq!(batch(&events[..1], |_| &redactor).len(), 1);
}

/// A cloud wake rewrites the credentials file with a fresh token, and the upload task lives on: each call reads
/// the file, so the next one carries the fresh token, and that token joins the redaction set.
#[tokio::test]
async fn a_history_call_follows_the_token_the_credentials_file_holds() {
    const OLD: &str = "nx_old_machine_token";
    const FRESH: &str = "nx_fresh_machine_token";
    let folder = tempfile::tempdir().expect("host folder");
    let path = folder.path().join(nexus_credentials::machine_key::CREDENTIALS_FILE);
    let secrets = HistorySecrets::default();
    let (url, heads) = crate::test_http::gateway_heads(2, |_, _| json!({ "enabled": true, "threads": [] })).await;
    let saved = |token: &str| Credentials {
        gateway: "https://gateway.invalid".into(),
        token: token.into(),
        org: Some("acme".into()),
        label: "box".into(),
    };
    saved(OLD).save(&path).expect("credentials");
    let gateway = Gateway {
        client: crate::gateway::TokenClient::new(&url, Some(OLD.into()))
            .following(path.clone())
            .remembering(secrets.clone()),
        machine_id: "machine".into(),
    };
    gateway.marks().await.expect("marks with the first token");
    saved(FRESH).save(&path).expect("credentials");
    gateway.marks().await.expect("marks with the fresh token");

    let auths: Vec<String> = heads
        .await
        .expect("Gateway received the requests")
        .into_iter()
        .map(|(head, _)| crate::test_http::authorization(&head))
        .collect();
    assert_eq!(auths, [format!("Bearer {OLD}"), format!("Bearer {FRESH}")]);
    assert!(secrets.hides(FRESH), "the fresh token is redacted");
}

/// A round reads the credentials file before it builds the batch: a wake's fresh token joins the redaction set
/// first, so the batch that carries it is redacted with it.
#[tokio::test]
async fn a_round_reads_the_credentials_file_before_it_builds_a_batch() {
    const OLD: &str = "nx_old_machine_token";
    const FRESH: &str = "nx_fresh_machine_token";
    let folder = tempfile::tempdir().expect("host folder");
    let path = folder.path().join(nexus_credentials::machine_key::CREDENTIALS_FILE);
    let secrets = HistorySecrets::default();
    let saved = |token: &str| Credentials {
        gateway: "https://gateway.invalid".into(),
        token: token.into(),
        org: Some("acme".into()),
        label: "box".into(),
    };
    saved(OLD).save(&path).expect("credentials");
    let log = Memory::with(&[("a", 1, false)]);
    log.threads.lock().expect("threads")[0].1[0] = json!({ "token": FRESH }).to_string();
    let (url, heads) = crate::test_http::gateway_heads(1, |_, _| json!({ "enabled": true, "lastSeq": 1 })).await;
    let gateway = Gateway {
        client: crate::gateway::TokenClient::new(&url, Some(OLD.into()))
            .following(path.clone())
            .remembering(secrets.clone()),
        machine_id: "machine".into(),
    };
    let mut pusher = Pusher::with_secrets(log, gateway, secrets);
    pusher.marks = Some(HashMap::new());
    saved(FRESH).save(&path).expect("credentials");

    assert_eq!(pusher.round().await, Outcome::Done);

    let [(head, body)] = heads
        .await
        .expect("Gateway received the request")
        .try_into()
        .expect("one request");
    assert_eq!(crate::test_http::authorization(&head), format!("Bearer {FRESH}"));
    let sent = String::from_utf8(body).expect("JSON text");
    assert!(
        !sent.contains(FRESH),
        "the batch is redacted with the fresh token: {sent}"
    );
}

/// A refusal waits the long recheck only while the token stays the same: a wake writes a fresh one, and the next
/// call carries it at once.
#[tokio::test]
async fn a_refusal_waits_only_until_a_fresh_token_is_written() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    const OLD: &str = "nx_old_machine_token";
    const FRESH: &str = "nx_fresh_machine_token";
    let folder = tempfile::tempdir().expect("host folder");
    let path = folder.path().join(nexus_credentials::machine_key::CREDENTIALS_FILE);
    let saved = crate::files::Credentials {
        gateway: "https://gateway.invalid".into(),
        token: OLD.into(),
        org: Some("acme".into()),
        label: "box".into(),
    };
    saved.save(&path).expect("credentials");
    let calls = Arc::new(AtomicUsize::new(0));
    let answered = calls.clone();
    let rewrite = path.clone();
    let (url, heads) = crate::test_http::gateway_replies_heads(2, move |_, _| {
        if answered.fetch_add(1, Ordering::SeqCst) == 0 {
            let fresh = crate::files::Credentials {
                token: FRESH.into(),
                ..saved.clone()
            };
            fresh.save(&rewrite).expect("fresh credentials");
            (
                403,
                json!({ "error": { "message": "refused", "code": "unauthorized" } }),
            )
        } else {
            (200, json!({ "enabled": true, "threads": [] }))
        }
    })
    .await;
    let gateway = Gateway {
        client: crate::gateway::TokenClient::new(&url, Some(OLD.into()))
            .following(path)
            .remembering(HistorySecrets::default()),
        machine_id: "machine".into(),
    };
    let files = Arc::new(AgentFiles::new(folder.path().to_path_buf()));
    let task = nexus_task::spawn(run(Memory::with(&[]), gateway, files, HistorySecrets::default()));
    let seen = tokio::time::timeout(Duration::from_secs(2), heads)
        .await
        .expect("a second call within 2 s, not the 10 minute recheck")
        .expect("Gateway received the requests");
    task.abort();
    let auths: Vec<String> = seen
        .into_iter()
        .map(|(head, _)| crate::test_http::authorization(&head))
        .collect();
    assert_eq!(auths, [format!("Bearer {OLD}"), format!("Bearer {FRESH}")]);
}

#[test]
fn reads_gateways_answers() {
    let list = json!({ "enabled": true, "threads": [{ "threadId": "t_a", "lastSeq": 7 }] });
    assert_eq!(marks_of(&list), Some(HashMap::from([("t_a".to_string(), 7)])));
    assert_eq!(marks_of(&json!({ "enabled": false, "threads": [] })), None);
    assert_eq!(appended_of(&json!({ "enabled": true, "lastSeq": 9 })), Some(9));
    assert_eq!(appended_of(&json!({ "enabled": false, "lastSeq": null })), None);
}
