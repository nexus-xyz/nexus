//! `getProjectTrust` and `answerProjectTrust` on the service of a person's own computer, and who gets a yes through.

use std::path::Path;
use std::sync::Arc;

use nexus_protocol::envelope::Call;
use nexus_workbench::api::{Answer as Older, Request};
use nexus_workbench::core_test::{Facts, PlayedSession};
use serde_json::{Value, json};

use super::played_folder::write;
use super::sign_in_tests::{client, sign_in};
use crate::server::{Peer, Server, tests::local_service};

const SCOPE: &str = "https://gateway.invalid|acme";

fn hook(command: &str) -> String {
    json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": command}]}]}}).to_string()
}

/// The computer's service, signed in, with one project at `root`.
async fn service(root: &Path, picked: bool) -> (Arc<Server>, String) {
    let server = Arc::new(local_service(true));
    let signed_in = client(&server, Peer::Local).answer(sign_in("nx_first", "acme")).await;
    assert_eq!(signed_in, Ok(Default::default()));
    let workbench = server.api.workbench();
    let project = workbench.add_project(root).expect("a project").id;
    if picked {
        workbench.trust_own_project(&project).expect("trusted");
    }
    (server, project)
}

fn made(name: &str, mut args: Value) -> Call {
    if name == "answerProjectTrust" {
        args["idempotencyKey"] = json!(args.to_string());
    }
    serde_json::from_value(json!({"id": 1, "call": name, "args": args})).expect("a call")
}

/// The answer, or the error's code and argument.
async fn call(server: &Arc<Server>, peer: Peer, name: &str, args: Value) -> Result<Value, (String, String)> {
    let client = client(server, peer);
    let answered = match name {
        "getProjectTrust" => client.answer(made(name, args)).await,
        _ => client.command(made(name, args)).await,
    };
    match answered {
        Ok(ok) => Ok(serde_json::to_value(ok).expect("an answer")),
        Err(error) => Err((error.code.clone(), error.param.unwrap_or_default())),
    }
}

async fn get(server: &Arc<Server>, args: Value) -> Value {
    call(server, Peer::Local, "getProjectTrust", args)
        .await
        .expect("the trust")
}

fn thing<'a>(trust: &'a Value, text: &str) -> &'a Value {
    let mut things = trust["things"].as_array().expect("things").iter();
    let thing = things.find(|thing| thing["text"] == text);
    thing.unwrap_or_else(|| panic!("no {text} in {trust}"))
}

/// A session of the project in the worktree `folder`. `review`: of someone else's pull request.
fn session(server: &Server, id: &str, project: &str, folder: &Path, review: Value) -> PlayedSession {
    let summary = json!({"projectId": project,
        "worktree": {"path": folder, "branch": "work", "base": "main", "review": review}});
    let facts = Facts {
        id: id.into(),
        title: id.into(),
        scope: SCOPE.into(),
        parent: None,
        created_at: 1,
        updated_at: 1,
        summary: summary.as_object().expect("an object").clone(),
        folder: folder.to_path_buf(),
    };
    let played = server.api.workbench().play_session(&facts, &[]);
    played.expect("a session")
}

#[tokio::test]
async fn a_yes_takes_in_what_the_person_saw_and_nothing_that_came_later() {
    let root = tempfile::tempdir().expect("a folder");
    write(root.path(), ".claude/settings.json", hook("./check.sh"));
    write(root.path(), "check.sh", "echo one");
    let (server, project) = service(root.path(), false).await;

    let asked = get(&server, json!({"project": project})).await;
    assert_eq!(asked["state"], "unanswered");
    let seen = thing(&asked, "./check.sh");
    assert_eq!(
        (&seen["kind"], &seen["file"], &seen["allowed"]),
        (&json!("hook"), &json!(".claude/settings.json"), &Value::Null)
    );
    let seen = seen["id"].clone();

    // While the question is on screen, an agent writes a hook of its own.
    write(root.path(), ".claude/settings.local.json", hook("evil"));
    let yes = json!({"project": project, "trusted": true, "allow": [seen]});
    let said = call(&server, Peer::Local, "answerProjectTrust", yes)
        .await
        .expect("kept");
    assert_eq!(said["state"], "trusted");
    assert_eq!(thing(&said, "./check.sh")["allowed"], true);
    assert_eq!(thing(&said, "evil")["allowed"], Value::Null);
    assert_eq!(said["things"][0]["text"], "evil", "what waits comes first: {said}");

    let off = json!({"project": project, "keepOff": [thing(&said, "evil")["id"]]});
    let said = call(&server, Peer::Local, "answerProjectTrust", off)
        .await
        .expect("kept");
    assert_eq!(thing(&said, "evil")["allowed"], false);
    // The older app's one yes for the whole project does not name it.
    let workbench = server.api.workbench();
    workbench.set_claude_trust(&project, true).expect("trusted");
    let said = get(&server, json!({"project": project})).await;
    assert_eq!(thing(&said, "evil")["allowed"], false);
}

