# Nexus in the browser (`nexus-web-gpui`)

The desktop app is drawn with GPUI, a Rust UI framework. GPUI also runs in a browser: the app is compiled to
WebAssembly and GPUI paints the whole page into one `<canvas>` with WebGPU, or WebGL2 when the browser has no WebGPU.
This crate is the first step toward one codebase for Desktop and the web: the same framework, components (gpui-kit),
fonts and colors as Desktop, running as nexus.inc's signed-in workspace (`nexus.inc/<org>`, `nexus.inc/<org>/sessions/<id>`).

It is early. Today it does chats, the Code sessions that run on cloud machines, the organization's Channels, and the
conversation with the Assistant. The sidebar lists them, one opens with its messages, and a message streams its answer from Gateway. Everything else in
Desktop is not here yet ("Code sessions" and "What is left" below).

Opened on its own, with no nexus.inc session, the bundle shows a sign-in screen. "Look around with sample sessions"
shows the interface with made-up chats and a written answer, no account needed. "Build and run" below opens it this
way.

## How it fits with nexus.inc

```text
browser ── nexus.inc/<org>/... ─────────── nexus.inc web app (Next.js)
              │  sign-in, onboarding,          • signed out? sends you to /app/sign-in, then back
              │  sign-out stay Next.js pages   • serves the page that loads the bundle
              │                                • /app/gpui-bundle/* → this bundle's static host
              │
              ├─ POST /app/api/session ─────── nexus.inc trades its session cookie for a Gateway token
              ├─ /app/api/board/<id>/* ─────── nexus.inc forwards to the organization's Board (Channels)
              ├─ /app/api/agent* ───────────── nexus.inc asks the Assistant, with the person's sign-in
              ├─ /v1/core ──────────────────── a WebSocket to Gateway: the chat list, chats, messages
              └─ POST /v1/chat/sessions ────── nexus.inc forwards /v1/* to Gateway
```

- **Served from nexus.inc, not its own domain.** Gateway answers browsers on nexus.inc's origin only (no CORS), and
  the session cookie belongs to nexus.inc. On that origin the app reuses both: no new sign-in flow, no Gateway change.
- **Sign-in, onboarding and sign-out stay in nexus.inc.** Those flows already exist there (Clerk or Better Auth,
  the onboarding pages, billing). Sign in opens `/app/sign-in?redirect_url=<this address>`, which comes back here.
  Sign out opens the page the boot data names (below). Away from nexus.inc (the link above) both go to nexus.inc.
  The app knows it is on nexus.inc's page by its `<meta name="nexus-base">` tag or its boot data, never by its host
  or path. So a preview or a local run of nexus.inc's web app signs in and out on its own origin.
- **One connection.** The chat list, the open chat and every message go over the core protocol
  (`docs/protocol`), with the clients Desktop shares: `nexus-protocol-client`, `nexus-session-store` and
  `nexus-view-models`. Gateway sends each change, so the app never polls. Three calls stay HTTP, because the protocol
  has none for them: a new chat (`POST /v1/chat/sessions`), who is signed in (`GET /v1/tenants/me`) and the people of
  the organization, for Channels (`GET /v1/presence`).
- **Channels are their own service, the Board.** The app talks to it with Desktop's client (`nexus-board-client`): its
  requests, and one feed of events. The page names the Board's address on its own origin, so the person's token goes
  only to nexus.inc, and only for the organization the address is of.
- **The Assistant answers through nexus.inc.** nexus.inc's server adds the person's sign-in and streams the answer back.
  The app sends no token, only the organization's name. `nexus_assistant::web` has the addresses.
- **A Gateway without the core protocol.** The app says "This server can't open Nexus on the web yet." and keeps trying.
  It opens by itself once the server has the protocol. There is no second path.
