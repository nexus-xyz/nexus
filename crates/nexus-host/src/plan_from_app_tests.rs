use nexus_client::e2e::seal_plan_login;

use super::*;

fn token() -> String {
    format!("sk-ant-oat01-{}", "fixture-".repeat(5))
}

fn machine(cloud: Value) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("cloud.json"), cloud.to_string()).expect("cloud.json");
    dir
}

fn sealed(app: &FromApp, dir: &Path, machine: &str, text: &str) -> Value {
    let key = app.key(dir).expect("a key");
    let key = URL_SAFE_NO_PAD
        .decode(key["key"].as_str().expect("key"))
        .expect("base64url");
    let key: [u8; 32] = key.try_into().expect("32 bytes");
    let sealed = seal_plan_login(machine, &key, text.as_bytes()).expect("sealed");
    json!({ "sealed": URL_SAFE_NO_PAD.encode(sealed) })
}

#[tokio::test]
async fn a_waiting_start_gets_the_login_that_the_app_gives() {
    let dir = machine(json!({ "machineId": "cm_1", "planLogin": true }));
    let app = FromApp::default();
    assert_eq!(app.key(dir.path()).expect("a key")["wanted"], true);
    assert_eq!(app.wait(Duration::from_millis(20)).await.expect_err("none yet"), NO_APP);

    let given = sealed(&app, dir.path(), "cm_1", &token());
    assert!(!given.to_string().contains("sk-ant"));
    let (got, taken) = tokio::join!(app.wait(Duration::from_secs(5)), async { app.take(dir.path(), &given) });
    assert_eq!((got.as_deref(), taken), (Ok(&token()), Ok(())));
    assert_eq!(app.key(dir.path()).expect("a key")["wanted"], false);
    assert!(!format!("{app:?}").contains("fixture"));
    assert!(
        std::fs::read_dir(dir.path()).expect("a folder").count() == 1,
        "it writes no file"
    );

    // An older token's refusal takes nothing away.
    app.forget(&version("another"));
    assert!(app.wait(Duration::ZERO).await.is_ok());
    app.forget(&version(&token()));
    assert_eq!(app.key(dir.path()).expect("a key")["wanted"], true);
}

/// One key opens one login, and a second login does not take the place of the first.
#[tokio::test]
async fn a_sealed_login_works_once() {
    let dir = machine(json!({ "machineId": "cm_1", "planLogin": true }));
    let app = FromApp::default();
    let first = sealed(&app, dir.path(), "cm_1", &token());
    app.take(dir.path(), &first).expect("taken");
    let other = format!("sk-ant-oat01-{}", "another-".repeat(5));
    let second = sealed(&app, dir.path(), "cm_1", &other);
    assert_eq!(app.take(dir.path(), &second), Ok(()));
    assert_eq!(app.wait(Duration::ZERO).await.as_deref(), Ok(&token()));

    app.gone();
    for kept in [&first, &second] {
        app.take(dir.path(), kept).expect_err("it was for a key that is gone");
        assert!(app.wait(Duration::ZERO).await.is_err());
    }
    let again = sealed(&app, dir.path(), "cm_1", &token());
    app.take(dir.path(), &again).expect("taken");
    assert!(app.wait(Duration::ZERO).await.is_ok());
}

/// `null` is no mark, and does not make the file unreadable.
#[test]
fn a_mark_that_is_null_is_no_mark() {
    let dir = machine(json!({ "machineId": "cm_1", "planLogin": null, "planLoginSession": null }));
    assert!(!is_marked(dir.path()));
    assert!(CloudFile::load(&dir.path().join("cloud.json")).is_some());
}

/// A login for another machine, for another run of the host, or that is no plan's: nothing is kept, and no error says what
/// came.
#[tokio::test]
async fn what_is_not_for_this_machine_is_refused() {
    let dir = machine(json!({ "machineId": "cm_1", "planLogin": true }));
    let app = FromApp::default();
    let before = FromApp::default();
    for wrong in [
        sealed(&app, dir.path(), "cm_2", &token()),
        sealed(&before, dir.path(), "cm_1", &token()),
        sealed(&app, dir.path(), "cm_1", "sk-ant-api03-fixture-fixture-fixture"),
        sealed(&app, dir.path(), "cm_1", &format!("{}\nOTHER=1", token())),
        json!({ "sealed": token() }),
        json!({}),
    ] {
        let why = app.take(dir.path(), &wrong).expect_err("refused");
        assert!(!why.contains("fixture"), "{why}");
        assert!(app.wait(Duration::ZERO).await.is_err());
    }
}

/// While plan logins are off Nexus marks no machine: there is no key, and nothing is taken.
#[test]
fn an_unmarked_machine_has_no_key_and_takes_nothing() {
    let on = machine(json!({ "machineId": "cm_1", "planLogin": true }));
    let app = FromApp::default();
    let given = sealed(&app, on.path(), "cm_1", &token());
    let paired = machine(json!({ "machineId": "cm_1", "planLogin": true }));
    std::fs::write(paired.path().join(crate::files::PAIRED), "").expect("paired");
    let unmarked = machine(json!({ "machineId": "cm_1" }));
    for dir in [&unmarked, &paired, &tempfile::tempdir().expect("a folder")] {
        assert_eq!(app.key(dir.path()), Err(NOT_HERE.into()));
        assert_eq!(app.take(dir.path(), &given), Err(NOT_HERE.into()));
        assert!(!is_marked(dir.path()));
    }
}
