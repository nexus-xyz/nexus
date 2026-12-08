use super::{
    MissingRow, Runs, Workspace, fold_label, install_label, matched_model, missing_rows, runs_label, terminal_command,
};
use crate::model::ModelChoice;
use crate::workspace::{Auth, View};
use gpui_kit::TestAppContext;
use nexus_workbench::agent_models::Model;
use nexus_workbench::api::AgentInfo;
use nexus_workbench::event::SessionAgent;
use std::sync::Arc;

/// The rows a search lists for a missing OpenCode: its Install row where it runs local sessions (macOS and Linux),
/// none where it does not (Windows), as `harness::offers_agent_on` says.
fn missing_opencode() -> Vec<MissingRow> {
    if SessionAgent::Opencode.supported_on_current_platform() {
        vec![MissingRow::Agent(SessionAgent::Opencode)]
    } else {
        Vec::new()
    }
}

const BOTH: [SessionAgent; 2] = [SessionAgent::Antigravity, SessionAgent::Cursor];

fn model(id: &str, name: &str) -> Model {
    Model {
        id: id.into(),
        name: name.into(),
        efforts: Vec::new(),
        synthetic_default: false,
        resolved_id: None,
        fast: false,
    }
}

/// Gateway's catalog as OpenCode would run it: one open-weight model among others.
fn gateway() -> Runs {
    Runs {
        opencode: vec![
            model("zai/glm-5.3", "GLM 5.3"),
            model("deepseek/deepseek-v4.1-flash-1017", "DeepSeek V4.1 Flash"),
        ],
    }
}

#[test]
fn the_agents_fold_into_one_row_that_opens_to_one_row_each() {
    assert_eq!(
        missing_rows(&[], true, "", &Runs::default()),
        Vec::new(),
        "no row when every agent runs"
    );
    assert_eq!(
        missing_rows(&BOTH, false, "", &Runs::default()),
        vec![MissingRow::Fold(2)]
    );
    assert_eq!(
        missing_rows(&BOTH, true, "  ", &Runs::default()),
        vec![
            MissingRow::Fold(2),
            MissingRow::Agent(SessionAgent::Antigravity),
            MissingRow::Agent(SessionAgent::Cursor),
        ]
    );
}

#[test]
fn a_search_finds_a_folded_agent_by_its_name() {
    assert_eq!(
        missing_rows(&BOTH, false, "CURS", &Runs::default()),
        vec![MissingRow::Agent(SessionAgent::Cursor)],
        "a match lists the agent with no fold, even while the fold is closed"
    );
    assert_eq!(missing_rows(&BOTH, true, "opus", &Runs::default()), Vec::new());
}

#[test]
fn a_search_finds_a_missing_agent_by_a_model_it_would_run() {
    let missing = [SessionAgent::Opencode, SessionAgent::Cursor];
    assert_eq!(
        missing_rows(&missing, false, "deepseek", &gateway()),
        vec![MissingRow::Agent(SessionAgent::Opencode)],
        "the model's id matches, and the row is still the agent's install row"
    );
    assert_eq!(
        missing_rows(&missing, false, "v4.1 flash", &gateway()),
        vec![MissingRow::Agent(SessionAgent::Opencode)],
        "the model's name matches too"
    );
    assert_eq!(
        missing_rows(&missing, false, "glm", &Runs::default()),
        Vec::new(),
        "no catalog, no model to match"
    );
    assert_eq!(
        missing_rows(&missing, false, "cursor", &gateway()),
        vec![MissingRow::Agent(SessionAgent::Cursor)],
        "a name still matches, and a model of another agent's does not"
    );
}

#[test]
fn a_model_match_names_the_model_on_the_row_and_a_name_match_does_not() {
    let runs = gateway();
    let found = matched_model(SessionAgent::Opencode, "  DEEPSEEK ", &runs).expect("the id holds the query");
    assert_eq!(runs_label(found), "Runs DeepSeek V4.1 Flash");
    assert_eq!(matched_model(SessionAgent::Opencode, "opencode", &runs), None);
    assert_eq!(
        matched_model(SessionAgent::Opencode, "", &runs),
        None,
        "an empty search matches no model"
    );
    assert_eq!(
        matched_model(SessionAgent::Cursor, "deepseek", &runs),
        None,
        "only an agent with models can be found by one"
    );
    assert_eq!(
        runs_label(&model("deepseek/x", "")),
        "Runs deepseek/x",
        "a model with no name reads by its id"
    );
}

#[test]
fn row_keys_are_stable_while_the_count_changes() {
    assert_eq!(MissingRow::Fold(2).key(), MissingRow::Fold(3).key());
    assert_ne!(
        MissingRow::Agent(SessionAgent::Cursor).key(),
        MissingRow::Agent(SessionAgent::Antigravity).key()
    );
}