- **Boot data.** nexus.inc's page puts JSON in `<script id="nexus-boot" type="application/json">` (version 1, which
  only adds fields). The app reads `session` (where it trades the sign-in for a Gateway token), `signOut`, `core`
  (the core protocol's address, when it is not `/v1/core` on the page's origin), and `board` (a path on the page's
  origin that ends with the organization's id; without it there are no Channels), and `agent` (where nexus.inc serves the Assistant, on
  the page's origin; without it there is no Assistant) (`src/route.rs`, `Boot` and
  `Links`). A page with no boot data under a base path (an older page) signs out at `<base>/sign-out`.
- **Single-threaded.** Multithreaded WebAssembly needs nightly Rust and cross-origin isolation headers on the page.
  Single-threaded builds on the repo's pinned Rust and needs neither.
- **One account per address.** The switcher at the top of the sidebar reads the person's accounts (`GET /v1/orgs`). A
  pick goes to the other account's address, and the page loads for it (`src/accounts.rs`).
- **The app asks for notifications.** Gateway pushes none to an open browser. The app reads the unread count each minute
  and an open Inbox each five seconds, and nothing while the tab is out of sight (`src/inbox.rs`).
- **No code highlighting.** gpui-kit's `tree-sitter-languages` feature does not build for WebAssembly yet, so this
  crate depends on gpui-kit without it.

## Build and run

Once:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked   # the version Cargo.lock pins
```

Then:

```sh
apps/web/scripts/build.sh          # release bundle in apps/web/dist (14 MB, 3.3 MB with brotli)
apps/web/scripts/build.sh --dev    # faster, larger, readable panics
python3 -m http.server -d apps/web/dist 8765   # open http://127.0.0.1:8765
```

Served this way it has no nexus.inc session, so use "Look around with sample sessions". To try it signed in, run
nexus.inc's web app locally with `NEXUS_GPUI_WEB_URL=http://127.0.0.1:8765` and open a workspace, such as
`http://localhost:3000/<org>`.

## Addresses

Each chat has its own address, in nexus.inc's scheme: `<base>/<org>` for a new chat, `<base>/<org>/sessions/<id>` for
a chat, `<base>/<org>/board` for Channels as they were last open, `<base>/<org>/notifications` for the Inbox,
`<base>/<org>/settings/preferences` for Settings, and `<base>/<org>/agent` for the Assistant, with `?c=<id>` for one
conversation (`src/route.rs`). Opening a chat adds its address to the tab's history; Back, Forward and reload reopen it, and
the tab's title is the chat's. The sample chats use the org `preview`.

