use serde_json::json;

use super::*;

/// The prompt of an `approval` event, as engines store it.
fn ask(tool: &str, input: Value, suggestions: Value) -> OpenPrompt {
    let event = json!({"kind": "approval", "requestId": "r", "toolUseId": null, "tool": tool, "input": input,
        "description": null, "suggestions": suggestions});
    OpenPrompt::from_event(&serde_json::from_value(event).expect("a stored event")).expect("a prompt")
}

fn decisions(prompt: &OpenPrompt) -> Vec<Decision> {
    prompt.options.iter().map(|option| option.decision.clone()).collect()
}

#[test]
fn a_prompt_offers_only_the_answers_the_agent_takes() {
    let once = [Decision::Allow, Decision::Deny];
    let command = ask("Bash", json!({"command": "npm\n  test"}), json!([]));
    assert_eq!(command.summary, "Run `npm test`");
    assert_eq!(decisions(&command), once);

    let edit = ask(
        "Edit",
        json!({"file_path": "src/a.rs"}),
        json!([{"type": "acceptForSession", "label": "Allow all edits", "raw": "acceptForSession"}]),
    );
    assert_eq!(edit.summary, "Edit src/a.rs");
    assert_eq!(
        decisions(&edit),
        [Decision::Allow, Decision::AllowSession, Decision::Deny]
    );

    let question = ask(
        "AskUserQuestion",
        json!({"questions": [{"question": "Which one?"}]}),
        json!([]),
    );
    assert_eq!(question.kind, PromptKind::Question);
    assert_eq!(question.summary, "Which one?");
    assert_eq!(question.options[0].label, "Answer");
    assert_eq!(decisions(&question), once);
    assert_eq!(question.questions[0].name, "Which one?");
    assert!(command.questions.is_empty());

    let fetch = ask(
        "WebFetch",
        json!({"url": "https://example.com"}),
        json!([{"type": "addRules", "label": "Always", "raw": {"type": "addRules", "destination": "localSettings",
            "behavior": "allow"}}]),
    );
    assert_eq!(fetch.summary, "WebFetch");
    assert_eq!(
        decisions(&fetch),
        once,
        "a rule saved past the session is not a session answer"
    );
}