#[test]
fn the_fold_names_the_place_and_fits_both_readiness_states() {
    assert_eq!(fold_label(2, false, None), "2 agents not set up here");
    assert_eq!(fold_label(1, false, None), "1 agent not set up here");
    assert_eq!(fold_label(2, true, None), "Not set up here");
    assert_eq!(
        fold_label(1, false, Some("Build server")),
        "1 agent not set up on Build server"
    );
    // An installed agent that can't run sessions sits under the fold too, so it never says "not installed".
    for open in [true, false] {
        assert!(!fold_label(2, open, None).to_lowercase().contains("installed"));
    }
}

#[test]
fn the_button_updates_an_installed_agent_and_names_a_server() {
    assert_eq!(install_label(false, None), "Install in Terminal");
    assert_eq!(install_label(true, None), "Update in Terminal");
    assert_eq!(install_label(false, Some("Build server")), "Install on Build server");
}

#[test]
fn a_terminal_on_this_computer_reaches_the_server_over_ssh_and_one_on_it_runs_bare() {
    let server = Some(("box", "dev@example"));
    assert_eq!(
        terminal_command(SessionAgent::Codex, "https://gateway", server, None),
        "ssh -t 'dev@example' 'npm install -g @openai/codex'"
    );
    assert_eq!(
        terminal_command(SessionAgent::Codex, "https://gateway", server, Some("box")),
        "npm install -g @openai/codex"
    );
    assert_eq!(
        terminal_command(SessionAgent::Codex, "https://gateway", server, Some("another")),
        "ssh -t 'dev@example' 'npm install -g @openai/codex'",
        "a Terminal on another server still reaches this one over ssh"
    );
    assert_eq!(
        terminal_command(SessionAgent::Codex, "https://gateway", None, None),
        "npm install -g @openai/codex"
    );
}

fn choice(id: &str, name: &str) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        name: name.into(),
        maker: "deepseek".into(),
        hint: None,
        usable: true,
        off: false,
        output_usd: None,
    }
}

fn info(agent: SessionAgent, path: Option<&str>) -> AgentInfo {
    AgentInfo {
        agent,
        path: path.map(str::to_string),
        version: None,
        models: None,
        problem: None,
    }
}

/// A new session on this computer: Claude Code installed, OpenCode missing, and Gateway's catalog `models`.
fn new_session(
    cx: &mut TestAppContext,
    auth: Auth,
    models: Vec<ModelChoice>,
) -> (gpui_kit::Entity<Workspace>, &mut gpui_kit::VisualTestContext) {
    cx.update(gpui_kit::init);
    let gateway = crate::gateway::Gateway::for_view_test(crate::code_run::runtime());
    let (_, events) = futures::channel::mpsc::unbounded();
    let (_, arrivals) = futures::channel::mpsc::unbounded();
    cx.add_window_view(|window, cx| {
        let mut workspace = Workspace::with_machine_source(
            Arc::new(gateway),
            events,
            arrivals,
            false,
            crate::workspace::machine_source::MachineSource::isolated(),
            window,
            cx,
        );
        workspace._code_poll = gpui_kit::Task::ready(());
        workspace.code = None;
        workspace.runner = None;
        workspace.auth = auth;
        workspace.view = View::NewCode;
        workspace.cloud_ui.on = false;
        workspace.code_form.project = None;
        workspace.models = models;
        workspace.code_agents = vec![
            info(SessionAgent::Claude, Some("/fixture/claude")),
            info(SessionAgent::Opencode, None),
        ];
        workspace
    })
}

/// A new session where OpenCode is missing and Gateway lists DeepSeek.
#[gpui_kit::test]
fn a_search_finds_missing_opencode_by_a_gateway_model_and_the_panel_lists_no_other_state(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = new_session(
        cx,
        Auth::SignedIn,
        vec![
            choice("deepseek/deepseek-v4.1-flash-1017", "DeepSeek V4.1 Flash"),
            choice("zai/glm-5.3", "GLM 5.3"),
        ],
    );
    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.query = "deepseek".into());
        assert_eq!(workspace.missing_panel_rows(cx), missing_opencode());
        assert!(
            workspace.launch_rows(cx).is_empty(),
            "no model row, so the panel shows this row where it would say \"No model matches.\""
        );

        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.query = "glm".into());
        assert_eq!(workspace.missing_panel_rows(cx), missing_opencode());
    });
}

/// Signed out, Gateway's catalog is not OpenCode's: a search finds only agents whose name matches.
#[gpui_kit::test]
fn a_search_finds_missing_opencode_by_a_model_only_when_signed_in(cx: &mut TestAppContext) {
    let _agents = crate::code_run::fixture_agents(Vec::new());
    let (workspace, cx) = new_session(
        cx,
        Auth::SignedOut { error: None },
        vec![choice("deepseek/deepseek-v4.1-flash-1017", "DeepSeek V4.1 Flash")],
    );
    workspace.update_in(cx, |workspace, _, cx| {
        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.query = "deepseek".into());
        assert_eq!(workspace.missing_panel_rows(cx), Vec::new());
        workspace
            .composer
            .edit(cx, |composer, _| composer.picker.query = "opencode".into());
        assert_eq!(
            workspace.missing_panel_rows(cx),
            missing_opencode(),
            "its name still finds it where it runs"
        );
    });
}
