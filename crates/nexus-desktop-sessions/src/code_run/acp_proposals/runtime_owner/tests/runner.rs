use nexus_desktop_gateway::{Account, backend::AccountCredential};
use nexus_workbench::local_acp::{LocalEvent, LocalProcess, StartLocal};

use super::*;

struct RunnerFixture {
    dir: tempfile::TempDir,
    runner: CodeRunner,
    gateway: Arc<Gateway>,
}

impl RunnerFixture {
    async fn new() -> Self {
        nexus_workbench::local_acp::install_launch_setup(|| Ok(()), || None);
        let dir = tempfile::tempdir().expect("fixture directory");
        let data = dir.path().to_path_buf();
        let loops = crate::code_run::test_loops(&data);
        let (runner, _) = CodeRunner::start_in_with_acp(data, GATEWAY, SCOPE, loops, |data, _, composer| {
            Some(Arc::new(Fixture::new_adapter(data, composer)))
        })
        .expect("open the runner")
        .expect("take the store");
        let (gateway, _) = Gateway::for_authenticated_view_test_at(runner.runtime.clone(), GATEWAY, "first-token");
        let fixture = Self {
            dir,
            runner,
            gateway: Arc::new(gateway),
        };
        fixture.bind("account A");
        let adapter = fixture.adapter();
        let epoch = adapter.control.lock().unwrap().epoch;
        timeout(LIMIT, adapter.clone().transition(fixture.wb().clone(), epoch))
            .await
            .expect("wait for admission")
            .expect("activate the account");
        fixture
    }

    fn wb(&self) -> &Workbench {
        self.runner.api.workbench()
    }

    fn adapter(&self) -> &Arc<Adapter> {
        self.runner.host.acp_proposals.as_ref().unwrap()
    }

    fn bind(&self, person: &str) {
        let account = Account::from_json(&serde_json::json!({
            "tenant": {"id": "stable-organization", "slug": "same-organization", "kind": "personal"},
            "user": {"id": person},
        }))
        .unwrap();
        let credential = self.gateway.account_credential().expect("signed in credential");
        let AccountCredential::SignedIn(execution) = credential.clone() else {
            panic!("expected a signed in account")
        };
        let composer = AccountGateway::for_credential(self.gateway.clone(), credential).expect("current account");
        self.runner
            .set_mcp_setup_target(SCOPE, Some((composer.clone(), account.org_name.clone())));
        self.runner
            .set_acp_proposal_account(&account, GATEWAY, Some((execution, composer)));
    }

    async fn start(&self) -> (LocalProcess, Profiles) {
        let owner = self
            .runner
            .host
            .local_acp_owner(|_, owner| owner)
            .expect("current owner");
        let mut profiles = Profiles::open(&local_acp::profile_database().unwrap(), SCOPE, owner, |_, _| {
            BTreeMap::new()
        })
        .expect("open the registry");
        let id = ProfileId::generate();
        profiles.insert(id, owner, profile("Fixture")).expect("insert profile");
        let review = profiles.review(id, owner).expect("read profile");
        profiles.approve(id, owner, review).expect("approve profile");
        let selection = self
            .wb()
            .custom_acp_history()
            .select(SessionIdentity::Acp(id), &mut profiles)
            .expect("select approved profile");
        let mut process = timeout(
            LIMIT,
            self.wb().start_local_acp(
                StartLocal::Fresh {
                    selection,
                    project_id: "fixture",
                    title: "Offline peer",
                },
                &mut profiles,
                self.dir.path(),
            ),
        )
        .await
        .expect("launch deadline")
        .expect("start the peer");
        wait_for_event(&mut process, |event| matches!(event, LocalEvent::Ready { .. })).await;
        (process, profiles)
    }
}

async fn wait_for_event(process: &mut LocalProcess, matches: impl Fn(LocalEvent) -> bool) {
    timeout(LIMIT, async {
        loop {
            if matches(process.events().recv().await.expect("peer event")) {
                break;
            }
        }
    })
    .await
    .expect("peer event deadline");
}

#[tokio::test]
async fn token_refresh_refuses_launch_until_rebind_and_preserves_the_peer() {
    let fixture = RunnerFixture::new().await;
    let (mut process, mut profiles) = fixture.start().await;
    let (_surface, _changes) = fixture.runner.install_acp_proposal_review().expect("install review");
    let adapter = fixture.adapter();
    let before = adapter.authority().expect("review authority before refresh");
    assert!(before.composer_authority.is_some());
    fixture.gateway.test_set_token(Some("second-token".into()));

    assert!(adapter.authority().is_none());
    assert!(fixture.runner.host.local_acp_owner(|_, _| ()).is_err());
    let launch = fixture
        .wb()
        .start_local_acp(
            StartLocal::Resume { id: process.id() },
            &mut profiles,
            fixture.dir.path(),
        )
        .await;
    assert!(matches!(launch, Err(error) if error == LOCAL_ONLY));

    fixture.bind("account A");
    let after = adapter.authority().expect("rebind restores review authority");
    assert!(after.same_epoch(&before));
    assert!(after.composer_authority.is_some());
    assert_ne!(after.composer_authority, before.composer_authority);
    fixture
        .runner
        .host
        .local_acp_owner(|_, _| ())
        .expect("rebind restores admission");
    process
        .prompt("ignore-cancel".into())
        .expect("send another turn to the existing peer");
    wait_for_event(
        &mut process,
        |event| matches!(event, LocalEvent::Delta { text, .. } if text == "First "),
    )
    .await;
    timeout(LIMIT, process.stop())
        .await
        .expect("stop deadline")
        .expect("stop the fixture peer");
}

#[tokio::test]
async fn signed_out_stops_the_peer() {
    let fixture = RunnerFixture::new().await;
    let (process, _) = fixture.start().await;
    fixture.gateway.test_set_token(None);
    fixture.runner.signed_out();
    timeout(LIMIT, process.wait())
        .await
        .expect("sign-out stops the peer")
        .expect("peer shutdown");
}

#[tokio::test]
async fn a_different_person_stops_the_peer() {
    let fixture = RunnerFixture::new().await;
    let (process, _) = fixture.start().await;
    fixture.gateway.test_set_token(Some("other-person-token".into()));
    fixture.bind("account B");
    timeout(LIMIT, process.wait())
        .await
        .expect("replacement stops the peer")
        .expect("peer shutdown");
}

#[tokio::test]
async fn a_scope_change_stops_the_peer() {
    let fixture = RunnerFixture::new().await;
    let (process, _) = fixture.start().await;
    fixture.runner.set_scope(RENAMED);
    timeout(LIMIT, process.wait())
        .await
        .expect("scope change stops the peer")
        .expect("peer shutdown");
}
