//! The set-up on a server (`project_clone_server.rs`) against a stand-in host: the folder it picks in the server's
//! home, the clones it makes there and the server projects it leaves behind, the setup the host runs or skips, and the
//! dialog going from Start to Ready on the server.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::FutureExt as _;
use gpui_kit::{AppContext as _, TestAppContext};
use serde_json::{Value, json};

use super::super::project_clone_here::{CloneHereDialog, CloneHereEvent, Phase};
use super::super::project_clone_here_setup::SetupStep;
use super::{OnServer, ServerCall, server_cloner, server_folder, server_setup, shown_on};

/// A server's host, as far as a set-up asks it: its folders (by path, the folders in each), the calls it got, the
/// repositories that fail to clone, and what its setup answers.
#[derive(Default)]
struct Host {
    folders: BTreeMap<String, Vec<String>>,
    calls: Vec<(String, Value)>,
    failing: Vec<String>,
    setup: Option<Result<Value, String>>,
}

const HOME: &str = "/home/me";

fn host(folders: &[(&str, &[&str])]) -> Arc<Mutex<Host>> {
    let mut host = Host::default();
    host.folders.insert(HOME.into(), Vec::new());
    for (path, entries) in folders {
        host.folders
            .insert(path.to_string(), entries.iter().map(|e| e.to_string()).collect());
    }
    Arc::new(Mutex::new(host))
}

fn call(host: Arc<Mutex<Host>>) -> ServerCall {
    Arc::new(move |name, args| {
        let mut host = host.lock().unwrap();
        host.calls.push((name.to_string(), args.clone()));
        let answer = match name {
            "wb_dirs" => {
                let path = args["path"].as_str().unwrap().replace('~', HOME);
                match host.folders.get(&path) {
                    Some(dirs) => Ok(json!({
                        "path": path,
                        "dirs": dirs.iter().map(|name| json!({ "name": name })).collect::<Vec<_>>(),
                    })),
                    None => Err(format!("No folder at {path}.")),
                }
            }
            "wb_project_clone" => {
                let source = args["source"].as_str().unwrap().to_string();
                let parent = args["parent"].as_str().unwrap().to_string();
                let name = source.rsplit('/').next().unwrap().to_string();
                if let Some(at) = host.failing.iter().position(|failing| *failing == source) {
                    host.failing.remove(at);
                    Err("Repository not found".to_string())
                } else {
                    host.folders.entry(parent.clone()).or_default().push(name.clone());
                    host.folders.insert(format!("{parent}/{name}"), Vec::new());
                    Ok(json!({ "id": format!("p_{name}") }))
                }
            }
            "wb_project_clone_progress" => Ok(json!({ "stage": "Receiving objects", "percent": 50 })),
            "wb_project_remove" | "wb_project_add" => Ok(json!({ "id": "p_folder" })),
            "wb_folder_setup_run" => host.setup.clone().unwrap_or(Ok(Value::Null)),
            other => Err(format!("{other} is not offered here")),
        };
        async move { answer }.boxed()
    })
}

fn called(host: &Arc<Mutex<Host>>, name: &str) -> Vec<Value> {
    host.lock()
        .unwrap()
        .calls
        .iter()
        .filter(|(called, _)| called == name)
        .map(|(_, args)| args.clone())
        .collect()
}

fn dirs() -> Vec<String> {
    vec!["web".into(), "api".into()]
}

#[test]
fn the_folder_is_the_project_s_name_in_the_server_s_home_or_a_free_sibling() {
    let empty = host(&[]);
    let (home, folder) = server_folder(&call(empty), "Nexus Lab", &dirs()).unwrap();
    assert_eq!(
        (home, folder),
        (PathBuf::from(HOME), PathBuf::from("/home/me/Nexus Lab"))
    );

    let taken = host(&[("/home/me/Nexus Lab", &["notes"]), ("/home/me/Nexus Lab-2", &["web"])]);
    let (_, folder) = server_folder(&call(taken), "Nexus Lab", &dirs()).unwrap();
    assert_eq!(
        folder,
        PathBuf::from("/home/me/Nexus Lab-2"),
        "someone else's folder is skipped; one an earlier set-up left goes on"
    );

    let unreachable: ServerCall = Arc::new(|_, _| async { Err("Can't connect to devbox".to_string()) }.boxed());
    assert!(server_folder(&unreachable, "Nexus Lab", &dirs()).is_err());
}

