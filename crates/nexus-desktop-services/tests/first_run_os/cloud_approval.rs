//! The Claude plan's cloud approval (`claude setup-token`) in this system's pseudo-terminal: a Unix pty, or ConPTY on
//! Windows. `nexus-workbench`'s own tests of it run a `/bin/sh` fake on Linux only. Here the fake `claude` is a `node`
//! script, the same on every system, so the Windows path runs too.

use std::path::PathBuf;
use std::time::Duration;

use futures::StreamExt;
use nexus_workbench::cloud_approval::{End, Event, Request, start};

const TOKEN: &str = "sk-ant-oat01-AbCdEfGhIjKlMnOpQrStUvWxYz_0123456789-xyz";
const LINK: &str = "https://claude.com/cai/oauth/authorize?code=true";

/// `node` on `PATH`: every CI runner has it.
fn node() -> PathBuf {
    let name = if cfg!(windows) { "node.exe" } else { "node" };
    let path = std::env::var_os("PATH").expect("PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
        .expect("node on PATH")
}

/// A fake `claude` that runs `script` (JavaScript) when called as `claude setup-token`, and exits 9 otherwise. It ends
/// with 3 when it has no terminal, as Claude Code never starts its sign-in without one.
fn fake(script: &str, deadline: Duration) -> Request {
    let guard = "if (process.argv[1] !== 'setup-token') process.exit(9); if (!process.stdin.isTTY) process.exit(3);";
    Request {
        program: node(),
        program_args: vec!["-e".into(), format!("{guard} {script}")],
        env: std::env::vars().collect(),
        cwd: std::env::temp_dir(),
        deadline,
    }
}

fn events(request: Request) -> Vec<Event> {
    let (_approval, received) = start(request);
    futures::executor::block_on(received.collect())
}

/// Journey `first-cloud-session`, step `claude.approve`: the page to approve on goes to the screen, then the token.
#[test]
#[cfg_attr(
    windows,
    ignore = "open bug: ConPTY asks for the cursor position (portable-pty sets INHERIT_CURSOR) and cloud_approval.rs never answers, so claude setup-token waits until the deadline"
)]
fn a_terminal_approval_hands_over_its_link_then_its_token() {
    let script = "console.log('LINK'); setTimeout(() => { process.stdout.write('\\x1b[1Ctoken\\r\\nTOKEN\\r\\n'); \
                  setTimeout(() => {}, 5000); }, 300);"
        .replace("LINK", LINK)
        .replace("TOKEN", TOKEN);
    assert_eq!(
        events(fake(&script, Duration::from_secs(30))),
        vec![Event::Link(LINK.into()), Event::Approved(TOKEN.into())],
        "it runs in a terminal, and stops waiting once the token shows"
    );
}

/// Today on Windows: ConPTY holds the program until the host answers its cursor position query, and the approval never
/// answers. So an approval that prints its link and token at once still ends at its deadline. When the open bug is
/// fixed this test fails: delete it, and drop the Windows `ignore` of the tests around it.
#[test]
#[cfg(windows)]
fn today_a_windows_approval_waits_out_its_deadline() {
    let script = "console.log('LINK'); console.log('TOKEN'); setTimeout(() => {}, 30000);"
        .replace("LINK", LINK)
        .replace("TOKEN", TOKEN);
    assert_eq!(
        events(fake(&script, Duration::from_secs(5))),
        vec![Event::Ended(End::TimedOut)]
    );
}

/// Steps `claude.time-out` and `claude.cancel`.
#[test]
fn an_approval_stops_at_its_deadline_and_when_dropped() {
    let waits = "setTimeout(() => {}, 30000);";
    assert_eq!(
        events(fake(waits, Duration::from_secs(2))),
        vec![Event::Ended(End::TimedOut)]
    );
    let (approval, received) = start(fake(waits, Duration::from_secs(30)));
    drop(approval);
    let got: Vec<Event> = futures::executor::block_on(received.collect());
    assert_eq!(got, vec![Event::Ended(End::Cancelled)]);
}

/// What Claude Code prints when the person declines, and when the approval page fails. Stand-ins written for this
/// test, not recorded from Claude Code: both end without a token, which is what the code reads.
const DECLINED: &str = "console.log('OAuth error: access_denied (the user declined)'); process.exit(1);";
const PAGE_FAILED: &str = "console.log('OAuth error: Request failed with status code 500'); process.exit(1);";

/// Today: a decline and a failed page both end as `End::Failed`, and the screen shows one sentence for both. When the
/// open bug below is fixed this test fails: delete it, and drop the `#[ignore]` of the next one.
#[test]
#[cfg_attr(
    windows,
    ignore = "open bug: ConPTY asks for the cursor position (portable-pty sets INHERIT_CURSOR) and cloud_approval.rs never answers, so claude setup-token waits until the deadline"
)]
fn today_a_decline_and_a_failed_page_end_the_same_way() {
    let declined = events(fake(DECLINED, Duration::from_secs(30)));
    assert_eq!(declined, vec![Event::Ended(End::Failed)]);
    assert_eq!(events(fake(PAGE_FAILED, Duration::from_secs(30))), declined);
}

/// Connect spec CN-declined-not-failed and CN-names-the-connection, journey `claude-approval-ends-without-approving`:
/// a decline is not a failure, and a failed page says why.
#[test]
#[ignore = "open bug: the Claude cloud approval calls a decline and a failed page the same failure (cloud_approval.rs End::Failed)"]
fn a_decline_is_not_a_failure_and_a_failed_page_says_why() {
    let declined = events(fake(DECLINED, Duration::from_secs(30)));
    let failed = events(fake(PAGE_FAILED, Duration::from_secs(30)));
    assert_ne!(declined, failed, "a decline and a failed page end the same way");
    assert!(
        format!("{failed:?}").contains("500"),
        "the failed page's end keeps why: {failed:?}"
    );
}
