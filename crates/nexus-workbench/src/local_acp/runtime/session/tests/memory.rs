use super::*;

const REFUSAL: &str = "Turn off Nexus tools for this local ACP profile.";

fn approved_memory() -> (Fixture, Workbench, nexus_agent_memory::Store, String) {
    let mut fixture = Fixture::new();
    fixture.values.insert("ACP_MEMORY".into(), "1".into());
    fixture.approve_profile(false, Some(&["memory"]));
    let store = nexus_agent_memory::Store::new(fixture.dir.path().join("memory"));
    store.set_enabled(true).expect("enable fixture memory");
    let wb = fixture.workbench_with_memory(Some(store.clone()));
    let project = wb
        .store()
        .add_project(fixture.dir.path(), now_ms())
        .expect("register the fixture project");
    (fixture, wb, store, project.id)
}

async fn call(process: &mut LocalProcess, fixture: &Fixture, script: &str) -> Value {
    process.prompt(script.into()).expect("ask the fake peer to call MCP");
    turn(process, TurnStatus::Completed).await;
    fixture
        .trace()
        .into_iter()
        .rev()
        .find(|row| row.get("memory_status").is_some())
        .expect("the fake peer recorded its MCP response")
}

#[tokio::test]
async fn approved_memory_is_the_only_toolset_and_can_save_a_note() {
    let (fixture, wb, store, project) = approved_memory();
    let mut process = fixture.try_fresh_in(&wb, &project).expect("start the approved peer");
    ready(&mut process).await;

    let listed = call(&mut process, &fixture, "memory-list").await;
    assert_eq!(listed["memory_status"], 200);
    let names: std::collections::BTreeSet<_> = listed["memory_response"]["result"]["tools"]
        .as_array()
        .expect("MCP tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name"))
        .collect();
    assert_eq!(names, nexus_agent_memory::tools::NAMES.into_iter().collect());

    let saved = call(&mut process, &fixture, "memory-remember").await;
    assert_eq!(saved["memory_status"], 200);
    assert_eq!(saved["memory_response"]["result"]["isError"], false);
    let entries = store.all_entries().expect("read the fixture store").entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, "Memory from the local ACP peer");
    process.stop().await.expect("stop the fixture peer");
}

#[tokio::test]
async fn enabled_tools_require_the_memory_group() {
    let fixture = Fixture::new();
    fixture.approve_profile(false, Some(&[]));
    let wb = fixture.workbench();

    assert_eq!(fixture.try_fresh(&wb).err().as_deref(), Some(REFUSAL));
    assert!(fixture.trace().is_empty());
}

#[tokio::test]
async fn a_second_tool_group_refuses_the_entire_launch() {
    let fixture = Fixture::new();
    fixture.approve_profile(false, Some(&["memory", "app"]));
    let wb = fixture.workbench();

    assert_eq!(fixture.try_fresh(&wb).err().as_deref(), Some(REFUSAL));
    assert!(fixture.trace().is_empty());
}

#[tokio::test]
async fn withdrawn_memory_approval_refuses_a_selected_launch() {
    let (fixture, wb, _, project) = approved_memory();
    let mut profiles = fixture.registry();
    let selection = wb
        .custom_acp_history()
        .select(SessionIdentity::Acp(fixture.id), &mut profiles)
        .expect("select the approved profile");
    fixture
        .registry()
        .revoke(fixture.id, fixture.owner)
        .expect("withdraw the approval");

    let result = wb.start_local_acp(
        StartLocal::Fresh {
            selection,
            project_id: &project,
            title: "Offline",
        },
        &mut profiles,
        fixture.dir.path(),
    );
    assert!(result.is_err());
    assert!(fixture.trace().is_empty());
}

#[tokio::test]
async fn dispatch_refuses_a_token_after_the_reviewed_approval_is_replaced() {
    let (fixture, wb, store, project) = approved_memory();
    let mut process = fixture.try_fresh_in(&wb, &project).expect("start the approved peer");
    ready(&mut process).await;
    assert_eq!(call(&mut process, &fixture, "memory-list").await["memory_status"], 200);

    let mut profiles = fixture.registry();
    profiles
        .revoke(fixture.id, fixture.owner)
        .expect("withdraw the running approval");
    let review = profiles
        .review(fixture.id, fixture.owner)
        .expect("review the same profile again");
    profiles
        .approve(fixture.id, fixture.owner, review)
        .expect("approve a new revision");

    assert_eq!(
        call(&mut process, &fixture, "memory-remember").await["memory_status"],
        401
    );
    assert!(store.all_entries().expect("read the fixture store").entries.is_empty());
    process.stop().await.expect("stop the fixture peer");
}
