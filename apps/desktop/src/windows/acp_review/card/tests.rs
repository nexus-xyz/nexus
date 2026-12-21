use super::*;
use nexus_workbench::acp_profile::{
    LocalScope,
    setup::{OwnerEpoch, ProposalReview, Proposals, validate},
};
use serde_json::{Value, json};

fn review(submitted: &Value) -> ProposalReview {
    let queue = Proposals::default();
    let owner = OwnerEpoch::new(
        LocalScope {
            installation: Uuid::new_v4(),
            user: Uuid::new_v4(),
        },
        Uuid::new_v4(),
    );
    queue.set_owner(Some(owner));
    let proposal = validate(&submitted.to_string()).expect("validate the proposal");
    let ticket = queue.submit(owner, proposal, ()).expect("queue the proposal");
    queue.review(owner, ticket).expect("review the proposal")
}

#[cfg(unix)]
#[test]
fn ready_details_show_the_submitted_profile_and_registry() {
    let executable = std::env::current_exe().expect("test executable");
    let submitted = json!({"version": 1, "name": "Example", "protocol": "acp", "command": executable});
    let review = review(&submitted);
    let preview = review.preview();
    let declaration = preview.declaration().expect("resolve the test executable");
    let (detail, shown) = profile_details(describe(declaration), Some(preview.submitted_json()));
    let shown = shown.expect("show the profile");

    assert!(shown.lines().count() > 1);
    assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), submitted);
    assert!(detail.lines().any(|line| line.contains(&format!("~/{LOCAL_ACP_DIR}"))));
}

#[test]
fn blocked_details_show_environment_names_only() {
    let command = if cfg!(windows) {
        r"C:\bin\example.exe"
    } else {
        "/example"
    };
    let names = json!(["EXAMPLE_API_TOKEN", "EXAMPLE_ACCOUNT"]);
    let submitted = json!({"version": 1, "name": "Example", "protocol": "acp", "command": command, "env": names});
    let review = review(&submitted);
    let preview = review.preview();
    let (detail, shown) = profile_details(describe_review(preview), Some(preview.submitted_json()));
    let shown: Value = serde_json::from_str(&shown.expect("show the blocked profile")).unwrap();

    assert_eq!(shown["env"], names);
    for name in preview.environment_names() {
        assert!(detail.contains(name));
    }
}
