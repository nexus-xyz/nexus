# The GPUI app in a sandbox

Read this only when the person asks for the GPUI app (`apps/desktop`). Everything here needs `--shell gpui` on `up`,
or `NEXUS_SANDBOX_SHELL=gpui`. A sandbox remembers its app: later commands need no flag.

## Start one

```sh
nexus-sandbox up inbox-e2e --shell gpui --project ~/code/nexus           # the dev build, headless
nexus-sandbox up p4 --shell gpui --app target/fast/nexus-desktop-gpui    # your worktree's build
nexus-sandbox up demo --shell gpui --window                              # in a window the person can use
nexus-sandbox up ui --shell gpui --screen xvfb --app target/debug/nexus-desktop-gpui  # no display: a cloud machine
```

- The default build is the dev build (`gpui-dev`), pinned to the build number at `up`. A later dev build does not
  change a running sandbox; `restart` keeps the pinned build too. Run `down` and `up` to take a newer one.
- To test your branch, build it (`cargo build --locked --profile fast -p nexus-desktop-gpui`) and pass `--app`.
  For `tree`, `action`, `keys`, `type` and `click`, build without `--profile`: only debug builds have the debug
  driver.
- `--env KEY=VALUE` sets a variable for the app. For example, `NEXUS_OPEN_PAGE=code/new` opens a view at start (see
  `open_page` in `crates/nexus-desktop-services/src/config.rs`).
- `--project` needs a build with the `add_project` outside tool (#1031). Without it, add the project in a window.
- `--project` and `project` also trust the project in the sandbox's store. Without trust, sessions there cannot
  message each other or start subsessions (`project_untrusted`). Pass `--untrusted` to test that refusal.

## What a sandbox takes from the person

- The Nexus sign-in for the app's Gateway: one entry of `vault.json`, copied 0600.
- Each Claude and Codex plan account, as a `.link` to the person's folder. No login is copied.
- The account choices, this build's settings and the run-here or Cloud choice.
- The `nexus` CLI's config, so `nexus` works in the sandbox without a login.

It writes none of the person's files. HOME stays the person's. `--no-sign-in` starts signed out and imports nothing.
A GPUI sandbox is a new device for the account. Start sessions with `"worktree": true`; their worktrees are in
`~/nexus-worktrees`.

## Drive it

| Command | What it does |
| --- | --- |
| `call NAME tools` | The outside-access tools this build offers |
| `call NAME TOOL '{json}'` | One tool: `list_sessions`, `start_session`, `send_message`, `show_session`, `stop_session`, `name_session`, `add_project`, `list_schedules`, `pause_schedule` |
| `exec NAME -- CMD...` | Run a command aimed at the sandbox: `nexus sessions list`, `nexus app do ...` |
| `env NAME` | `export` lines for `NEXUS_CONFIG` and `NEXUS_DESKTOP_SOCKET` |
| `shot NAME [OUT.png]` | Screenshot the sandbox's screen; prints the path |
| `tree NAME` | The front window's accessibility tree (debug builds) |
| `action NAME [ACTION] ['{json}']` | Dispatch a GPUI action, or list them (debug builds) |
| `keys NAME 'tab ctrl-a'` | Press keys in the app (debug builds) |
| `type NAME 'text'` | Type into the focused field (debug builds) |
| `click NAME X Y` | Left-click at X Y of the window, in logical pixels (debug builds) |

`project`, `logs`, `restart`, `view`, `hide`, `list` and `down` work as for the Electron app.

A session started over outside access does not come to the front of the window. Open it with the app actions:
`call NAME do_app_action '{"id":"session.open","args":{"session_id":"t_..."}}'`. `find_app_action` lists the
others, such as `window.read` and `side_pane.toggle`.

Outside access is pre-approved for the `nexus CLI` client, and for `nexus CLI in a session`. No Allow prompt appears,
and the person's own CLI token is never touched. `start_session` answers the session id. `show_session` gives its
latest turns and status, so poll it rather than wait on a screenshot.

## Screenshot a view on a machine with no display

1. Install the tools once: `sudo apt-get install xvfb xauth dbus imagemagick mesa-vulkan-drivers`. Mesa's
   lavapipe draws the app on the CPU.
2. Build a debug app: `cargo build --locked -p nexus-desktop-gpui`. Only debug builds have the driver.
3. Start it signed out, with the local workspace offered:
   `nexus-sandbox up ui --shell gpui --screen xvfb --no-sign-in --app target/debug/nexus-desktop-gpui --env NEXUS_BYO_PROVIDERS=1`.
   Signed out, `up` returns at the app's first frame.
4. Take a `shot`, then `click` "Continue without an account". `tree` names the buttons but gives no bounds, so take
   the point from the shot. Subtract the window's top-left corner: the window does not fill the screen.
5. Go to the view with `action`, `keys` and `click`, then `nexus-sandbox shot ui .nexus/artifacts/view.png`.
   Open the PNG and look at it before you claim a result.
6. `nexus-sandbox down ui --purge`.

## Limits

- A KWin screen needs KWin 6 (`kwin_wayland`), and its `shot` needs `spectacle`. An Xvfb screen needs `xvfb-run`,
  `Xvfb` and `xauth`, and its `shot` needs ImageMagick's `import`.
- `keys`, `type` and `click` go through the app's own event dispatch, never the system's input devices. They need a
  debug build. `click` takes window coordinates; a `shot` shows the whole screen, so subtract the window's corner.
- No app action opens or closes a transcript fold (a message group, a tool row). On a fast build, test fold expand,
  scroll and row open in `view`. On a debug build, `action NAME --list` may show a GPUI action that does it.
- Separate sandboxes share nothing but the person's accounts. One GPUI sandbox measured 2.2 GB RSS on 2026-12-10.