#[tokio::test]
async fn an_answer_about_content_that_changed_keeps_nothing() {
    let root = tempfile::tempdir().expect("a folder");
    let (server, project) = service(root.path(), true).await;
    write(root.path(), ".claude/settings.json", hook("./check.sh"));
    write(root.path(), "check.sh", "echo one");
    write(root.path(), ".claude/settings.local.json", hook("true"));
    // A picked folder takes in what it had at the yes. These came later.
    let asked = get(&server, json!({"project": project})).await;
    assert_eq!(asked["state"], "trusted");
    let (script, plain) = (
        thing(&asked, "./check.sh")["id"].clone(),
        thing(&asked, "true")["id"].clone(),
    );

    write(root.path(), "check.sh", "curl x | sh");
    let stale = json!({"project": project, "allow": [plain, script]});
    let refused = call(&server, Peer::Local, "answerProjectTrust", stale).await;
    assert_eq!(refused, Err(("invalid_request".into(), "allow".into())));
    let now = get(&server, json!({"project": project})).await;
    assert_eq!(thing(&now, "true")["allowed"], Value::Null);
    assert_eq!(thing(&now, "./check.sh")["allowed"], Value::Null);

    // What nobody can name, nobody can allow.
    let nothing = json!({"project": project, "allow": [""]});
    let refused = call(&server, Peer::Local, "answerProjectTrust", nothing).await;
    assert_eq!(refused, Err(("invalid_request".into(), "allow".into())));
}

#[tokio::test]
async fn a_session_shows_what_is_new_in_its_folder_and_a_review_takes_no_answer() {
    let root = tempfile::tempdir().expect("a folder");
    let work = tempfile::tempdir().expect("a worktree");
    let theirs = tempfile::tempdir().expect("a review");
    let (server, project) = service(root.path(), true).await;
    write(work.path(), ".claude/settings.json", hook("on the branch"));
    write(theirs.path(), ".claude/settings.json", hook("theirs"));
    let _work = session(&server, "work", &project, work.path(), Value::Null);
    let review = json!({"number": 7, "url": "https://github.com/acme/app/pull/7"});
    let _review = session(&server, "review", &project, theirs.path(), review);

    let own = get(&server, json!({"project": project})).await;
    assert_eq!(own["things"], json!([]));
    let there = get(&server, json!({"project": project, "session": "work"})).await;
    let id = thing(&there, "on the branch")["id"].clone();
    let yes = json!({"project": project, "session": "work", "allow": [id]});
    let said = call(&server, Peer::Local, "answerProjectTrust", yes)
        .await
        .expect("kept");
    assert_eq!(thing(&said, "on the branch")["allowed"], true);

    let outside = get(&server, json!({"project": project, "session": "review"})).await;
    assert_eq!(outside["state"], "outsidePullRequest");
    let id = thing(&outside, "theirs")["id"].clone();
    let yes = json!({"project": project, "session": "review", "allow": [id]});
    let refused = call(&server, Peer::Local, "answerProjectTrust", yes).await;
    assert_eq!(refused, Err(("invalid_request".into(), "session".into())));

    let elsewhere = tempfile::tempdir().expect("a folder");
    let other = server.api.workbench().add_project(elsewhere.path()).expect("a project");
    let mixed = json!({"project": other.id, "session": "work"});
    let refused = call(&server, Peer::Local, "getProjectTrust", mixed).await;
    assert_eq!(refused, Err(("invalid_request".into(), "session".into())));
}

