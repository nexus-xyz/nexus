//! On this app's own workbench, and on an engine without these operations.

use nexus_workbench::reply_stream::ReplyStreaming;
use serde_json::json;

use super::super::draft_admission::LOCAL_DRAFT_TEST;
use super::super::session_logs::tests::{App, watched};
use super::*;
use crate::machines::tests::until;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_project_changes_and_goes_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("projects-1");
    let logs = app.logs();
    let remove = |id: &str| json!({ "projectId": id });
    assert!(
        logs.update_project(update("p".into(), |_| {})).await.is_none(),
        "no engine yet"
    );
    assert_eq!(logs.project_call("wb_project_remove", &remove("p")).await, None);

    app.serves(ReplyStreaming::Word);
    until("the engine", || logs.client().is_some()).await;
    // The session works in the app's own folder.
    let folder = app.folder().join("website");
    std::fs::create_dir(&folder).expect("a folder");
    let added = app.api().project_add(folder.to_string_lossy().into_owned(), true).await;
    let id = added.expect("a project").id;

    let change = async |fill: &dyn Fn(&mut UpdateProjectArgs)| {
        let done = logs.update_project(update(id.clone(), fill)).await;
        done.expect("the engine did it")
    };
    let named = change(&|args| args.name = Some(" Web app ".into()))
        .await
        .expect("renamed");
    assert_eq!((named.project.name.as_str(), named.pinned), ("Web app", false));
    let pinned = change(&|args| (args.pinned, args.archived) = (Some(true), None))
        .await
        .expect("pinned");
    assert!(pinned.pinned && !pinned.archived);
    let setup = change(&|args| args.setup = Some("npm ci\n".into()))
        .await
        .expect("saved");
    assert_eq!(setup.setup.as_deref(), Some("npm ci"));
    assert_eq!(app.api().project_setup(id.clone()).await, Ok(Some("npm ci".into())));
    let blank = change(&|args| args.setup = Some(String::new()))
        .await
        .expect("taken away");
    assert_eq!(
        (blank.setup, blank.pinned, blank.project.name.as_str()),
        (None, true, "Web app")
    );
    // The words of the older way.
    let refused = change(&|args| args.name = Some(" ".into())).await.expect_err("refused");
    assert_eq!(app.api().project_rename(id.clone(), " ".into()).await, Err(refused));

    assert_eq!(
        logs.project_call("wb_project_add", &remove(&id)).await,
        None,
        "not this call"
    );
    assert_eq!(
        logs.project_call("wb_project_remove", &remove(&id)).await,
        Some(Ok(Value::Null))
    );
    let gone = logs.project_call("wb_project_remove", &remove(&id)).await;
    assert!(matches!(gone, Some(Err(_))), "{gone:?}");
    assert!(folder.is_dir(), "the folder stays");
}

/// The person picked the folder, so its settings are trusted, as in the older way.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picked_folder_becomes_a_project_over_the_protocol() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("projects-3");
    app.serves(ReplyStreaming::Word);
    let logs = app.logs();
    until("the engine", || logs.client().is_some()).await;
    let folder = |name: &str| {
        let folder = app.folder().join(name);
        std::fs::create_dir(&folder).expect("a folder");
        folder.to_string_lossy().into_owned()
    };

    let id = logs
        .add_project(&folder("picked"), &|| true)
        .await
        .expect("the engine did it");
    let id = id.expect("a project");
    let trust = app.api().workbench().claude_trust(&id).expect("an answer");
    assert_eq!(trust.trusted, Some(true));
    let again = logs
        .add_project(&app.folder().join("picked").to_string_lossy(), &|| true)
        .await;
    assert_eq!(again, Some(Ok(id)));

    let none = app.folder().join("none").to_string_lossy().into_owned();
    let refused = logs
        .add_project(&none, &|| true)
        .await
        .expect("an answer")
        .expect_err("no folder");
    assert_eq!(app.api().project_add(none, true).await.map(drop), Err(refused));

    for path in [
        app.folder().to_string_lossy().as_ref(),
        "~",
        "picked",
        "/no/such/folder",
    ] {
        let listed = logs.folders(path).await.expect("the engine did it");
        assert_eq!(listed, app.api().dirs(path.into()).await, "{path}");
    }

    // The older way says why: this is no full path, and here the person went to another workspace.
    assert_eq!(logs.add_project("picked", &|| true).await, None);
    let late = folder("late");
    assert_eq!(logs.add_project(&late, &|| false).await, None);
    let projects = app.api().workbench().projects().expect("the projects");
    assert!(projects.iter().all(|project| project.path != late), "nothing was added");
}

/// An engine from before this feature: nothing is sent to it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_older_engine_leaves_it_to_the_older_way() {
    let _serial = LOCAL_DRAFT_TEST.lock().await;
    let app = App::new("projects-2");
    let mut connections = app.is_served();
    app.opens();
    let _side = watched(&mut connections, "projects-2", 2).await;
    let logs = app.logs();
    until("the engine", || logs.client().is_some()).await;
    assert!(
        logs.update_project(update("p".into(), |args| args.pinned = Some(true)))
            .await
            .is_none()
    );
    assert_eq!(
        logs.project_call("wb_project_remove", &json!({ "projectId": "p" }))
            .await,
        None
    );
    assert_eq!(logs.folders("~").await, None);
}
