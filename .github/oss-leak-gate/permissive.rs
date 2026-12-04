// Test cases for permissive.yml. Run: semgrep --test --config .github/oss-leak-gate/permissive.yml .github/oss-leak-gate/

fn defaults(policy: Option<bool>, store: &Store, model: &Value) {
    // ruleid: rust-permissive-default
    let hooks = policy.unwrap_or(true);
    // ruleid: rust-permissive-default
    let renew = store.control_heartbeat_due(identity).unwrap_or(true);
    // ruleid: rust-permissive-default
    let required = store.approval_required(identity).unwrap_or_default();
    // ruleid: rust-permissive-default
    let on = store.control_choice(identity).map(|value| value.unwrap_or(true));
    // ruleid: rust-permissive-default
    let allowed = model.get("allowed").and_then(Value::as_bool).unwrap_or(true);

    // ok: rust-permissive-default
    let off = policy.unwrap_or(false);
    // ok: rust-permissive-default
    let name = model.get("name").and_then(Value::as_str).unwrap_or_default();
    // ok: rust-permissive-default
    let wrap = settings.word_wrap.unwrap_or(true);
    // nosemgrep: rust-permissive-default -- the Gateway omits the field for a model with no restriction
    let listed = model.get("allowed").and_then(Value::as_bool).unwrap_or(true);
}

fn modes(mode: Option<&str>) -> Mode {
    match mode {
        // ruleid: rust-permissive-mode-arm
        None | Some("off") => Mode::Off,
        // ruleid: rust-permissive-mode-arm
        Some("trust_all") | None => Mode::TrustAll,
        // ok: rust-permissive-mode-arm
        None | Some("ask") => Mode::Ask,
        // ok: rust-permissive-mode-arm
        Some("off") => Mode::Off,
        _ => Mode::Ask,
    }
}

// ruleid: rust-relaxation-test-name
fn a_tool_runs_with_no_opt_in() {}
// ruleid: rust-relaxation-test-name
fn every_device_is_trusted_with_trust_all() {}
// The behaviour this name pinned is gone, so it is no longer allowlisted.
// ruleid: rust-relaxation-test-name
fn a_computer_that_only_read_approvals_follows_gateway_trust_with_no_opt_in() {}
// ok: rust-relaxation-test-name
fn a_tool_waits_for_consent() {}

fn markers() {
    // ruleid: nosemgrep-without-reason
    // nosemgrep: rust-permissive-default
    let a = 1;
    // ok: nosemgrep-without-reason
    // nosemgrep: rust-permissive-default -- the reason
    let b = 2;
}

fn clone(dest: &Path) {
    // ok: rust-permissive-default
    let shallow = git::git(dest, &["rev-parse", "--is-shallow-repository"]).unwrap_or_default();
}