#[test]
fn the_server_clones_into_the_folder_and_keeps_no_project_of_each_repository() {
    let server = host(&[("/home/me/Lab", &["api"])]);
    let cloner = server_cloner(call(server.clone()));
    let folder = Path::new("/home/me/Lab");
    cloner("acme/web", folder, &|_, _| {}).unwrap();
    let clones = called(&server, "wb_project_clone");
    assert_eq!(clones.len(), 1);
    assert_eq!(
        (clones[0]["source"].as_str(), clones[0]["parent"].as_str()),
        (Some("acme/web"), Some("/home/me/Lab"))
    );
    assert_eq!(
        called(&server, "wb_project_remove"),
        [json!({ "projectId": "p_web" })],
        "the repository is the folder's, not a project of the server's own"
    );

    cloner("acme/api", folder, &|_, _| {}).unwrap();
    assert_eq!(
        called(&server, "wb_project_clone").len(),
        1,
        "a repository already there stays"
    );

    server.lock().unwrap().failing.push("acme/docs".into());
    assert_eq!(
        cloner("acme/docs", folder, &|_, _| {}).unwrap_err(),
        "Repository not found"
    );
}

#[test]
fn the_host_runs_the_setup_and_an_older_host_or_nothing_to_run_skips_it() {
    let server = host(&[("/home/me/Lab", &[])]);
    let folder = Path::new("/home/me/Lab");
    assert_eq!(server_setup(&call(server.clone()), false, folder), SetupStep::Skipped);
    assert!(
        called(&server, "wb_folder_setup_run").is_empty(),
        "an older host is not asked"
    );
    assert_eq!(
        server_setup(&call(server.clone()), true, folder),
        SetupStep::Skipped,
        "nothing to run"
    );

    server.lock().unwrap().setup = Some(Ok(
        json!({ "atMs": 1, "status": "failed", "exitCode": 2, "log": "npm ERR!\n" }),
    ));
    let step = server_setup(&call(server.clone()), true, folder);
    assert!(step.failed() && step.log() == Some("npm ERR!\n"), "{step:?}");

    server.lock().unwrap().setup = Some(Err("The server's answer was lost.".into()));
    let step = server_setup(&call(server.clone()), true, folder);
    assert!(
        step.failed(),
        "a lost answer is a failed setup, which never stops the set-up"
    );
}

fn on(call: ServerCall) -> OnServer {
    OnServer {
        id: "m_devbox".into(),
        name: "devbox".into(),
        call,
        runs_setup: true,
        home: None,
    }
}

#[test]
fn the_folder_shows_under_the_server_s_name_from_its_home() {
    let mut server = on(call(host(&[])));
    assert_eq!(
        shown_on(&server, None, "Nexus Lab"),
        "devbox:~/Nexus Lab",
        "before it is found"
    );
    server.home = Some(PathBuf::from(HOME));
    assert_eq!(
        shown_on(&server, Some(Path::new("/home/me/Nexus Lab-2")), "Nexus Lab"),
        "devbox:~/Nexus Lab-2"
    );
    assert_eq!(
        shown_on(&server, Some(Path::new("/srv/lab")), "Nexus Lab"),
        "devbox:/srv/lab"
    );
}

#[gpui_kit::test]
fn on_a_server_it_finds_the_folder_clones_every_repository_there_and_says_ready(cx: &mut TestAppContext) {
    let server = host(&[]);
    server.lock().unwrap().setup = Some(Ok(json!({ "atMs": 1, "status": "done", "exitCode": 0, "log": "" })));
    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = events.clone();
    let place = on(call(server.clone()));
    let dialog = cx.new(move |cx| {
        let repos = vec![
            ("github.com/acme/web".into(), "acme/web".into()),
            ("github.com/acme/api".into(), "acme/api".into()),
        ];
        let dialog = CloneHereDialog::new("lab".into(), "Lab".into(), repos, cx).on_server(place);
        cx.subscribe_self(move |_, event: &CloneHereEvent, _| seen.lock().unwrap().push(event.clone()))
            .detach();
        dialog
    });
    dialog.update(cx, |dialog, cx| {
        assert_eq!(dialog.place_name(), "devbox");
        assert_eq!(dialog.folder, None, "found on the server, not on this computer");
        dialog.start(cx);
        assert_eq!(
            dialog.phase(),
            Phase::Cloning,
            "finding the folder counts as setting up"
        );
    });
    cx.run_until_parked();
    let folder = PathBuf::from("/home/me/Lab");
    assert_eq!(*events.lock().unwrap(), [CloneHereEvent::Ready(folder.clone())]);
    dialog.read_with(cx, |dialog, _| {
        assert_eq!(dialog.phase(), Phase::Done);
        assert_eq!(
            dialog.server.as_ref().and_then(|s| s.home.clone()),
            Some(PathBuf::from(HOME))
        );
        assert!(dialog.progress().0.ends_with(" on devbox"), "{:?}", dialog.progress());
    });
    let clones: Vec<String> = called(&server, "wb_project_clone")
        .iter()
        .map(|args| args["source"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        clones,
        ["acme/web", "acme/api"],
        "every repository, into the one folder"
    );
    assert_eq!(
        called(&server, "wb_folder_setup_run"),
        [json!({ "folder": "/home/me/Lab" })]
    );
}
