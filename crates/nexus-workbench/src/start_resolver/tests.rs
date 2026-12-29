use nexus_protocol::start::{ResolveSessionStartAnswer, SessionStart, StartIntent};
use serde_json::{Value, json};

use super::gather::Ask;
use super::{StartFacts, resolve};
use crate::event::SessionAgent;
use crate::pull_link::{pull_number, repo_of_pull};

fn shared() -> Value {
    serde_json::from_str(include_str!("../../contract/session-start.json")).expect("the shared cases")
}

/// The base facts, with `changes` in the place of the facts they name.
fn facts(changes: &Value) -> StartFacts {
    let mut facts = shared()["facts"].take();
    for (name, fact) in changes.as_object().into_iter().flatten() {
        facts[name] = fact.clone();
    }
    // A build without an agent does not know its id.
    let agents = facts["agents"].as_array_mut().expect("agents");
    agents.retain(|known| known["agent"].as_str().and_then(SessionAgent::parse).is_some());
    serde_json::from_value(facts).expect("facts")
}

fn intent(asks: &Value) -> StartIntent {
    let mut intent = json!({ "project": "web", "text": "" });
    for (name, ask) in asks.as_object().into_iter().flatten() {
        intent[name] = ask.clone();
    }
    serde_json::from_value(intent).expect("an intent")
}

/// The shared cases this build has the agents for: their facts and intent.
fn cases() -> Vec<(Value, StartFacts, StartIntent)> {
    let built = |case: &Value| match case["feature"].as_str() {
        Some(agent) => SessionAgent::parse(agent).is_some_and(SessionAgent::supported_on_current_platform),
        None => true,
    };
    let cases = shared()["cases"].take();
    let cases = cases.as_array().expect("cases").iter().filter(|case| built(case));
    cases
        .map(|case| {
            let mut facts = facts(&case["facts"]);
            facts.picks = case["picks"].clone();
            facts.kept_place = serde_json::from_value(case["keptPlace"].clone()).expect("a place");
            if !case["defaults"].is_null() {
                facts.project.defaults = serde_json::from_value(case["defaults"].clone()).expect("defaults");
            }
            (case.clone(), facts, intent(&case["intent"]))
        })
        .collect()
}

/// The start in the shared cases' words.
fn starts(start: &SessionStart) -> Value {
    let review = start.review.value.as_deref();
    json!({
        "where": start.place.value.kind,
        "agent": start.agent.value,
        "model": start.model.value,
        "effort": start.effort.value,
        "mode": start.mode.value,
        "provider": start.provider.value,
        "worktree": start.worktree.value,
        "base": start.base.value,
        "review": review.and_then(|url| pull_number(url, repo_of_pull(url).as_deref())),
    })
}