#[test]
fn allow_for_this_session_keeps_only_a_rule_that_ends_with_the_session() {
    let of = |raws: &[&Value]| {
        let suggestions: Vec<_> = raws
            .iter()
            .map(|raw| PermissionSuggestion {
                kind: String::new(),
                label: String::new(),
                raw: (*raw).clone(),
            })
            .collect();
        session_suggestion(&suggestions)
    };
    let saved = json!({"type": "addRules", "destination": "localSettings", "behavior": "allow",
        "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}]});
    let session = json!({"type": "addRules", "destination": "session", "behavior": "allow"});
    let edits = json!({"type": "setMode", "mode": "acceptEdits", "destination": "session"});
    let bypass = json!({"type": "setMode", "mode": "bypassPermissions", "destination": "session"});
    let deny = json!({"type": "addRules", "destination": "session", "behavior": "deny"});
    assert_eq!(of(&[&saved]), None);
    assert_eq!(of(&[&saved, &deny, &bypass]), None);
    assert_eq!(of(&[&saved, &deny, &edits]), Some(2));
    assert_eq!(of(&[&session, &json!("acceptForSession")]), Some(1), "the agent's own");
}

#[test]
fn a_prompt_always_says_something_in_one_short_line() {
    let lost = OpenPrompt::of_approval("r", "", &Value::Null, None, &[]);
    assert_eq!(lost.summary, "The agent waits for an answer.");
    assert_eq!(decisions(&lost), [Decision::Allow, Decision::Deny]);
    let long = ask("Bash", json!({"command": "é".repeat(500)}), json!([]));
    assert_eq!(long.summary.chars().count(), SUMMARY_CHARS + 1);
    assert!(long.summary.ends_with('…'));
    let described = OpenPrompt::of_approval("r", "Bash", &json!({"command": "ls"}), Some("List\nthe files"), &[]);
    assert_eq!(described.summary, "List the files");
}

#[test]
fn always_allow_names_the_rule_the_agent_saves() {
    let rule = |destination: &str, behavior: &str, rules: Value| {
        let raw = json!({"type": "addRules", "destination": destination, "behavior": behavior, "rules": rules});
        PermissionSuggestion {
            kind: "addRules".into(),
            label: String::new(),
            raw,
        }
    };
    let offered = |suggestions: &[PermissionSuggestion]| {
        let mut prompt = OpenPrompt::of_approval("r", "Bash", &json!({"command": "npm test"}), None, suggestions);
        prompt.offer_always(suggestions);
        assert_eq!(prompt.options.last().map(|last| &last.decision), Some(&Decision::Deny));
        let always = prompt
            .options
            .into_iter()
            .find(|option| option.decision == Decision::AllowAlways);
        always.map(|option| (option.label, option.rule.expect("a rule")))
    };
    let tests = json!([{"toolName": "Bash", "ruleContent": "npm test:*"}, {"toolName": "WebSearch"}]);
    let everywhere = rule("userSettings", "allow", tests.clone());
    let here = rule("localSettings", "allow", tests.clone());
    let text = "Bash(npm test:*), WebSearch".to_owned();
    assert_eq!(
        offered(&[everywhere.clone(), here]),
        Some(("Always allow in this project".into(), text.clone())),
        "the narrowest place"
    );
    assert_eq!(
        offered(&[everywhere]),
        Some(("Always allow in every project".into(), text))
    );
    assert_eq!(offered(&[rule("localSettings", "deny", tests.clone())]), None);
    assert_eq!(offered(&[rule("session", "allow", tests)]), None);
    assert_eq!(
        offered(&[rule("localSettings", "allow", json!([]))]),
        None,
        "nothing to show"
    );
}

#[test]
fn a_prompt_for_an_app_offers_only_a_no() {
    let event = json!({"kind": "approval", "requestId": "r", "toolUseId": null, "tool": "request_secret",
        "input": {"name": "API key"}, "description": "Give the agent the API key", "feature": "secret",
        "suggestions": [{"type": "acceptForSession", "label": "Allow", "raw": "acceptForSession"}]});
    let prompt = OpenPrompt::from_event(&serde_json::from_value(event).expect("a stored event")).expect("a prompt");
    assert_eq!(prompt.kind, PromptKind::Ui);
    assert_eq!(prompt.feature, Some(crate::hello::Feature::Secret));
    assert_eq!(prompt.summary, "Give the agent the API key");
    assert_eq!(decisions(&prompt), [Decision::Deny]);
}

#[test]
fn answers_must_fit_the_questions() {
    let input = json!({"questions": [{"question": "Which one?"}, {"id": "colours", "question": "Which colours?"}]});
    let unfit = |answers: Value| {
        let answers = serde_json::from_value(answers).expect("answers");
        unfit_answers(&input, &answers)
    };
    assert_eq!(
        unfit(json!({"Which one?": ["This"], "colours": ["red", "my own words"]})),
        None
    );
    let missing = Some("The question \"colours\" has no answer.".to_owned());
    assert_eq!(unfit(json!({"Which one?": ["This"]})), missing);
    assert_eq!(unfit(json!({"Which one?": ["This"], "colours": []})), missing);
    assert_eq!(unfit(json!({"Which one?": ["This"], "colours": ["", " "]})), missing);
    // A question with an id goes by it alone.
    let unknown = Some("The prompt has no question \"Which colours?\".".to_owned());
    assert_eq!(
        unfit(json!({"Which one?": ["This"], "colours": ["red"], "Which colours?": ["red"]})),
        unknown
    );
    let none = unfit_answers(&json!({"command": "npm test"}), &Default::default());
    assert_eq!(none.as_deref(), Some("The prompt asks no question."));
}

#[test]
fn a_full_review_prompt_keeps_its_marker_and_approval_kind() {
    let feature = nexus_session_types::event::REVIEW_FULL_APPROVAL_FEATURE;
    let event = json!({"kind":"approval","requestId":"r","tool":"Bash",
        "input":{"command":"make","cwd":"/work"},"suggestions":[],"feature":feature});
    let prompt = OpenPrompt::from_event(&serde_json::from_value(event).expect("a stored event")).expect("a prompt");
    assert_eq!(prompt.kind, PromptKind::Approval);
    assert_eq!(prompt.feature, Some(feature.into()));
    assert_eq!(decisions(&prompt), [Decision::Allow, Decision::Deny]);
}
