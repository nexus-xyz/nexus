use super::*;
use core::prelude::v1::test;
use futures::channel::oneshot;
use nexus_workbench::claude_trust::ClaudeTrust;
use serde_json::Value;
use std::sync::{Arc, Mutex};

use crate::workspace::runs::Source;

type Log = Arc<Mutex<Vec<(&'static str, Value)>>>;

/// A copy whose read answers `read` (an error such as a sleeping machine's `Asleep`) and whose write saves what it is
/// sent. Every call goes to `log`.
fn copy(read: Result<Option<bool>, &'static str>, log: &Log) -> Runs {
    let log = log.clone();
    Runs::deferred_source(
        Source::Local {
            data: "fixture-store".into(),
            scope: "fixture-org".into(),
        },
        Arc::new(move |name, args| {
            let (reply, receive) = oneshot::channel();
            log.lock().unwrap().push((name, args.clone()));
            let trusted = match name {
                SET => Ok(args["trusted"].as_bool()),
                _ => read.map_err(str::to_string),
            };
            let answer = trusted.map(|trusted| {
                json!(ClaudeTrust {
                    trusted,
                    ..Default::default()
                })
            });
            reply.send(answer).ok();
            receive
        }),
    )
}

fn run(
    cloud: Result<Option<bool>, &'static str>,
    here: Result<Option<bool>, &'static str>,
) -> (Carried, Vec<&'static str>) {
    let log = Log::default();
    let carried = futures::executor::block_on(carry(
        ("cloud".into(), copy(cloud, &log)),
        vec![("here".into(), copy(here, &log))],
    ));
    let calls = log.lock().unwrap().iter().map(|(name, _)| *name).collect();
    (carried, calls)
}

fn project(id: &str, machine: Option<&str>) -> CodeProject {
    CodeProject {
        id: id.into(),
        name: id.into(),
        branch: None,
        pinned: false,
        remotes: Vec::new(),
        sessions: Vec::new(),
        machine: machine.map(str::to_string),
        added_at: 0,
        empty_workspace: false,
    }
}

#[test]
fn an_unanswered_cloud_copy_takes_the_trust_given_here() {
    let log = Log::default();
    let carried = futures::executor::block_on(carry(
        ("cloud".into(), copy(Ok(None), &log)),
        vec![("here".into(), copy(Ok(Some(true)), &log))],
    ));
    assert_eq!(carried, Carried::Settled);
    let calls = log.lock().unwrap().clone();
    assert_eq!(
        calls,
        [
            (READ, json!({ "projectId": "cloud" })),
            (READ, json!({ "projectId": "here" })),
            (SET, json!({ "projectId": "cloud", "trusted": true })),
        ]
    );
}

#[test]
fn a_sleeping_machine_is_only_read_and_checked_again_later() {
    assert_eq!(run(Err("Asleep"), Ok(Some(true))), (Carried::Again, vec![READ]));
}

#[test]
fn an_answer_on_the_cloud_copy_is_never_changed() {
    for answered in [Some(false), Some(true)] {
        assert_eq!(run(Ok(answered), Ok(Some(true))), (Carried::Settled, vec![READ]));
    }
}

#[test]
fn dont_trust_or_no_answer_here_is_not_carried() {
    for here in [None, Some(false)] {
        assert_eq!(run(Ok(None), Ok(here)), (Carried::Settled, vec![READ, READ]));
    }
    // A folder here that did not answer: nothing is known, so the next listing checks again.
    assert_eq!(run(Ok(None), Err("Timed out.")), (Carried::Again, vec![READ, READ]));
}

#[test]
fn mixed_folders_here_carry_only_trust_without_a_refusal() {
    assert!(carries(&[Some(true), None], None));
    assert!(!carries(&[Some(true), Some(false)], None));
}

#[test]
fn only_a_machine_started_for_the_project_pairs_with_its_folders_here() {
    let mut groups = Groups::default();
    groups.set_gateway_link("f-web", "web");
    groups.set_gateway_link("f-pay", "pay");
    groups.set_gateway_machine("cm_web", "web");
    groups.set_gateway_machine("cm_docs", "docs");
    let projects = [
        project("f-web", None),
        project("f-pay", None),
        project("web-copy", Some("cm_web")),
        // A machine nobody started for a project here, and one whose project has no folder here.
        project("other", Some("cm_other")),
        project("docs-copy", Some("cm_docs")),
    ];
    assert_eq!(
        cloud_copies(&groups, &projects),
        [CloudCopy {
            cloud: "web-copy".into(),
            here: vec!["f-web".into()],
        }]
    );
}
