# Hot reload for UI work

This page is for people and coding agents who change the desktop app's views and widgets.
Hot reload patches the running UI gallery, or the running app, when you save a Rust file.
The window keeps its state, and the change shows in about 5 to 10 seconds.
A rebuild and relaunch of the gallery takes about 16 seconds and loses the window's state.
In the app, a patch takes longer (see [The app](#the-app)).

## Run it

Run the gallery through `ui-hot`, from the repository root:

```sh
apps/desktop/scripts/ui-hot
```

The gallery is `crates/nexus-desktop-gallery`.
The first run builds the Dioxus CLI (`dx`) into `~/.cache/nexus-ui-hot`, once.
The first gallery build takes as long as a clean debug build, because `dx` builds into its own target folder.
After that, save a file and watch the log for `Hot-patching: ... took`.
Press `r` in the `dx` terminal to rebuild and restart when a patch is not enough.

## What a patch can change

A patch can change the body of a function, in the gallery and in the workspace crates it uses, such as
`nexus-desktop-ui`:

- a widget's code, and every function it calls;
- a colour, size, space, text or layout;
- a new function that the changed code calls.

GPUI runs every view's `render` through the patch table, so a patched view draws again at once.
Cached views draw again too.

These changes need a restart (`r`):

- a struct's or enum's fields, of a view or of anything a view holds;
- `main`, and code that runs once at start, such as action bindings and globals;
- a dependency outside the workspace, `Cargo.toml` and assets.

A patch never checks a struct's layout.
If a struct gains a field, old state goes through the new code and the view reads the wrong bytes.
Restart after you change a struct.

A compile error leaves the window on the old code.
`dx` prints the error, and the next good save patches as usual.

## The app

Run the app through `ui-hot app`, from the repository root (Linux only):

```sh
apps/desktop/scripts/ui-hot app
```

The app runs in folders of its own, in `~/.cache/nexus-ui-hot/app` (set `UI_HOT_APP_HOME` to move them).
It never reads or writes your own Nexus data, and it does not hand its launch to your running Nexus.
Sign in once there. The folders keep the sign-in for the next run.

The first build takes as long as a clean debug build. A restart after that takes about a minute.
On a machine that other builds shared, these edits took this long from save to window:

| Edit | Save to window |
| --- | --- |
| A label in `src/workspace/sign_in_view.rs` | 34 s |
| A padding in the same file | 26 s |
| A colour in `palette::current` (`crates/nexus-desktop-ui`) | 132 s |

An edit in the app's own code compiles only the app's library.
An edit in a shared crate also compiles the workspace crates that use it, about twenty for `nexus-desktop-ui`.
Each patch holds every change since the app started.
So after an edit to a shared crate, each later patch compiles those crates again: a label then took 140 s.
Press `r` to restart and get the fast patches back.

Some changes do not show until a restart, in addition to the ones above:

- a palette colour: the app reads the palette into a global (`Theme`) once, at start;
- a value that a view keeps in its state;
- a `thread_local!` value: each patch starts with a fresh one.

## How it works

The `hot-reload` feature of `nexus-desktop-ui` turns on GPUI's own `hot-reload` feature (`vendor/gpui-pre`).
`ui-hot` turns it on from the command line, so the gallery needs no feature of its own.
GPUI then connects to `dx` at start and routes each view's `render` through Dioxus's
[Subsecond](https://docs.rs/subsecond) table of patched functions.
When you save, `dx` compiles the changed crates again, links only the changed code into a small library, and sends
the new table to the gallery.
GPUI loads the library between frames and draws every window again.

GPUI only turns the feature on in a build with debug assertions.
A release build ignores it, so it cannot ship.

`ui-hot` builds `dx` 0.7.12 with two fixes (`scripts/ui-hot-dx.patch`).
The first comes from Dioxus's main branch. Without it, an edit to `nexus-desktop-ui` fails to patch, because
workspace crates outside the gallery use it.
The second is ours. Without it, an edit to the app's library patches nothing: `dx` compiles and links only the
binary of the package it runs, and the app's code is in its library.
Remove the patch when a `dioxus-cli` 0.7 release has both fixes.

The app is a library that `src/main.rs` runs.
A binary crate's `thread_local!` values use a thread-local model that a patch library cannot hold.
In a binary, `mold` reports `relocation R_X86_64_TPOFF32 ... can not be used when making a shared object`.

GPUI's hot reload client reads messages of up to 256 MiB (`vendor/README.md`).
The app's table of patched functions is about 17 MiB, past the 16 MiB default.

`ui-hot` also turns on incremental builds and turns off sccache, which refuses them.
A patch then compiles only what changed in each crate.

On Linux, `ui-hot` sets `GLIBC_TUNABLES=glibc.rtld.optional_static_tls=1048576`.
Each patch library takes some of glibc's static thread-local storage, and the default room holds about two patches.
Without the setting, the third patch fails to load and the window keeps the old code.
GPUI then logs `cannot allocate memory in static TLS block`.

## Limits

- Tested on Linux (X11) only. macOS and Windows are untested.
- An edit to `nexus-desktop-ui` compiles that crate and the gallery again. It takes longer than an edit to the gallery.
- App mode runs on Linux only: on macOS and Windows the app's folders do not follow `XDG_*`.
- The times above come from a machine that other builds shared.