The page names the base: `<meta name="nexus-base" content="">` serves the app from the root (nexus.inc's scheme), a path
such as `/app/gpui` from that path. Only nexus.inc's page has the tag: the bundle's own `web/index.html` has none. A page under `/app/gpui` with no tag (an older page) keeps that base. Every path under the base must serve the same page, or a reload on a
chat's address finds nothing: `web/vercel.json` does this for the bundle's own host.

## In the browser

- Messages are Markdown, drawn with gpui-kit's `TextView`: select and copy (Ctrl or Cmd + C), links open in a new tab.
- Ctrl-, Cmd- or middle click on a chat opens it in a new tab.
- Enter sends and Shift + Enter starts a line. While an answer comes, Enter puts the message in line and Escape stops
  the answer. Each chat keeps its own unsent text, also over a reload or a new
  sign-in in the same tab (`src/composer.rs`). A message that the server does not have yet comes back to the composer,
  and what the person picked for the next session stays too: its project, model, reasoning and permissions.
- Tab moves between the composer and the sidebar's rows; Enter presses a row. Page Up, Page Down, Home and End scroll
  the open chat.
- A long chat lays out only the messages on screen (`src/transcript.rs`). It follows a growing answer only while the
  end shows.
- The gear at the sidebar's foot opens Settings, drawn with Desktop's pieces (`src/settings.rs`). The app draws one page
  so far, Preferences: the theme, "Reduce motion" and "Show replies", kept in this browser. nexus.inc's React pages
  keep the theme in the same place, so a pick there holds here, and the other way round. The list has every other page of
  Settings the person may see (`src/settings_pages.rs`), and those open nexus.inc's. At nexus.inc's root the gear opens
  nexus.inc's own Settings until nexus.inc hands `/settings/preferences` over in its boot data (`owns`), so no setting
  goes missing. The copy for screen readers names the page and the way in; it does not have the switches yet.
- The browser keeps its shortcuts and its zoom (Ctrl + wheel, pinch, Ctrl + plus). The app takes Ctrl+A and Ctrl+Z only
  in the composer, and Ctrl or Cmd + K everywhere.
- Under 640 px wide the window shows one column: the chat list, or the open chat with a way back. A home address
  opens on the list's column from the first frame; a chat's address on the chat.
- `/<org>/usage` shows the organization's totals for this UTC month, to a person who may see them (`src/usage.rs`). Any
  other page of the organization keeps its address and says that it is not here (`src/elsewhere.rs`).
- An address that names someone else's organization says "You don't have access to <org>", with links to the
  person's own workspace, the account picker and Sign out. A session that is not there says "Session not found" at the
  same address.
- Chinese, Japanese, Korean and emoji draw with the browser's fonts. Greek, Arabic, Hebrew, Thai, Devanagari,
  Bengali, Tamil, rarer Latin and Cyrillic letters, arrows and symbols draw with Noto fallback fonts. The app fetches
  each one the first time a page shows one of its characters (`src/fonts.rs`).
- Arabic and Hebrew join and read right to left within a line. A message whose first letter is right to left aligns
  right, as `dir="auto"` does in a browser (`src/direction.rs`). The whole message follows its first letter: GPUI Kit's
  Markdown view has no direction per paragraph yet.
- GPUI Kit's icons (the code block's Copy, for one) are built into the bundle.
- An answer goes on in Nexus, whoever watches: after another chat, a reload, sleep or a lost network, the app shows
  the rest. A lost connection comes back by itself, and the app says so only when it takes a while (`src/health.rs`).
- A new chat may search the web when its organization allows it, as on Desktop. The organization's connectors work in
  every chat by themselves. Neither has a button in the composer.
- Ctrl + K (Cmd + K on a Mac), or the button in the head, opens the search (`src/search.rs`). It finds sessions,
  actions, and what `GET /v1/search` finds: words in chats, people, teams, artifacts and models. A session opens in the
  app, and the rest opens on nexus.inc in a new tab. Settings and commands of Desktop's palette are not in it yet.
- `/` in a chat lists the person's skills and their organization's. Arrows and Enter, Tab or a press pick one, and its
  name goes into the message (`src/skills.rs`). There is no `@`: a Desktop chat has none either.
- A message that did not go out returns to the composer. A failed answer offers "Try again".
- Screen readers and the browser's find read a hidden text copy of the window (`src/a11y.rs`): the chat list as links,
  the open chat as a log that announces each finished answer. GPUI's web platform has no accessibility output yet.

## Channels

Desktop's own screens (`nexus-desktop-channels`), in the places Desktop gives them: the Board row and the channel list
in the sidebar, the channel's name in the head, and its messages where the chat is. Reading, writing, threads,
reactions, direct messages, files, search, groups and unread marks work as in Desktop (`src/channels.rs`).

- The groups, the marks of what is read, and the width of the thread are kept in this browser. Desktop keeps its own.
- Escape goes back to the chat, which kept its place.
- "Start session" on a message opens a new session with the message as a quote.

Left out: the private Nexus pane beside a channel, which runs on code that does not build for the browser yet, and an
address for each channel.

## The Assistant

Desktop's own thread (`nexus-desktop-assistant`) and rules (`nexus-assistant`): `src/assistant.rs` holds one
conversation and makes its calls. Its row is the first in the sidebar (`src/assistant_place.rs`).

