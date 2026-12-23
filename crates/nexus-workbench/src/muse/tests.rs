use std::path::PathBuf;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;

const TRACK_PROCESSES: &str = r#"
/bin/sleep 30 &
printf '%s %s\n' "$$" "$!" > pids
"#;

struct Fake {
    dir: TempDir,
    program: PathBuf,
}

impl Fake {
    fn new(script: &str) -> Self {
        let dir = tempfile::tempdir().expect("fake Muse directory");
        let program = dir.path().join("muse");
        crate::process::write_fake_script(
            &program,
            &format!(
                "#!/bin/sh\n[ \"$#:$1\" = 1:serve ] || exit 2\n[ -z \"${{META_API_KEY+x}}\" ] || exit 3\n[ \"$MUSE_TEST_SETTING\" = kept ] || exit 4\n[ \"$MUSE_NO_AUTO_UPDATE\" = 1 ] || exit 9\n{script}"
            ),
        );
        Self { dir, program }
    }

    fn env() -> HashMap<String, String> {
        HashMap::from([
            ("META_API_KEY".into(), "test-key".into()),
            ("MUSE_TEST_SETTING".into(), "kept".into()),
        ])
    }

    async fn check(&self) -> Account {
        check_account(&self.program, self.dir.path(), Self::env()).await
    }

    async fn pids(&self) -> (i32, i32) {
        let path = self.dir.path().join("pids");
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if let Ok(contents) = std::fs::read_to_string(&path)
                    && let Some((leader, child)) = contents.trim_end().split_once(' ')
                {
                    return (leader.parse().expect("Muse PID"), child.parse().expect("child PID"));
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("fake Muse did not start")
    }
}

fn initialization() -> Value {
    json!({
        "serverInfo": {"version": "1.5.1-R11278.1"},
        "experimentalApi": true,
        "schema": {"version": 1, "compatibilityEpoch": 2, "fingerprint": "different"},
    })
}

fn script(init: Value, account: Value, usage: Option<Result<Value, i64>>) -> String {
    let init = json!({"jsonrpc": "2.0", "id": 1, "result": init});
    let rest = if let Some(usage) = usage {
        let usage = match usage {
            Ok(result) => json!({"jsonrpc": "2.0", "id": 3, "result": result}),
            Err(code) => json!({"jsonrpc": "2.0", "id": 3, "error": {"code": code, "message": "Usage unavailable"}}),
        };
        format!("expect usage/refresh\nprintf '%s\\n' '{usage}'")
    } else {
        "".into()
    };
    format!(
        r#"
expect() {{
    IFS= read -r line || exit 5
    case "$line" in *'"method":"'"$1"'"'*) ;; *) exit 6 ;; esac
}}
expect initialize
case "$line" in *'"name":"nexus"'*'"experimentalApi":true'*) ;; *) exit 7 ;; esac
printf '%s\n' '{{"jsonrpc":"2.0","id":99,"result":null}}' '{{"jsonrpc":"2.0","method":"future/notification"}}' '{init}'
expect initialized
case "$line" in *'"id":'*) exit 8 ;; esac
expect account/read
printf '%s\n' '{account}'
{rest}
wait
"#,
    )
}

fn answer(state: &str, required: bool) -> Value {
    json!({"jsonrpc": "2.0", "id": 2, "result": {"state": state, "credentialRequired": required}})
}

fn not_checked(account: Account, text: &str) {
    assert!(
        matches!(account, Account::NotChecked(ref reason) if reason.contains(text)),
        "{account:?}"
    );
}

#[tokio::test]
async fn checks_the_credential_and_subscription_on_one_connection() {
    let active = json!({"subscriptionActive": true, "tierName": "Muse Code Everyday Usage"});
    for (state, required, usage, expected) in [
        (
            "accountLogin",
            true,
            Some(Ok(active.clone())),
            Account::Subscription {
                tier_name: "Muse Code Everyday Usage".into(),
            },
        ),
        (
            "accountLogin",
            true,
            Some(Ok(json!({"subscriptionActive": false}))),
            Account::NoActivePlan,
        ),
        ("apiKey", true, None, Account::ApiKey(ApiKey::Saved)),
        ("envKey", true, None, Account::ApiKey(ApiKey::Environment)),
        ("loggedOut", false, None, Account::CloudProvider),
        ("accountLogin", false, Some(Ok(active)), Account::CloudProvider),
        ("loggedOut", true, None, Account::SignedOut),
    ] {
        let fake = Fake::new(&script(initialization(), answer(state, required), usage));
        assert_eq!(fake.check().await, expected);
    }
}

#[tokio::test]
async fn accepts_additive_updates_and_an_absent_epoch() {
    let mut newer = initialization();
    newer["serverInfo"]["version"] = json!("1.6.0-R20000.1");
    newer["schema"]["fingerprint"] = json!("new-fingerprint");
    newer["futureField"] = json!(true);
    let mut no_epoch = initialization();
    no_epoch["schema"]
        .as_object_mut()
        .expect("schema object")
        .remove("compatibilityEpoch");
    let mut null_epoch = initialization();
    null_epoch["schema"]["compatibilityEpoch"] = Value::Null;
    for info in [newer, no_epoch, null_epoch] {
        let fake = Fake::new(&script(info, answer("loggedOut", true), None));
        assert_eq!(fake.check().await, Account::SignedOut);
    }
}

#[tokio::test]
async fn checks_the_account_without_an_experimental_api_echo() {
    let mut info = initialization();
    info.as_object_mut()
        .expect("initialize result")
        .remove("experimentalApi");
    let fake = Fake::new(&script(info, answer("loggedOut", true), None));
    assert_eq!(fake.check().await, Account::SignedOut);
}

