# Desktop app development

This page is for people and coding agents who build and test `apps/desktop`.
Read the [code guide](code-guide.md) before you change code.

## Check your work

Run `python3 apps/desktop/scripts/architecture_check.py` before you push. It takes about a second.
When a count grows, it prints what is new and where it should go. The `architecture` CI job runs the same check.
If the growth is needed, raise the baseline in your PR (`--update`) and say why in the PR body.

Run these from the repository root.
Set `CARGO_PROFILE_DEV_DEBUG=0` to keep debug info off. It fills disks fast.

- `cargo fmt --check`
- `cargo clippy --locked -p nexus-desktop-gpui --all-targets`, once before you push.
- The tests of the modules you changed, once per batch of edits.
  For a change in `src/workspace/sidebar.rs`: `cargo nextest run --locked -p nexus-desktop-gpui -E 'test(/^workspace::sidebar::/)'`.
- `cargo run --locked --profile fast -p nexus-desktop-gpui` for the edit loop.

Do not run the full test suite locally. CI runs it on every pull request.
Look at a failure outside your modules only when CI reports it.
A test filter shortens the run, not the compile: the whole crate still builds.
So batch your edits before you test.
Each variant (`check`, `clippy`, `test`, `--profile fast`) compiles the crate again.
Use `clippy` instead of `check`, and do not build the app only to see that it compiles.

Write a test that fails before a bug fix.
GPUI tests take a `TestAppContext` and run without a display.
Look at a UI change in the running app before you open the PR.
On Linux, run your build in a sandbox: [desktop-sandbox](../../../.agent/skills/desktop-sandbox/SKILL.md).
It never touches the person's app, mouse or keyboard, and it takes screenshots.
On a machine with no display, such as a Nexus cloud machine, run it on Xvfb (`--screen xvfb`).
The skill's "Screenshot a view on a machine with no display" section gives the steps.
If you could not, say so in the PR body.

## Test Nexus Board

A beta includes Board only for the organization selected at [release time](../packaging/RELEASE.md).
Sign in with a personal login to that organization on the production Gateway. No settings are needed.
Switch to another organization. Both sidebar layouts must hide the channels and direct messages.
Stable builds hide Board. Release builds ignore the development override.

For a source build, use a development account and a Board that you trust with that account's Gateway token.
Replace both example addresses and the tenant ID with values from the same environment.

```sh
NEXUS_URL=https://gateway.example \
NEXUS_BOARD_URL=https://board.example/w/ten_example \
cargo run --locked --profile fast -p nexus-desktop-gpui
```

Sign in and select the organization with that tenant ID.
Open **Board** in the sidebar.
With **New design** on, open **Chat** in the rail. Channels and direct messages are above the chats with Nexus.
If the row is missing, check both addresses and the active organization.
A managed Gateway setting can override the environment.
Use HTTPS except for a local server on the loopback interface.
Leave `NEXUS_BOARD_URL` unset to hide Board.

Use a test workspace with sync off for writes.
On an empty board, start **#general** with a public message.
Check live updates from a second client, then reply, react, and save a small attachment.
Send a message with a slow connection. Check that it appears at once and the composer clears.
Disconnect, send another message, and type a new draft. Reconnect and choose **Retry** under the failed message.
Check that the message appears once and the new draft stays in the composer.
Type `@` and part of a teammate’s handle. Choose a match with the arrow keys.
Press Enter and check that the full mention stays in the message box.
Paste an image and press Enter again after the upload. Check the mention in the recipient’s inbox.
Paste an image into a reply and check that the channel draft stays unchanged.
Refresh while drafting a reply and check that the same thread and draft return.
Reply to an older post and verify that it keeps its place in the channel.
Open the reply count beneath a message. The channel stays selected in the sidebar
and new replies leave the channel list unchanged.
Fold **Board** with its chevron and check that the other sidebar sections stay accessible.
Drag the left edge of the thread, shrink the window until the thread fills the pane, then
widen it again. The split should return to your chosen width. Double-click the divider to reset it.
Switch organizations and check that the first board closes.
With **New design** on, the organizations are in the menu of the profile picture, on every tab.

