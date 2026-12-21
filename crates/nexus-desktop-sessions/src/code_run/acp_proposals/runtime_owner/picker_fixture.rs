//! A personal Desktop runner and approved stdio peer for the headless picker test.

use futures::channel::mpsc::UnboundedReceiver;
use nexus_desktop_gateway::{Gateway, account::AccountGateway, backend::ExecutionAuthority};
use nexus_workbench::acp_profile::{LocalProfile, Profile};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64};

use super::*;
use crate::code_run::{CodeEvent, CodeRunner, runtime, test_loops};

pub struct PickerFixture {
    pub runner: CodeRunner,
    pub events: UnboundedReceiver<CodeEvent>,
    pub project: String,
    pub profile: ProfileId,
}

impl PickerFixture {
    pub const SCOPE: &str = "https://gateway.invalid|picker";

    pub async fn new(data: &Path) -> Self {
        let gateway = "https://gateway.invalid";
        nexus_workbench::local_acp::install_launch_setup(|| Ok(()), || None);
        std::fs::create_dir_all(crate::paths::test_root().join("home")).unwrap();
        let (runner, events) = CodeRunner::start_in_with_acp(
            data.to_owned(),
            gateway,
            Self::SCOPE,
            test_loops(data),
            |data, _, composer| {
                let mut adapter = Adapter::new(data.to_owned(), composer);
                adapter.runtime_owner.test_policy = Some(AtomicBool::new(true));
                Some(Arc::new(adapter))
            },
        )
        .unwrap()
        .unwrap();
        let wb = runner.api.workbench();
        let adapter = runner.host.acp_proposals.as_ref().unwrap();
        let binding = AccountBinding {
            scope: Self::SCOPE.into(),
            user: local_acp::person_id("picker-test-person"),
            organization: "picker-test-org".into(),
            composer_account: AccountGateway::fixture(Arc::new(Gateway::for_view_test_at(runtime(), gateway))),
            execution: ExecutionAuthority::from_read(Arc::new(AtomicU64::new(1)), 1),
            installation: None,
        };
        let epoch = adapter.set_account(Some(binding), || {}).unwrap();
        adapter.clone().transition(wb.clone(), epoch).await.unwrap();
        let project = wb.add_project(data).unwrap().id;
        let profile = ProfileId::generate();
        adapter
            .use_profiles(
                &runner.runtime,
                |_, _| BTreeMap::new(),
                move |_, _, owner, profiles| {
                    let executable = Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../nexus-workbench/tests/fixtures/acp/fresh")
                        .canonicalize()
                        .unwrap();
                    for (id, name, approve, env) in [
                        (profile, "Fixture Peer", true, BTreeMap::new()),
                        (
                            ProfileId::generate(),
                            "Needs Environment",
                            true,
                            BTreeMap::from([("ACP_SAMPLE".into(), "value".into())]),
                        ),
                        (ProfileId::generate(), "Unapproved Peer", false, BTreeMap::new()),
                    ] {
                        let declaration = Profile::parse(
                            &json!({
                                "version": 1, "name": name, "protocol": "acp", "command": executable,
                                "args": [], "env": env.keys().collect::<Vec<_>>(),
                            })
                            .to_string(),
                        )?;
                        profiles.insert(id, owner, LocalProfile::new(declaration, env)?)?;
                        if approve {
                            let review = profiles.review(id, owner)?;
                            profiles.approve(id, owner, review)?;
                        }
                    }
                    Ok(())
                },
            )
            .await
            .unwrap();
        adapter.check_sidebar_admission(runner.keep_running.as_ref());
        Self {
            runner,
            events,
            project,
            profile,
        }
    }

    pub async fn revoke(runner: &CodeRunner, profile: ProfileId) {
        let adapter = runner.host.acp_proposals.as_ref().unwrap();
        adapter
            .use_profiles(
                &runner.runtime,
                |_, _| BTreeMap::new(),
                move |_, _, owner, profiles| {
                    profiles.revoke(profile, owner)?;
                    Ok(())
                },
            )
            .await
            .unwrap();
    }
}