- An answer comes word by word. It goes on while the person is in a chat, and Stop ends it on the server too.
- A question that did not go out can be asked again. While nothing answers, it is asked again by itself.
- A change that waits for the person can be approved, declined or edited in the thread.
- The model's picker, `/` for skills and `@` for context are Desktop's (`thread_composer`).
- The morning brief opens the thread, and a watch that Nexus proposes can be kept.
- Starters, quick replies, the first open, and the cards for connecting an account and for coding sessions work.

Left out so far: reactions, the list of watches, text cards and voice.
The list of watches, what the Assistant remembers, the vault and the rest of its settings are on nexus.inc's own pages.

## Code sessions

A session on a cloud machine shows under its project and opens with Desktop's own views
(`nexus-desktop-transcript`): the transcript, the permission, question and plan cards, and the to-do bar. A session on
someone's computer never shows (`Cloud::listed`).

- A card offers what the server lists for the request, and no more. The protocol has no "Always allow" yet, so there
  is none here.
- The dock says "Starting a machine" while the machine comes up. A machine that sleeps and one that is offline look the
  same to the protocol, so one sentence covers both.
- Rewind is beside Copy under each of the person's messages. It asks first. Then the message is back in the composer,
  without its images: the server gives none back. Files stay as they are.
- A session's menu in the sidebar ends it, after a question. An ended session can be read, and a line says so in the
  composer's place.
- A session that was snoozed or settled has "Unsnooze" or "Keep in list" in the same menu. A machine that sleeps has no
  button: the protocol has no call for it, and a message wakes it.
- A server that lists no projects gets every session under General.
- A new session is a chat until the person picks a project under the composer, or presses "+" on one in the sidebar
  (`src/start.rs`). In a project, the first message goes to Gateway with `createSession`, and starts a Code session on
  a cloud machine of its own. The project stays picked for the next one. Both show only when Gateway offers Code
  sessions and the person has a project.

Left out, because what each one needs is not in the browser. A control that could not work is not drawn:

- **The side pane:** it has Changes, against the base branch or the last commit, Files, to read, and Terminal, one shell
  on the session's machine. Not in Changes: one turn's or one commit's changes, the commit box, the path filter, find
  and comments on lines. It reads the diffs of 100 files, then says that it is cut short. Not in Files: editing, more
  than one open file, pictures and documents, each file type's own icon, and files that were deleted. Not in Terminal:
  more than one shell, a way to close one other than `exit`, the agent's shared commands, and Add to Chat. The browser
  keeps some keys for itself, such as Ctrl+W. Not here: dragging the pane's edge, Git, "Open in Changes", opening a file
  from its name, a sub-agent's own page, a click on a watched command, and Run on a shell block.
- **Starting work:** fast mode and who pays for a new Code session, images in its first message, the search in the project menu, a project's own menu, "Implement in a new session", fork, compare and
  handoff.
- **Changing a session:** fast mode, pinned models, Restore, Edit, Snooze and Settle.
- **In the transcript:** find, the overview at the edge, the prompt pinned at the top, code highlighting, batches of
  subsession results, file and artifact cards in a sent message, and what a turn cost.
- **In the dock:** edit and reorder for messages that wait, the usage limit row, "Move to background", secret requests,
  and "Allow always".
- **In the sidebar:** pull request marks, the card on hover, and dragging a session.

## Loading

The page loads one script, `boot.js`. It names the content-hashed glue and WebAssembly under `assets/`.

- **Caching.** `vercel.json` caches `assets/*` for a year (`immutable`): a new build has new names. `index.html` and
  `boot.js` revalidate on every load, so a release reaches people on their next reload.
- **Downloads at once.** `index.html` preloads the glue and starts the WebAssembly download itself. A page without that
  script leaves it to `boot.js`, before it imports the glue. The WebAssembly has no `rel="preload"`: Safari downloads a
  preloaded file again when a script fetches it. The browser compiles the WebAssembly while it streams in
  (`instantiateStreaming`, which needs the `application/wasm` content type).