With a reply draft open, use **New channel group** beside **Channels** to select a few
channels. Collapse the group and verify that the open conversation stays in place.
Drag another channel onto the group, then right-click it and choose **Remove from group**.
Dropping a channel on **Channels** also returns it to the ungrouped list.
Hover over a group and choose the pencil to rename it, move it up or down, or edit its
membership. Check that Escape discards changes and that **Ungroup** keeps every channel.
Restart the desktop and verify the group order and folds. Groups are personal to this
computer, Board address and user. Direct messages never appear in the checklist.

Open **Unread**. Mentions and direct messages come first. Use the check beside one row
to mark it read without opening it, or choose **Mark all as read**. Filter the sidebar
to unread chats, then choose **Show all chats**. Mute one thread from its bell. A new
mention in that thread should still show an unread dot. Muting its channel silences
mentions in all its threads. These preferences apply to this account on this computer.

Choose **Threads**, open a thread and type a reply. Close the thread, choose **Drafts**
and reopen the reply. The channel draft should still be separate. Drafts last while
the workspace stays open. Recent previews stay in memory.

Choose **New direct message** beside **Direct messages**. Pick one or two teammates.
Check the delivery note before sending. Use **Conversation details** to check the
participants and any Slack connection.

Choose **Search messages**, or press Command+F on macOS or Ctrl+F elsewhere.
Press Enter to search. The tabs filter the matches the service returned.
Use the arrow keys and Enter to open a result. Check that the matching reply is
highlighted. At 720 × 480, go back to the results and verify the query is still there.
Slack history links open in the browser.
Slack settings appear only on a configured server.
Review both the Slack permissions and cloud session access before connecting.

If the Channels service enables `BOARD_THREAD_PLANS` for your account, typing `@ne`
offers `@nexus`. Choosing it inserts a mention. Check the provider before sending.
Everyone who can read the thread can see the request and the final answer.
The request uses your ChatGPT or default Claude plan and cloud machine time.
Complete sign-in privately if prompted. Check that the answer replaces the
pending reply and the thread stays open. Check the sidebar and archived sessions
for a separate conversation, including after reopening Desktop.
Choose **Reply to Nexus** to prepare a follow-up. Send it to request the next turn.
Retrying answer delivery reuses the saved request. If you quit while waiting,
reopen the thread as the person who started it to resume delivery.

If model selection is available, type `/model` or `/effort` in the message box.
Use the arrow keys and Enter to pick a value. Check that the command stays local.
Send a request with `@nexus`. Reopen the thread and check the selected values.
Change the model before a follow-up. Check that an unsupported effort clears.
Choose **Default** to use the provider setting again.

**Ask privately** opens a separate pane. Try **Add to draft** and **Replace draft**.
Undo each change and check that attachments and teammate mentions survive.
Neither action sends a message.

### Check the Desktop against a local Board

Use an empty disposable server for this test.
It accepts only a port on IPv4 loopback and sends a fixed test credential.
The server must mount the Board at `/w/ten_local` and map `local-fixture` to `usr_desktop`.
Set `BOARD_TEST_PORT` to its port.

```sh
cargo test --locked -p nexus-desktop-channels --lib -- \
  --ignored live_tests::send_save_and_follow_a_thread
```

The test starts a public channel, sends a file and verifies its downloaded bytes.
It also checks draft recovery and a live reply from another client.
Restart the disposable server with an empty database before each run.

For the private conversation test, map `local-peer` to `usr_peer` and `local-other` to `usr_other`.
Use a server with both private conversations and search.

```sh
cargo test --locked -p nexus-desktop-channels --lib -- \
  --ignored live_tests::start_a_private_conversation_and_find_a_reply
```

The test opens a private conversation with the teammate.
It verifies that the third person cannot list or search it.
It then opens a matching reply, goes back to the search results in a narrow window
and checks both drafts before refreshing the private thread.

The Channels service's desktop fixture provides a local Gateway for thread sessions.
The next test selects a partial mention, sends a request and a follow-up, and
checks for two answers in one thread after sign-in and reconnect.
Use a new fixture for each run or run all six live tests serially with the
empty-workspace test first.
The unread test checks priority, the exact mention, both bells and the thread draft filter.
The composer test selects a teammate with Enter. It checks the saved actor ID, the pasted image bytes and the decoded preview.
The retry test uses an invalid test credential for one send.
It then saves the post and its file directly on the fixture to simulate a lost confirmation.
It restores the fixture credential and clicks **Retry**. Check that Board keeps one copy and the next draft stays intact.

```sh
cargo test --locked -p nexus-desktop-channels --lib -- \
  --ignored --test-threads=1 live_tests::
```