#[tokio::test]
async fn refuses_old_or_unreadable_versions_and_incompatible_protocols() {
    for (section, field, value, message) in [
        (
            "serverInfo",
            "version",
            json!("1.5.0-R99999.1"),
            "required. Muse Code reported 1.5.0-R99999.1",
        ),
        ("serverInfo", "version", json!("1.5.1.thing"), "serverInfo.version"),
        (
            "schema",
            "version",
            json!(2),
            "schema version must be 1. Muse Code sent 2. Update Nexus.",
        ),
        (
            "schema",
            "compatibilityEpoch",
            json!(3),
            "compatibility epoch must be 2. Muse Code sent 3. Update Nexus.",
        ),
    ] {
        let mut info = initialization();
        info[section][field] = value;
        let fake = Fake::new(&script(info, answer("loggedOut", true), None));
        not_checked(fake.check().await, message);
    }
}

#[tokio::test]
async fn a_missing_or_unknown_account_answer_is_inconclusive() {
    for (account, usage, field) in [
        (answer("futureState", false), None, "state"),
        (
            json!({"jsonrpc": "2.0", "id": 2, "result": {"state": "loggedOut"}}),
            None,
            "credentialRequired",
        ),
        (
            json!({"jsonrpc": "2.0", "id": 2, "error": {"code": -32601, "message": "Method not found"}}),
            None,
            "does not support the account/read method",
        ),
        (answer("accountLogin", true), Some(Ok(json!({}))), "subscriptionActive"),
        (
            answer("accountLogin", true),
            Some(Ok(json!({"subscriptionActive": true}))),
            "tierName",
        ),
        (
            answer("accountLogin", true),
            Some(Err(-32080)),
            "-32080 for usage/refresh",
        ),
    ] {
        let fake = Fake::new(&script(initialization(), account, usage));
        not_checked(fake.check().await, field);
    }
}

#[tokio::test]
async fn malformed_line_and_early_exit_have_distinct_errors() {
    let broken = Fake::new(&format!(
        "{TRACK_PROCESSES}\nIFS= read -r line\nprintf '%s\\n' 'not a JSON frame'\nwait"
    ));
    not_checked(broken.check().await, "malformed MSP message");
    assert_stopped(&broken).await;
    let exits = Fake::new("exit 5");
    // If the process exits before the first write, the error is a broken pipe instead of EOF.
    assert!(matches!(exits.check().await, Account::NotChecked(reason) if !reason.contains("timed out")));
}

async fn assert_stopped(fake: &Fake) {
    use nix::sys::signal::kill;
    use nix::unistd::Pid;

    let (leader, child) = fake.pids().await;
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            let leader_reaped = kill(Pid::from_raw(leader), None) == Err(nix::errno::Errno::ESRCH);
            let output = crate::process::command("ps")
                .args(["-o", "stat=", "-p", &child.to_string()])
                .output()
                .expect("check child state with ps");
            // The descendant may be a zombie until its new parent reaps it.
            if leader_reaped
                && (!output.status.success() || String::from_utf8_lossy(&output.stdout).trim().starts_with('Z'))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("Muse did not exit and reap its leader");
}

#[tokio::test]
async fn success_reaps_the_leader_and_ends_its_children() {
    let negotiation = script(initialization(), answer("loggedOut", true), None);
    let fake = Fake::new(&format!("{TRACK_PROCESSES}\n{negotiation}"));
    assert_eq!(fake.check().await, Account::SignedOut);
    assert_stopped(&fake).await;
}

#[tokio::test]
async fn deadline_and_drop_end_the_process_tree() {
    let fake = Fake::new(&format!("{TRACK_PROCESSES}\nwait"));
    let deadline = Duration::from_secs(3);
    let answer = check_within(&fake.program, fake.dir.path(), Fake::env(), deadline).await;
    not_checked(answer, "timed out");
    assert_stopped(&fake).await;

    let fake = Fake::new(&format!("{TRACK_PROCESSES}\nwait"));
    let program = fake.program.clone();
    let dir = fake.dir.path().to_owned();
    let check = nexus_task::spawn(async move { check_account(&program, &dir, Fake::env()).await });
    fake.pids().await;
    check.abort();
    assert!(check.await.expect_err("probe task was cancelled").is_cancelled());
    assert_stopped(&fake).await;
}

#[tokio::test]
async fn frames_a_command_and_reads_a_server_request() {
    let incoming = br#"{"jsonrpc":"2.0","id":"server-id","method":"approval/request","params":{"turnId":"turn"}}
"#;
    let mut output = Vec::new();
    let mut wire = Connection::new(incoming.as_slice(), &mut output);
    let id = wire
        .command(
            "turn/start",
            serde_json::Map::from_iter([("sessionId".into(), json!("session"))]),
        )
        .await
        .expect("write MSP command");
    assert!(
        matches!(wire.receive().await.expect("read MSP request"), Message::Request { id: Id::Text(id), method, params }
        if id == "server-id" && method == "approval/request" && params["turnId"] == "turn")
    );
    assert_eq!(output.last(), Some(&b'\n'));
    let sent: Value = serde_json::from_slice(&output).expect("decode MSP command");
    assert_eq!(
        serde_json::from_value::<Id>(sent["id"].clone()).expect("command request ID"),
        id
    );
    assert_eq!(sent["method"], "turn/start");
    assert_eq!(sent["params"]["sessionId"], "session");
    let command_id = sent["params"]["commandId"].as_str().expect("command ID");
    let command_id = uuid::Uuid::parse_str(command_id).expect("command ID UUID");
    assert_eq!(command_id.get_version_num(), 7);
}
