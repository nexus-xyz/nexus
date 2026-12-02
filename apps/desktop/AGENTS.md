# Agent guide: desktop app

This is the native desktop app, built on GPUI.
Read this before you change code in `apps/desktop`.
It says where code goes, how state moves, how to keep frames cheap and how to check your work.
[ARCHITECTURE.md](ARCHITECTURE.md) explains today's shape and the target shape.
[README.md](README.md) covers install, run, measure and package.
When a rule does not fit your change, follow its reason and say why in the PR body.

## Where things are

- `src/workspace/`: the window. `Workspace` (`workspace/mod.rs`) is the root view.
- `src/workspace/overlay.rs`: the one `Option<Overlay>` for menus and dialogs.
- `src/pages/`: native Settings and account pages.
- `src/side/`: the side pane tools (browser, terminals, files, changes).
- `src/web/`: the embedded browser (CEF).
- `src/gateway.rs` and `src/backend.rs`: Gateway calls and the events they send back.
- `src/code.rs` and `src/code_run.rs`: Code sessions.
- `src/motion.rs` and `src/motion/`: animation helpers.
- `src/services/wakeups.rs`: poll pacing. `src/services/watchdog.rs`: the UI stall log.
- `crates/`: shared crates such as `nexus-client`, `nexus-workbench` and `nexus-host`.
  The `nexus` CLI uses them too.

## Where new code goes

- Give a new feature its own view and model. Never add its state as fields on `Workspace`.
- Put a rule with no UI in a plain function with unit tests. Sorting, grouping, labels and parsing are rules.
- Split a file when a new part appears, not by line count.
  Move a large inline `mod tests` to a sibling `*_tests.rs` file.
- Reuse `motion::` helpers before you write an animation.
- Reuse `MenuTrigger::menu_trigger` (`workspace/code_dock.rs`) for a menu trigger.
- Search before you add a formatter. `usd` and `compact` already exist in several places.
- Name a Gateway path once, in the client. Do not write a new `"/v1/` literal in a view.
- Read a `NEXUS_*` setting in one place. Do not add a new `std::env::var("NEXUS_...")` call in a view.

## State and data flow

- One state has one owner. Change it through one function.
  Add a new scoped field to the transition that resets it, such as `leave_org` (`workspace/org_scope.rs`).
- Model one-of-many state as an enum, not as several `bool` or `Option` fields.
- Notify the smallest view that changed. A `cx.notify()` on `Workspace` redraws the whole window.
- Give fast-changing state its own small view. A streamed answer, a timer and a spinner are examples.
- Say what changed with a typed event (`EventEmitter`, `cx.subscribe`).
  Keep the `Subscription` in a field.
- Keep a spawned `Task` in a field, or detach it and log its error.
  A dropped task stops its work.

## Render rules

1. `render` only builds elements. Do not call `cx.spawn`, `cx.new`, `cx.observe` or `cx.defer` in it.
2. Do no heavy work in `render`. No sorting of a whole list, file IO or JSON parsing.
   Compute when the data changes, keep the result and read it.
3. Use `uniform_list` or `list` for a list that can pass about 50 rows.
4. Cap a looping animation with `.with_max_fps(30.)`. A `motion::` helper already does this.
5. Nothing moves while the app is idle. A state that waits for the person uses a still mark.
6. Run a polling timer only while its result is on screen. Pace it with `wakeups::pace`.
7. Run slow work on the background executor. Send the result back with `this.update(..)`.

`motion/loops_capped.rs` is a test that fails on an uncapped loop.

## GPUI traps

- A menu closes on a mouse down outside it. A trigger that toggles on click then reopens it.
  Use `menu_trigger`, which acts on mouse down.
- Use the closure's own `cx` inside an `update` closure. Updating an entity twice at once panics.
- Do not write `let _ =` on a `Result`. Log the error.
- In tests, use GPUI timers, not `smol::Timer`. `run_until_parked` cannot see other timers.

## Check your work

Run these from the repository root.
Set `CARGO_PROFILE_DEV_DEBUG=0` to keep debug info off. It fills disks fast.

- `cargo fmt --check`
- `cargo clippy --locked -p nexus-desktop-gpui --all-targets`
- `cargo nextest run --locked -p nexus-desktop-gpui`
- `cargo run --locked --profile fast -p nexus-desktop-gpui` for the edit loop.

Write a test that fails before a bug fix.
GPUI tests take a `TestAppContext` and run without a display.
Look at a UI change in the running app before you open the PR.
If you could not, say so in the PR body.