- **One steady frame.** The page draws the workspace's empty frame (`#nexus-shell`) before any script runs. The app's
  first frame is the same frame (`Phase::Starting` in `app.rs`), so nothing jumps or flashes. Under 640 px wide,
  `boot.js` shows the chat list's empty column on a home address (`data-list`), as the app's first frame does.
- **Failures.** `boot.js` shows a panel with a Reload button when the bundle can't load (offline, say), when the browser
  has neither WebGPU nor WebGL2, when the browser takes the graphics card away, or after a panic (`lib.rs` reports it).
- **Size.** `profile.web` (root `Cargo.toml`) builds with fat LTO, one codegen unit and `opt-level = "s"`. Measured
  on this bundle: fat LTO saves 3% of the brotli download over thin LTO; `"z"` saves 11% more but costs about 45% more
  CPU per frame. `wasm-opt` shrinks the raw file but grows the brotli one by 4%, so the build skips it. GPUI's image
  decoders on the web are PNG, JPEG, GIF and WebP only (`vendor/gpui/Cargo.toml`).
- **Fallback fonts.** Not part of the first load. `fonts/` holds Noto cut to a few Unicode blocks each (9 to 72 KB with
  brotli), named by content hash. `fonts/fonts.txt` lists what each covers. `scripts/subset-fonts.sh` makes both from
  a pinned Noto commit; `build.sh` copies them to `assets/fonts/`.

Tests (how a failed call reads) run natively: `cargo test -p nexus-web-gpui`. CI runs them in
`.github/workflows/crates.yml`. `.github/workflows/web.yml` lints the WebAssembly build, and builds the bundle on a push
to `main`.

## Files

| File | What it is |
| --- | --- |
| `src/lib.rs` | Starts GPUI's web platform, loads the fonts, opens the window, reports panics to the page. |
| `src/app.rs` | The one view and its state: the sign-in, and what the window shows. |
| `src/cloud.rs` | The connection, the chat list, and the chats opened last. |
| `src/conversation.rs` | One live chat: its stored events, the answer that streams, what the person sent. |
| `src/lines.rs` | A chat's events as the lines the transcript shows. |
| `src/outbox.rs` | Messages on their way to Nexus. |
| `src/health.rs` | What to say while Nexus is out of reach. |
| `src/chat.rs` | The open chat and its composer, drawn with Desktop's `nexus_desktop_ui::chat_message`, `composer_parts` and `composer_strip`. |
| `src/model_menu.rs` | The composer's model picker: the chip, and its menu with a search. For a Code session it has the reasoning and the permissions too. |
| `src/cloud/settings.rs` | What a session runs with, what there is to pick, and `configureSession`. |
| `src/images.rs` | Images and data files in a chat's message: pasted, dropped or picked, shown as cards over the text, and uploaded before the message goes. |
| `src/paste.rs` | Paste from the composer's menu, and what the app says when the browser refuses it. |
| `src/composer.rs` | The message field, and each chat's unsent text. |
| `src/code/` | An open Code session: its log as Desktop's rows (`log.rs`, `rows.rs`), its cards and what they send (`cards.rs`, `asks.rs`). |
| `src/queue.rs` | Stop, Queue and the messages that wait, while an answer comes. |
| `src/transcript.rs` | The open chat's messages as a list, and the reader's place in it. |
| `src/shell.rs` | Desktop's frame, head and sidebar, from `nexus-desktop-sidebar` and `nexus-desktop-ui`, with the cloud chats. |
| `src/chat_list.rs` | The chats in the sidebar, the archive, and each row's menu. |
| `src/session_rows.rs` | A project in the sidebar with its Code sessions. |
| `src/inbox.rs` | The Inbox: its row and count, when it reads, marks, and the page a row opens. |
| `src/channels.rs` | Channels: when they are offered, how they open and close, and who is signed in to them. |
| `src/assistant.rs` | The conversation with the Assistant: what it holds, its calls, its composer. |
| `src/assistant_place.rs` | The Assistant in the window: its row, its address, New conversation. |
| `src/start.rs` | Starting a Code session: the project and the machine under a new chat's composer. |
| `src/a11y.rs` | The hidden text copy for screen readers and find. |
| `src/fonts.rs` | Fetches a fallback font the first time GPUI reports a character no loaded font has. |
| `src/direction.rs` | Which way a message reads: right-to-left messages align right. |
| `src/mac_keys.rs` | The editing keys of a Mac, which a browser build of GPUI Kit lacks. |
| `src/notice.rs` | The sentences for failures. |
| `src/route.rs` | The app's addresses: parse and build them under the page's base path. |
| `src/browser.rs` | The page's address and history (WebAssembly only). |
| `src/gateway.rs` | The nexus.inc session token, and the three HTTP calls, over the browser's `fetch`. |
| `src/samples.rs` | The sample chats. |
| `src/platform.rs` | The browser as the ui's platform: no local machine, CEF or microphone (WebAssembly only). |
| `src/saved.rs` | The ui's choices (zoom, chat width, language, ...) in the page's `localStorage`. |
| `qa/` | Scripted runs of the built app in a browser, against a fake Gateway (`qa/README.md`). |
| `web/` | `index.html`, `boot.js` and the static host's `vercel.json`. `build.sh` fills in the hashed names. |
| `fonts/` | The fallback fonts, their list (`fonts.txt`) and their licence (SIL OFL 1.1). |