#[test]
fn a_start_is_what_the_desktops_form_starts() {
    let mut wrong = Vec::new();
    for (case, facts, intent) in cases() {
        let start = resolve(&intent, &facts).map(|answer| starts(&answer.start));
        if start.as_ref().ok() != Some(&case["starts"]) {
            wrong.push(format!(
                "{}\n  resolver: {start:?}\n  case: {}",
                case["name"], case["starts"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An app shows a preview and sends its values back. The same session must start.
#[test]
fn a_start_sent_back_as_an_intent_gives_the_same_start() {
    for (case, facts, asked) in cases() {
        let start = resolve(&asked, &facts).expect("the case starts").start;
        let again = StartIntent {
            place: Some(start.place.value.clone()),
            agent: start.agent.value.clone(),
            model: start.model.value.clone(),
            effort: start.effort.value.clone(),
            mode: start.mode.value.clone(),
            provider: start.provider.value.clone(),
            worktree: Some(start.worktree.value),
            base: start.base.value.clone(),
            branch: start.branch.value.clone(),
            review: start.review.value.clone(),
            ..asked
        };
        match resolve(&again, &facts) {
            Ok(answer) => assert_eq!(starts(&answer.start), starts(&start), "{}", case["name"]),
            // A saved agent that is not installed shows in a preview, and cannot be asked for.
            Err(error) => assert_eq!(error.param.as_deref(), Some("agent"), "{}: {error:?}", case["name"]),
        }
    }
}

fn answer(asks: Value, facts: &StartFacts) -> ResolveSessionStartAnswer {
    resolve(&intent(&asks), facts).expect("it starts")
}

#[test]
fn each_value_says_where_it_came_from() {
    let mut facts = facts(&Value::Null);
    facts.picks = json!({
        "agent": "claude", "mode": "plan", "workspace": "folder",
        "models": { "codex": { "model": "gpt-6.2", "effort": "high" } }, "via": { "codex": "nexus" },
    });
    facts.project.defaults = serde_json::from_value(json!({ "agent": "codex", "workspace": "worktree" })).expect("set");
    let start = answer(json!({ "effort": "low" }), &facts).start;
    let from = json!({
        "where": start.place.from, "agent": start.agent.from, "model": start.model.from,
        "effort": start.effort.from, "mode": start.mode.from, "provider": start.provider.from,
        "worktree": start.worktree.from, "base": start.base.from,
    });
    // The project names the agent with no model, so its model is the project's too: the agent's default.
    let expected = json!({
        "where": "default", "agent": "project", "model": "project", "effort": "asked", "mode": "person",
        "provider": "person", "worktree": "project", "base": "default",
    });
    assert_eq!(from, expected);

    facts.plans_allowed = false;
    facts.picks["via"]["codex"] = json!("subscription");
    let provider = answer(json!({}), &facts).start.provider;
    assert_eq!(
        (provider.value.as_deref(), provider.from.as_str()),
        (Some("nexus"), "policy")
    );
}

#[test]
fn a_value_the_start_cannot_have_is_refused_by_name() {
    let base = Value::Null;
    let plans_off = json!({ "plansAllowed": false });
    let no_commit = json!({ "project": { "git": true, "bases": [], "remotes": [], "inGateway": false } });
    let on_machine = json!({ "onCloudMachine": true });
    let nexus = json!({ "agents": [{ "agent": "nexus", "installed": true, "models": [] }] });
    let review = "https://github.com/acme/web/pull/7";
    let cases = [
        (
            &base,
            json!({ "where": { "kind": "server", "machine": "srv" } }),
            "where",
        ),
        (
            &json!({ "cloud": false }),
            json!({ "where": { "kind": "cloud" } }),
            "where",
        ),
        (&base, json!({ "agent": "someday" }), "agent"),
        (&base, json!({ "agent": "acp" }), "agent"),
        (
            &base,
            json!({ "agent": "antigravity", "where": { "kind": "cloud" } }),
            "agent",
        ),
        (&nexus, json!({ "agent": "nexus", "model": "opus" }), "model"),
        (&base, json!({ "agent": "antigravity", "model": "auto" }), "model"),
        (&base, json!({ "model": "sonnet", "effort": "medium" }), "effort"),
        (&base, json!({ "model": "auto", "effort": "high" }), "effort"),
        (&base, json!({ "mode": "yolo" }), "mode"),
        (&plans_off, json!({ "provider": "subscription:claude:own" }), "provider"),
        (&base, json!({ "provider": "subscription:codex:own" }), "provider"),
        (
            &base,
            json!({ "agent": "antigravity", "provider": "nexus" }),
            "provider",
        ),
        (&no_commit, json!({ "worktree": true }), "worktree"),
        (&on_machine, json!({ "worktree": false }), "worktree"),
        (
            &base,
            json!({ "where": { "kind": "cloud" }, "worktree": true }),
            "worktree",
        ),
        (&base, json!({ "review": review, "worktree": false }), "worktree"),
        (&base, json!({ "worktree": false, "base": "main" }), "base"),
        (&base, json!({ "base": "gone" }), "base"),
        (&base, json!({ "review": review, "base": "main" }), "base"),
        (&base, json!({ "worktree": false, "branch": "fix" }), "branch"),
        (&base, json!({ "branch": "--force" }), "branch"),
        (
            &base,
            json!({ "review": "https://github.com/acme/other/pull/7" }),
            "review",
        ),
        (&base, json!({ "review": "https://github.com/acme/web" }), "review"),
        (&no_commit, json!({ "review": review }), "review"),
    ];
    for (changes, asks, param) in cases {
        let refused = resolve(&intent(&asks), &facts(changes)).expect_err(&asks.to_string());
        assert_eq!(refused.code, "start_refused", "{asks}");
        assert_eq!(refused.param.as_deref(), Some(param), "{asks}");
    }
}

/// Signed out, nothing pays for OpenCode until the caller names the server that runs it.
#[test]
#[cfg(feature = "opencode")]
fn a_saved_server_runs_only_its_own_agent_and_only_when_named() {
    let server = json!({ "signedOut": true, "plansAllowed": false, "access": null,
        "providers": [{ "id": "server:1", "name": "My server", "agents": ["opencode"], "models": ["llama"] }] });
    for asks in [
        json!({ "agent": "opencode" }),
        json!({ "agent": "nexus", "provider": "server:1" }),
    ] {
        let refused = resolve(&intent(&asks), &facts(&server)).expect_err(&asks.to_string());
        assert_eq!(refused.param.as_deref(), Some("agent"), "{asks}");
    }
}

#[test]
fn the_choices_are_those_of_the_start_beside_them() {
    let agents = json!([
        { "agent": "claude", "installed": true, "models": [
            { "id": "default", "name": "Default", "efforts": ["high"], "resolvedId": "opus" },
            { "id": "sonnet", "name": "Sonnet", "efforts": ["high", "low"] },
        ] },
        { "agent": "codex", "installed": false, "models": [] },
    ]);
    let facts = facts(&json!({ "agents": agents }));
    let values = |choices: &[super::Choice]| choices.iter().map(|choice| choice.value.clone()).collect::<Vec<_>>();
    let here = answer(json!({ "model": "sonnet" }), &facts).choices;
    assert_eq!(values(&here.agent), ["claude"], "Codex is not installed here");
    assert_eq!(values(&here.model), ["auto", "sonnet"]);
    assert_eq!(values(&here.effort), ["low", "high"]);
    assert_eq!(values(&here.provider), ["nexus", "subscription:claude:own"]);
    assert_eq!(
        values(&here.base),
        ["main", "origin/trunk", "feature"],
        "the usual base first"
    );
    assert!(!here.more_bases);

    let cloud = answer(json!({ "where": { "kind": "cloud" } }), &facts).choices;
    assert!(
        values(&cloud.agent).contains(&"codex".to_string()),
        "a cloud machine installs its agents"
    );
    assert_eq!(cloud.worktree, [false]);
    assert!(cloud.base.is_empty());
}

/// The list of branches is cut at a limit. The person may name one that it leaves out.
#[test]
fn a_repository_with_more_branches_than_the_list_takes_any_of_them() {
    let bases: Vec<String> = (0..crate::git::MAX_BASES).map(|n| format!("branch-{n}")).collect();
    let project = json!({ "git": true, "bases": bases, "remotes": [], "inGateway": false });
    let facts = facts(&json!({ "project": project }));
    let answer = answer(json!({ "base": "an-older-branch" }), &facts);
    assert!(answer.choices.more_bases);
    assert_eq!(answer.start.base.value.as_deref(), Some("an-older-branch"));
    let refused = resolve(&intent(&json!({ "base": "--upload-pack=x" })), &facts).expect_err("not a branch");
    assert_eq!(refused.param.as_deref(), Some("base"));
}

/// Gateway can be slow or away. That is not the organization's no, so the plan that the person picked still starts.
#[test]
fn a_plan_is_not_refused_when_gateway_did_not_say() {
    let mut facts = facts(&json!({ "plansAllowed": false }));
    let asks = json!({ "agent": "claude", "provider": "subscription:claude:own" });
    let refused = resolve(&intent(&asks), &facts).expect_err("plans are off");
    assert_eq!(refused.param.as_deref(), Some("provider"));
    facts.plans_unheard = true;
    let provider = answer(asks, &facts).start.provider;
    assert_eq!(provider.value.as_deref(), Some("subscription:claude:own"));
}

/// Nobody chose to pay: the person's plan does, also while Gateway did not say anything. Without a plan, and after the
/// person's own pick, it stays as it was.
#[test]
fn a_start_that_names_nobody_runs_on_the_connected_plan() {
    let plan = "subscription:claude:own";
    let silent = json!({ "signedIn": ["claude"], "access": null, "plansAllowed": false });
    let with_key = json!({ "signedIn": ["claude"] });
    let none = json!({ "signedIn": [] });
    let off = json!({ "signedIn": ["claude"], "plansAllowed": false });
    let picked = json!({ "via": { "claude": "nexus" } });
    let nothing = Value::Null;
    for (changes, unheard, picks, pays) in [
        (&with_key, false, &nothing, plan),
        (&silent, true, &nothing, plan),
        (&silent, true, &picked, "nexus"),
        (&with_key, false, &picked, "nexus"),
        (&none, false, &nothing, "nexus"),
        (&none, true, &nothing, "nexus"),
        (&off, false, &nothing, "nexus"),
    ] {
        let mut facts = facts(changes);
        facts.plans_unheard = unheard;
        facts.picks = picks.clone();
        let provider = answer(json!({ "agent": "claude" }), &facts).start.provider;
        assert_eq!(provider.value.as_deref(), Some(pays), "{changes} {unheard} {picks}");
    }
}

#[cfg(feature = "muse")]
#[test]
fn muse_offers_its_subscription_on_this_computer() {
    let plan = "subscription:muse:own";
    for signed_out in [false, true] {
        let facts = facts(&json!({
            "agents": [{ "agent": "muse", "installed": true, "models": [] }],
            "plansAllowed": true,
            "signedOut": signed_out,
        }));
        let local = answer(json!({ "agent": "muse" }), &facts);
        assert_eq!(local.start.provider.value.as_deref(), Some(plan));
        let [provider] = local.choices.provider.as_slice() else {
            panic!("Muse must offer only its subscription");
        };
        assert_eq!(provider.value, plan);

        for (place, param) in [("cloud", "agent"), ("server", "where")] {
            let asked = intent(&json!({ "agent": "muse", "where": { "kind": place } }));
            let refused = resolve(&asked, &facts).expect_err("Muse runs on this computer");
            assert_eq!(refused.param.as_deref(), Some(param));
        }
    }
}

#[cfg(all(feature = "copilot", any(target_os = "linux", target_os = "macos")))]
#[test]
fn an_installed_copilot_starts_locally_on_its_own_subscription() {
    let facts = facts(&json!({
        "agents":[{"agent":"copilot","installed":true,"models":[]}],
        "signedIn":["copilot"],
        "signedOut":true,
        "plansAllowed":false,
        "access":null,
        "cloud":false,
    }));
    let start = answer(json!({"agent":"copilot","where":{"kind":"local"}}), &facts).start;
    assert_eq!(start.agent.value.as_deref(), Some("copilot"));
    assert_eq!(start.place.value.kind.as_str(), "local");
    assert_eq!(start.provider.value.as_deref(), Some("subscription:copilot:own"));
}

#[test]
fn a_review_may_name_its_pull_request_by_number() {
    let review = answer(json!({ "review": "7" }), &facts(&Value::Null)).start.review;
    assert_eq!(review.value.as_deref(), Some("7"));
}

/// A preview says null for the agent's own model, and an intent without one gets the project's.
#[test]
fn default_asks_for_the_agents_own_model_over_the_projects() {
    let mut facts = facts(&Value::Null);
    facts.project.defaults =
        serde_json::from_value(json!({ "agent": "claude", "model": "claude-opus-4-8" })).expect("defaults");
    let start = |asks: Value| answer(asks, &facts).start;
    let open = start(json!({ "agent": "claude" }));
    assert_eq!(open.model.value.as_deref(), Some("claude-opus-4-8"));
    let own = start(json!({ "agent": "claude", "model": "default", "effort": "default" }));
    assert_eq!((own.model.value, own.effort.value), (None, None));
}

/// A start that names its values does not wait for Gateway.
#[test]
fn a_start_asks_gateway_only_what_it_leaves_open() {
    let asks = |values: Value| Ask::to_start(&intent(&values));
    let none = asks(json!({ "agent": "claude", "provider": "nexus" }));
    assert!(!none.asks(), "{none:?}");
    for open in [
        json!({ "agent": "claude" }),
        json!({ "agent": "claude", "provider": "subscription:claude:own" }),
        json!({ "agent": "nexus", "provider": "nexus" }),
        json!({ "provider": "nexus" }),
    ] {
        assert!(asks(open.clone()).asks(), "{open}");
    }
}

/// A start does not ask the agent for its models, so a level is refused only when its models are known.
#[test]
fn a_level_is_not_refused_before_the_agents_models_are_known() {
    let mut facts = facts(&Value::Null);
    let asks = json!({ "agent": "claude", "model": "opus", "effort": "minimal" });
    let refused = resolve(&intent(&asks), &facts).expect_err("opus has no such level");
    assert_eq!(refused.param.as_deref(), Some("effort"));
    facts.agents.iter_mut().for_each(|agent| agent.models.clear());
    assert_eq!(answer(asks, &facts).start.effort.value.as_deref(), Some("minimal"));
}

/// An engine that keeps no prefix of the person's takes the caller's, and git must take it.
#[test]
fn a_branch_prefix_git_does_not_take_is_refused() {
    let facts = facts(&Value::Null);
    let refused = resolve(
        &intent(&json!({ "worktree": true, "branchPrefix": "my team/" })),
        &facts,
    );
    assert_eq!(refused.expect_err("a space").param.as_deref(), Some("branchPrefix"));
}

fn with_accounts(changes: Value) -> StartFacts {
    let mut all = json!({ "accounts": [
        { "agent": "claude", "id": "" }, { "agent": "claude", "id": "a_1", "starts": true },
        { "agent": "claude", "id": "a_2" }, { "agent": "claude", "id": "a_3", "signedOut": true },
        { "agent": "codex", "id": "", "starts": true }, { "agent": "codex", "id": "a_4" },
    ] });
    for (name, fact) in changes.as_object().into_iter().flatten() {
        all[name] = fact.clone();
    }
    facts(&all)
}

#[test]
fn a_named_account_pays_through_its_plan_and_a_preview_names_the_one_of_new_sessions() {
    let facts = with_accounts(json!({}));
    let pays = |asks: Value| {
        let start = answer(asks, &facts).start;
        let account = start.plan_account.expect("this server names it");
        let provider = start.provider.value.expect("a payer");
        (
            provider,
            start.provider.from.as_str().to_owned(),
            account.value,
            account.from.as_str().to_owned(),
        )
    };
    let plan = "subscription:claude:own";
    let says = |provider: &str, from: &str, account: Option<&str>, by: &str| {
        (provider.into(), from.into(), account.map(String::from), by.into())
    };
    // The person's default payer is Nexus. The account they name moves the start to its plan.
    assert_eq!(pays(json!({})), says("nexus", "default", None, "default"));
    let named = json!({ "agent": "claude", "planAccount": "a_2" });
    assert_eq!(pays(named), says(plan, "asked", Some("a_2"), "asked"));
    let own = json!({ "agent": "claude", "planAccount": "", "provider": plan });
    assert_eq!(pays(own), says(plan, "asked", Some(""), "asked"));
    let unnamed = json!({ "provider": plan });
    assert_eq!(pays(unnamed), says(plan, "asked", Some("a_1"), "person"));
    let cloud = json!({ "provider": plan, "where": { "kind": "cloud" } });
    assert_eq!(
        pays(cloud).2,
        None,
        "the accounts of this computer are not on that machine"
    );
}

#[test]
fn an_account_that_cannot_pay_is_refused_in_plain_words() {
    let named = |id: &str, more: Value| {
        let mut asks = json!({ "agent": "claude", "planAccount": id });
        for (name, ask) in more.as_object().into_iter().flatten() {
            asks[name] = ask.clone();
        }
        asks
    };
    let nothing = json!({});
    let cases = [
        (&nothing, named("a_9", json!({})), "is not on this computer"),
        (&nothing, named("a_3", json!({})), "is signed out"),
        (&nothing, named("a_4", json!({})), "belongs to Codex"),
        (&nothing, named("a_2", json!({ "agent": null })), "Name the agent"),
        (&nothing, named("a_2", json!({ "provider": "nexus" })), "pays only for"),
        (
            &nothing,
            named("a_2", json!({ "where": { "kind": "cloud" } })),
            "on a cloud machine",
        ),
        (
            &json!({ "plansAllowed": false }),
            named("a_2", json!({})),
            "Your organization does not let",
        ),
    ];
    for (changes, asks, why) in cases {
        let refused = resolve(&intent(&asks), &with_accounts(changes.clone())).expect_err(&asks.to_string());
        assert_eq!(
            (refused.code.as_str(), refused.param.as_deref()),
            ("start_refused", Some("planAccount")),
            "{asks}"
        );
        assert!(refused.message.contains(why), "{asks}: {}", refused.message);
    }
    // Gateway did not say if it lets plans pay: the launch asks it again.
    let unheard = with_accounts(json!({ "plansAllowed": false, "plansUnheard": true }));
    let start = answer(named("a_2", json!({})), &unheard).start;
    assert_eq!(
        start.plan_account.and_then(|account| account.value).as_deref(),
        Some("a_2")
    );
}