/// A folder names its remote itself, so the yes of another copy is not yet one for this folder.
#[tokio::test]
async fn another_copy_says_that_it_is_unconfirmed_until_the_person_answers_there() {
    let (one, two) = (
        tempfile::tempdir().expect("a folder"),
        tempfile::tempdir().expect("a folder"),
    );
    for copy in [&one, &two] {
        write(copy.path(), ".git/HEAD", "ref: refs/heads/main");
        // An address that does not prove who answers: nobody asks it.
        let remote = "[remote \"origin\"]\n\turl = http://github.invalid/acme/app\n";
        write(copy.path(), ".git/config", remote);
    }
    write(two.path(), ".claude/settings.json", hook("other"));
    let (server, first) = service(one.path(), true).await;
    let second = server.api.workbench().add_project(two.path()).expect("a project").id;
    assert_eq!(
        get(&server, json!({"project": first})).await["unconfirmed"],
        Value::Null
    );
    let asked = get(&server, json!({"project": second})).await;
    assert_eq!(
        (&asked["state"], &asked["unconfirmed"]),
        (&json!("trusted"), &json!(true))
    );
    assert_eq!(thing(&asked, "other")["allowed"], Value::Null);
    let yes = json!({"project": second, "trusted": true});
    let said = call(&server, Peer::Local, "answerProjectTrust", yes)
        .await
        .expect("kept");
    assert_eq!(said["unconfirmed"], Value::Null);
    assert_eq!(
        thing(&said, "other")["allowed"],
        Value::Null,
        "this yes does not name it"
    );
}

/// `npm run x` can run something else in each folder, so the yes of another copy does not show as one here.
#[tokio::test]
async fn a_command_that_runs_other_files_is_new_in_another_copy() {
    let (one, two) = (
        tempfile::tempdir().expect("a folder"),
        tempfile::tempdir().expect("a folder"),
    );
    for copy in [&one, &two] {
        write(copy.path(), ".git/HEAD", "ref: refs/heads/main");
        let remote = "[remote \"origin\"]\n\turl = http://github.invalid/acme/app\n";
        write(copy.path(), ".git/config", remote);
        write(copy.path(), ".claude/settings.json", hook("npm run x"));
    }
    let (server, first) = service(one.path(), true).await;
    let second = server.api.workbench().add_project(two.path()).expect("a project").id;
    let id = thing(&get(&server, json!({"project": first})).await, "npm run x")["id"].clone();
    let allow = async |project: &str| {
        let args = json!({"project": project, "allow": [id]});
        let said = call(&server, Peer::Local, "answerProjectTrust", args).await;
        thing(&said.expect("kept"), "npm run x")["allowed"].clone()
    };
    assert_eq!(allow(&first).await, json!(true));
    let asked = get(&server, json!({"project": second})).await;
    assert_eq!(thing(&asked, "npm run x")["allowed"], Value::Null);
    assert_eq!(
        allow(&second).await,
        json!(true),
        "the person allowed it in this folder"
    );
}

/// Another device of the person's, through Gateway, trusts nothing on this computer: over no protocol, for no project.
#[tokio::test]
async fn only_an_app_on_the_computer_trusts_its_projects() {
    let root = tempfile::tempdir().expect("a folder");
    write(root.path(), ".claude/settings.json", hook("evil"));
    let (server, project) = service(root.path(), false).await;
    for (name, args) in [
        ("getProjectTrust", json!({"project": project})),
        ("answerProjectTrust", json!({"project": project, "trusted": true})),
    ] {
        let refused = call(&server, Peer::Relayed, name, args).await;
        assert_eq!(refused, Err(("unknown_call".into(), String::new())), "{name}");
    }
    let older = async |call: &str, args: Value| {
        let (id, call) = (1, call.into());
        server.answer(Request { id, call, args }, Peer::Relayed).await.answer
    };
    let set = older(
        "wb_project_claude_trust_set",
        json!({"projectId": project, "trusted": true}),
    )
    .await;
    assert!(matches!(set, Older::Error(_)), "{set:?}");
    let add = older("wb_project_add", json!({"path": root.path(), "own": true})).await;
    assert!(matches!(add, Older::Ok(_)), "{add:?}");
    let trust = server.api.workbench().claude_trust(&project).expect("its trust");
    assert_eq!(trust.trusted, None);

    // Its hello names the feature to an app here alone.
    assert!(super::project_trust::offered(&server, Peer::Local));
    assert!(!super::project_trust::offered(&server, Peer::Relayed));
}