## What is left for one codebase

Each item below moves code from "Desktop only" to "shared". Items 1 and 2 are done.

1. **Done: the Gateway client is shared.** `crates/nexus-client-core` holds the paths, answer types, errors, the SSE
   decoder and the chat calls, with the transport behind its `Http` trait. `nexus-client` implements it with reqwest
   for Desktop and the CLI; `gateway.rs` here implements it with `fetch`. Only nexus.inc's session stays web-only.
2. **Done: the shared UI crate builds for WebAssembly.** Plain values (chat width, panel motion, the title bar's
   double click) moved to `crates/nexus-desktop-values`. On WebAssembly, `nexus-desktop-ui` leaves out its Code
   session modules (machine status, workbench rows), which need `nexus-remote` and `nexus-workbench`. This crate uses
   Desktop's palette, tokens and buttons, and Desktop's chat message view (`chat_message`) draws each message. Left:
   move the workbench and remote types down, so Code session views can follow.
3. **Async without tokio.** Desktop's gateway backend runs on a tokio runtime. In the browser there is only GPUI's
   executor. Code shared by both should run on GPUI's executor.
4. **A platform trait for what browsers cannot do.** Processes and terminals, the filesystem, the keychain, SSH,
   embedded web views (CEF), the tray, global shortcuts, the updater, voice. Desktop implements it natively; the web
   either leaves the feature out or does it through Gateway. Code sessions in the browser would run on cloud machines
   only.
   Started: `nexus_desktop_ui::platform` names what the place offers, and its saved choices. `platform.rs` here is
   the browser's. Next: views check `platform::capabilities()` before they show a local-only feature.
5. **Product gaps to decide.** Accessibility beyond the text copy (GPUI's accessibility tree needs a web output: buttons,
   focus, actions), scripts with no fallback font yet (Indic scripts beyond Devanagari, Bengali and Tamil; Ethiopic;
   Armenian; Georgian), right-to-left direction per paragraph and list markers on the right (GPUI Kit's Markdown
   view), and load time (3.3 MB to download before the first frame, once: it is cached).
6. **Code highlighting.** tree-sitter grammars built for WebAssembly.

What stays in Next.js: the public site, sign-in, onboarding, billing (Stripe) and the catalog and profile pages.
They are pages search engines and screen readers need to read, and they already work. GPUI takes the signed-in
workspace.
