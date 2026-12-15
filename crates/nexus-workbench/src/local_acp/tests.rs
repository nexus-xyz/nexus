use super::*;
use crate::event::Via;
use crate::harness::Harness;
use crate::{Config, Emit, Host, Launch, ProcessEnd, Result, Store, Workbench};
use futures::future::BoxFuture;
use std::path::Path;
use std::sync::{Arc, Mutex};

struct TestHost(Mutex<LocalScope>);

impl Host for TestHost {
    fn with_local_acp_owner(&self, f: &mut dyn FnMut(&str, LocalScope)) -> Result<()> {
        let owner = self.0.lock().expect("owner");
        f("shared-org", *owner);
        Ok(())
    }

    fn launch(&self, _: crate::LaunchRequest) -> BoxFuture<'static, Result<Launch>> {
        panic!("local ACP tests cannot launch a process")
    }

    fn ended(&self, _: String, _: ProcessEnd) -> BoxFuture<'static, bool> {
        panic!("local ACP history cannot end a remote session")
    }

    fn price(&self, _: &str, _: &crate::event::Usage) -> Option<f64> {
        panic!("local ACP sessions cannot call accounting")
    }

    fn emit(&self, _: Emit) {}
}

#[test]
fn local_identity_requires_the_pair_and_has_no_builtin_route() {
    let id = ProfileId::generate();
    assert!(SessionIdentity::new(SessionAgent::Acp, None).is_err());
    for builtin in SessionAgent::ALL {
        assert!(SessionIdentity::new(builtin, Some(id)).is_err());
        assert_eq!(SessionIdentity::new(builtin, None).expect("built-in").agent(), builtin);
    }
    assert_eq!(
        SessionIdentity::new(SessionAgent::Acp, Some(id)),
        Ok(SessionIdentity::Acp(id))
    );
    assert_eq!(SessionAgent::parse("acp"), None);
    assert!(serde_json::from_str::<SessionAgent>(r#""acp""#).is_err());
    assert!(serde_json::to_string(&SessionAgent::Acp).is_err());
    assert!(!crate::linked::SubsessionAgents::all().allows(SessionAgent::Acp));
    assert!(require_builtin(SessionAgent::Acp).is_err());
    for command in [
        "wb_thread_create",
        "wb_thread_create_files",
        "wb_thread_create_bound",
        "wb_thread_create_once",
    ] {
        for body in [
            serde_json::json!({"agent":"acp"}),
            serde_json::json!({"agent":id.to_string()}),
            serde_json::json!({"agent":"claude","profileId":id.to_string()}),
        ] {
            assert_eq!(crate::api::check_legacy_create(command, &body), Err(LOCAL_ONLY.into()));
        }
        assert!(crate::api::check_legacy_create(command, &serde_json::json!({"agent":"claude"})).is_ok());
    }
    let cloud = crate::cloud_agent::cloud_agent(SessionAgent::Acp);
    for via in [Via::Nexus, Via::Subscription] {
        assert_eq!(cloud.refused(via), Some(LOCAL_ONLY));
        assert!(
            crate::harness::harness(SessionAgent::Acp)
                .launch_refusal(via, None)
                .is_err()
        );
    }
    assert!(cloud.plan_sign_in().is_none());
}

#[cfg(unix)]
mod unix {
    use super::*;
    use crate::acp_profile::{LocalProfile, Profile};
    use crate::event::{ThreadStatus, WbEvent};
    use crate::harness::{AppTools, PlanSeen};
    use crate::store::custom::CustomEventBody;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    struct TestHarness {
        registry: Profiles,
        owner: LocalScope,
        executable: std::path::PathBuf,
    }

    impl TestHarness {
        fn new(dir: &Path) -> Result<Self> {
            let owner = LocalScope {
                installation: Uuid::new_v4(),
                user: Uuid::new_v4(),
            };
            let executable = dir.join("offline-acp");
            std::fs::write(&executable, "fixture").map_err(crate::store::sql)?;
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).map_err(crate::store::sql)?;
            Ok(Self {
                registry: Profiles::new(owner)?,
                owner,
                executable,
            })
        }

        fn approve(&mut self, id: ProfileId, name: &str) -> Result<()> {
            let profile = Profile::parse(
                &json!({
                    "version": 1, "name": name, "command": self.executable,
                    "protocol": "acp", "args": [name], "env": ["MODE"]
                })
                .to_string(),
            )?;
            let local = LocalProfile::new(profile, [("MODE".into(), name.into())].into())?;
            self.registry.insert(id, self.owner, local)?;
            let review = self.registry.review(id, self.owner)?;
            self.registry.approve(id, self.owner, review)?;
            Ok(())
        }

        fn start<'a>(&'a mut self, wb: &Workbench, id: ProfileId) -> Result<Start<'a>> {
            wb.custom_acp_history()
                .prepare(LaunchRequest::new(SessionIdentity::Acp(id))?, &mut self.registry)
        }
    }

    fn assert_harness<T: Harness>(adapter: &T, start: &Start<'_>, name: &str) {
        assert_eq!(start.name(), name);
        assert_eq!(start.harness().label(), adapter.label());
        assert_eq!(start.profile.declaration().args, [name]);
        assert_eq!(start.profile.declaration().environment["MODE"], name);
        assert!(adapter.session_features().local_only);
        assert!(!adapter.session_features().effort_selection);
        assert!(!adapter.session_features().reads_account);
        assert!(!adapter.session_features().steers_mid_turn);
        for depth in [
            crate::harness::PlanDepth::Limits,
            crate::harness::PlanDepth::CachedOnly,
            crate::harness::PlanDepth::TierOnly,
        ] {
            let probe = crate::harness::PlanProbe {
                program: start.profile.declaration().resolved.clone(),
                env: Default::default(),
                account: None,
                dir: None,
                cwd: None,
            };
            assert!(adapter.read_plan(probe, depth).is_none());
        }
        assert!(!adapter.reads_plan_usage());
        assert!(!adapter.reads_plan_on_demand());
        assert!(!adapter.uses_plan_limits_for_launch());
        assert!(!adapter.plan_reading_updates_login());
        assert!(!adapter.plan_reading_matches_email());
        assert!(!adapter.reports_plan_snapshots());
        assert!(!adapter.offers_local_plan());
        assert!(!adapter.allows_subscription_fork());
        assert!(!adapter.syncs());
        assert!(!adapter.answers_asks());
        assert!(adapter.offered_modes().is_empty());
        assert!(adapter.plan_payer().is_none());
        assert!(adapter.plan_tier("fixture").is_none());
        assert!(matches!(
            adapter.observed_plan(&json!({"plan":"fixture"})),
            PlanSeen::Keep
        ));
        assert!(matches!(adapter.app_tools(), AppTools::NotOffered));
        assert_eq!(start.check_protocol(), Err(UNAVAILABLE.into()));
    }

    fn open(path: &Path, host: &Arc<TestHost>) -> Result<Workbench> {
        Workbench::new(
            Store::open(path)?,
            host.clone(),
            Config {
                scope: "shared-org".into(),
                ..Config::default()
            },
        )
    }

    fn text(value: &str) -> WbEvent {
        WbEvent::Text {
            id: "message".into(),
            text: value.into(),
            parent: None,
        }
    }

    #[tokio::test]
    async fn separate_profiles_can_share_a_native_id_and_resume_only_the_original_approval() -> Result<()> {
        let dir = tempfile::tempdir().map_err(crate::store::sql)?;
        let mut fixture = TestHarness::new(dir.path())?;
        let host = Arc::new(TestHost(Mutex::new(fixture.owner)));
        let wb = open(&dir.path().join("history.sqlite3"), &host)?;
        let history = wb.custom_acp_history();
        let first = ProfileId::generate();
        let second = ProfileId::generate();
        fixture.approve(first, "First")?;
        fixture.approve(second, "Second")?;
        let start = fixture.start(&wb, first)?;
        assert_harness(&Acp, &start, "First");
        let run1 = history.record_start(&start, "project", "First")?;
        let start = fixture.start(&wb, second)?;
        assert_harness(&Acp, &start, "Second");
        let run2 = history.record_start(&start, "project", "Second")?;
        assert_ne!(run1.id(), run2.id());
        let record = |run: &Run, value: &str| -> Result<()> {
            history.bind_native(run, "same")?;
            assert_eq!(history.append(run, 1, &text(value), ThreadStatus::Idle)?, 1);
            Ok(())
        };
        std::thread::scope(|scope| -> Result<()> {
            let one = scope.spawn(|| record(&run1, "first only"));
            let two = scope.spawn(|| record(&run2, "second only"));
            one.join().expect("first writer")?;
            two.join().expect("second writer")
        })?;
        assert_eq!(
            history.events(run1.id())?[0].body,
            CustomEventBody::Event(text("first only"))
        );
        assert_eq!(
            history.events(run2.id())?[0].body,
            CustomEventBody::Event(text("second only"))
        );

        assert!(history.prepare_resume(run1.id(), &mut fixture.registry, false).is_err());
        let resumed = history.prepare_resume(run1.id(), &mut fixture.registry, true)?;
        assert_eq!(resumed.native_id(), Some("same"));
        assert_eq!(resumed.identity(), SessionIdentity::Acp(first));
        fixture.registry.remove(first, fixture.owner)?;
        assert!(history.prepare_resume(run1.id(), &mut fixture.registry, true).is_err());
        fixture.approve(first, "First")?;
        assert!(history.prepare_resume(run1.id(), &mut fixture.registry, true).is_err());
        assert_eq!(
            history
                .prepare_resume(run2.id(), &mut fixture.registry, true)?
                .identity(),
            SessionIdentity::Acp(second)
        );
        Ok(())
    }

    #[tokio::test]
    async fn reopen_interrupts_only_the_active_owners_custom_runs() -> Result<()> {
        let dir = tempfile::tempdir().map_err(crate::store::sql)?;
        let path = dir.path().join("history.sqlite3");
        let mut fixture = TestHarness::new(dir.path())?;
        let host = Arc::new(TestHost(Mutex::new(fixture.owner)));
        let wb = open(&path, &host)?;
        let history = wb.custom_acp_history();
        let profile = ProfileId::generate();
        fixture.approve(profile, "Peer")?;
        let start = fixture.start(&wb, profile)?;
        let startup = history.record_start(&start, "project", "Startup")?;
        let streaming = history.record_start(&start, "project", "Streaming")?;
        history.bind_native(&streaming, "streaming")?;
        history.append(&streaming, 1, &text("safe"), ThreadStatus::Running)?;
        let approval = history.record_start(&start, "project", "Approval")?;
        history.bind_native(&approval, "approval")?;
        let ask = WbEvent::Approval {
            request_id: "pending".into(),
            tool_use_id: None,
            tool: "tool".into(),
            input: json!({}),
            description: None,
            suggestions: Vec::new(),
            parent: None,
        };
        history.append(&approval, 2, &ask, ThreadStatus::Approval)?;
        drop(wb);

        let config = Config {
            scope: "shared-org".into(),
            ..Config::default()
        };
        let attached = Workbench::attach(Store::open(&path)?, host.clone(), config)?;
        assert!(attached.custom_acp_history().events(streaming.id()).is_err());
        drop(attached);

        let wb = open(&path, &host)?;
        let history = wb.custom_acp_history();
        host.0.lock().expect("owner").user = Uuid::new_v4();
        assert!(history.threads()?.is_empty());
        assert!(
            history
                .append(&streaming, 3, &text("wrong owner"), ThreadStatus::Idle)
                .is_err()
        );
        assert!(history.delete(streaming.id()).is_err());
        *host.0.lock().expect("owner") = fixture.owner;
        wb.set_scope("another-org");
        assert!(history.threads().is_err());
        wb.set_scope("shared-org");
        assert_eq!(history.threads()?.len(), 3);
        assert!(
            history
                .threads()?
                .iter()
                .all(|thread| thread.status == ThreadStatus::Interrupted)
        );
        assert!(
            history
                .prepare_resume(startup.id(), &mut fixture.registry, true)
                .is_err()
        );
        assert!(
            history
                .append(&streaming, 3, &text("abandoned run"), ThreadStatus::Idle)
                .is_err()
        );
        assert_eq!(history.events(approval.id())?[0].body, CustomEventBody::Event(ask));
        assert_eq!(
            history
                .prepare_resume(approval.id(), &mut fixture.registry, true)?
                .native_id(),
            Some("approval")
        );
        Ok(())
    }
    #[tokio::test]
    async fn gaps_and_unknown_profiles_survive_reopen_and_allow_owner_deletion() -> Result<()> {
        let dir = tempfile::tempdir().map_err(crate::store::sql)?;
        let path = dir.path().join("history.sqlite3");
        let mut fixture = TestHarness::new(dir.path())?;
        let host = Arc::new(TestHost(Mutex::new(fixture.owner)));
        let wb = open(&path, &host)?;
        let history = wb.custom_acp_history();
        let profile = ProfileId::generate();
        fixture.approve(profile, "Peer")?;
        let start = fixture.start(&wb, profile)?;
        let gap = history.record_start(&start, "project", "Has a gap")?;
        history.bind_native(&gap, "gap")?;
        let unknown = history.record_start(&start, "project", "Unknown profile")?;
        history.bind_native(&unknown, "unknown")?;
        history.append(&unknown, 1, &text("still readable"), ThreadStatus::Idle)?;
        for (at, message) in [(1, "before"), (2, "future"), (3, "after")] {
            history.append(&gap, at, &text(message), ThreadStatus::Idle)?;
        }
        drop(wb);

        let db = rusqlite::Connection::open(&path).map_err(crate::store::sql)?;
        let future = r#"{"kind":"future-event","value":"preserve"}"#;
        db.execute(
            "update custom_events set body=?1 where thread_id=?2 and seq=2",
            (future, gap.id()),
        )
        .map_err(crate::store::sql)?;
        db.execute(
            "update custom_threads set profile='future-profile' where id=?1",
            [unknown.id()],
        )
        .map_err(crate::store::sql)?;
        let wb = open(&path, &host)?;
        let history = wb.custom_acp_history();
        let bodies = history
            .events(gap.id())?
            .into_iter()
            .map(|event| event.body)
            .collect::<Vec<_>>();
        assert_eq!(
            bodies,
            [
                CustomEventBody::Event(text("before")),
                CustomEventBody::Gap,
                CustomEventBody::Event(text("after"))
            ]
        );
        let persisted: String = db
            .query_row(
                "select body from custom_events where thread_id=?1 and seq=2",
                [gap.id()],
                |r| r.get(0),
            )
            .map_err(crate::store::sql)?;
        assert_eq!(persisted, future);
        for run in [&gap, &unknown] {
            assert!(history.prepare_resume(run.id(), &mut fixture.registry, true).is_err());
        }
        assert!(
            history
                .threads()?
                .iter()
                .any(|thread| thread.id == unknown.id() && thread.profile == "future-profile")
        );
        host.0.lock().expect("owner").installation = Uuid::new_v4();
        assert!(history.delete(unknown.id()).is_err());
        *host.0.lock().expect("owner") = fixture.owner;
        history.delete(unknown.id())?;
        drop(wb);
        let wb = open(&path, &host)?;
        assert!(wb.custom_acp_history().events(unknown.id()).is_err());
        assert_eq!(wb.custom_acp_history().events(gap.id())?.len(), 3);
        Ok(())
    }
}
