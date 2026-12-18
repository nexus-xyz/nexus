# Visual spec for the Electron desktop app

This spec lists the measurements the Electron app must match to look like the GPUI desktop app.
It is for people and agents who build the Electron renderer.
Colours, radii, type and motion live in [`tokens.css`](../src/renderer/styles/tokens.css).
This file covers layout, sizes and UI strings.

All sizes are px at 100% zoom. Body text is 14 px (`ui/zoom.rs:24`). Zoom runs from 50% to 200%.

Path prefixes:

- `ui/` is `crates/nexus-desktop-ui/src/`.
- `comp/` is `crates/nexus-desktop-composer/src/`.
- `app/` is `apps/desktop/src/`.
- `gbase/` is the vendored `gpui-base` crate.

## Scope

- Target the default Brand v5 light and dark pair. Follow the system appearance.
- Target the opaque window. GPUI draws it on Linux and under "reduce transparency" (`ui/frost.rs`).
  Frost and Glass tiers exist in `tokens.css` behind `data-transparency`.
- Do not port Graphite, Paper or Harbor. They are behind `NEXUS_DESKTOP_THEMES=1`.
- The "new design" mode rail (nexus#1876, off by default) is not in this worktree. Do not port it.
- UI font: system font on macOS and Windows, DM Sans on Linux (`ui/tokens.rs:59-63`). Code font: Geist Mono (`ui/tokens.rs:54`).
- Shortcut hints and ages use the generic `monospace` family, not Geist Mono (`ui/rows.rs:333,355`).

## Window chrome

The window has three layers (`ui/frost.rs:36-40, 439-474`):

1. The wash fills the window.
2. The sidebar is a floating card (`--color-sidebar`), inset 8 from the window edges, radius 12.
   It has a 1 px ring and a `0 1px 3px` drop (`ui/frost.rs:507-524`).
3. The main pane paints the veil (`--color-ground`) directly on the window.

| Item | Value | Source |
|---|---|---|
| Title bar height | 44 + 8 (INSET), pt 8 | `app/workspace/mod.rs:3074-3175` |
| Lead space, macOS | 10 + 8 + 88 (traffic lights) + 2 | same |
| Lead space, other | 10 + 8 | same |
| Traffic light origin | (20, 15 + 8) | `ui/tokens.rs:79`, `ui/frost.rs:350` |
| Head over sidebar | width = sidebar + 16, pr 18 | `app/workspace/mod.rs:3074-3175` |
| Bar button | 28 square, r 6, icon 16 in `icon`, hover fill | `app/workspace/mod.rs:3707-3725` |
| Window controls (Windows, Linux CSD) | 3 buttons, 34 each | `app/workspace/title_bar.rs` |
| Linux window ring | 1 px `window_ring` | `ui/frost.rs:485-491` |
| Opaque top fade | 24 under the title bar | `ui/frost.rs:726-740` |

Title bar buttons, in order: PanelLeft ("Hide sidebar" / "Show sidebar"), Search, SquarePen "New session" (only while the sidebar is closed), back and forward arrows.

## Sidebar

Width defaults to 256, from 220 to 360 (`app/workspace/sidebar_resize.rs:12-14`).
A 6 px drag handle sits in the gap. Double-click resets the width. Arrow keys resize. The width saves after 400 ms.
Tooltip: "Drag to resize; double-click to reset".
Cmd+B (Ctrl+B) toggles the sidebar. The column width (sidebar + 16) animates over 280 ms ease-out. The card animates width and opacity (`app/workspace/sidebar.rs:214-258`).

Top to bottom:

1. Org row: h 36, px 8, gap 8, 13.5 medium, ChevronsUpDown 14, wrapped in pt 4, px 8, pb 6. Without a Gateway: h 46, px 16 (`sidebar.rs:597-632`).
2. Places column: px 8, gap 1 (`sidebar.rs:330-404`). Rows: "Nexus" (only with an agent API), "New session" (SquarePen, hint "⌘N" or "Ctrl N"), "Search" ("⌘K"), "Inbox" (count pill), "Artifacts" (FileText), "More".
3. "Projects" head: h 28, mt 16, pl 8, pr 2, 12 px `faint` (`sidebar.rs:779-785`).
4. Groups list: mt 6, px 8, pb 8. A 1 px top border shows only while the list is scrolled (`sidebar.rs:444-451`).
5. Person foot: h 44, row 36, px 6, avatar 24, settings button 28 (`sidebar.rs:1707-1752`).

| Row part | Value | Source |
|---|---|---|
| Row | h 32, px 8, gap 8, r 6, 13.5 text in `secondary` | `ui/rows.rs:26-27, 54-76` |
| Row icon | 16 in `icon` | `ui/rows.rs:54-76` |
| Hover | fill fades in over 150 ms, radius 8, text goes `foreground` | `ui/rows.rs`, `ui/motion/hover.rs` |
| Selected | bg `selected`, text `foreground` | `ui/rows.rs:54-76` |
| Pressed | opacity .85 | same |
| Session indent / child indent | 32 / 30 | `ui/rows.rs:30-32` |
| Title fade | 24 at the right edge | `ui/rows.rs:136-195` |
| Group head | h 32, mt 10, pl 8, pr 4, 13.5 medium `foreground` | `ui/rows.rs:250-268` |
| Project row | as row, Folder icon 14, pin in `faint`, + and ⋯ slide in on hover | `sidebar.rs:1117-1215` |
| Shortcut hint | monospace 12 `faint` | `ui/rows.rs:330-337` |
| Age | monospace 11 `faint` | `ui/rows.rs:352-359` |
| Count pill | px 7, ink 7%, mono 11.5, "50+" above 50 | `ui/rows.rs:376-394` |
| Small button / icon button | 22 / 28 with icon 16 | `ui/rows.rs:401-428` |
| Skeleton bars | 10 tall, gap 14, r 4, pulse .4 to .9 | `ui/rows.rs:467-487` |

Status mark slot is 16 (`comp/status_marks.rs:416`). Idle rows show no mark (`ui/rows.rs:228`).

| State | Mark | Word |
|---|---|---|
| Running | LoaderCircle 13 in `working`, 900 ms per turn (3 s reduced) | "Working" |
| Needs you | 8 dot in `waiting`, 14 ring breathing on 2400 ms | "Needs you" |
| Background | 12 orbit, ring `working` at .45, dot turns 2400 ms | "In background" |
| Waiting on tasks | as background | "Waiting on 1 task", "Waiting on {count} tasks" |
| Scheduled | ring with clock hands in `info` | "Scheduled" |
| Failed | 12 X in `failed` | none |

Sources: `comp/status_marks.rs:189-321`, `ui/rows.rs:291-303`.

Person menu rows: "Settings", "Sign-in methods", "Docs", "Send feedback", a System / Light / Dark switch, "Set up Nexus", "Sign out".
Project menu: "New session in {project}", "Pin project", "Rename", "Archive project", "Delete project".
Other strings: "Personal", "Paused", "New project", "Open a folder", "New section".

## Main session view

The transcript lane is 720 wide plus 48 of gutters (`nexus-desktop-core/src/chat_width.rs:26-38`).
Answer text is 14/22 (`transcript_block.rs:60-61`).

| Item | Value | Source |
|---|---|---|
| Block spacing | 14 between blocks, 4 before a turn footer, 14 before a user message | `transcript/rows.rs:74-95` |
| User bubble | right, max 80% wide, px 14, py 8, r 12, bg `bubble`, 14/22 | `user_message.rs:138-151` |
| Message footer | pt 10, gap 4, time 12 `faint` | `transcript/message.rs` |
| Turn footer | h 28, parts joined by " · " | `transcript/turn.rs` |
| Tool row | min-h 28, px 8, mx -8, gap 8, r 6, 14 px, hover fill | `tool_rows.rs` |
| Tool row parts | icon 14 `faint`, verb `muted`, summary Geist Mono 13 `foreground` | same |
| Tool output | pl 22, gap 6; pre box px 12, py 8, r 6, bg `raised`, mono 12/18 `muted` | `transcript/tools.rs`, `tool_input.rs:117-128` |
| Fold rail | 1 px border, ml 7, pl 14, indent 22 | `transcript/rows.rs` |
| Now line | h 28, gap 8, 14 `muted`, 18 mark, max width 560 | `transcript_lines.rs:19-125` |
| Inline code | px 5, py 1, 1 px border, r 4, bg `well`, `strong`, Geist Mono .84em | `ui/prose.rs:28-37` |
| Code block | px 12, pt 32, pb 12, r 10, bg `well`, mono 13/20 | `ui/prose.rs:40-49` |
| Code block head | language mono 12, button 24 r 8 icon 14, at top -4 right -4 | `code_block.rs:72-75, 212` |
| Paragraph gap | 12 | `gbase style.rs:93` |

Headings are semibold. h6 is `muted` (`gbase node.rs:3274-3286`).

| Level | Size | Line height | Section gap |
|---|---|---|---|
| h1 | 25.2 | 1.25 | 1.1 |
| h2 | 18.67 | 1.35 | 1.6 |
| h3 | 15.87 | 1.35 | 1.4 |
| h4 | 14 | 1.35 | 1.4 |
| h5 | 13.07 | 1.35 | 1.4 |
| h6 | 12.13 | 1.35 | 1.4 |

Top margin is size × gap minus 12. Bottom margin is size × .35.
Bullets by depth: • ◦ ▪ ‣ ⁃ (`gbase utils.rs:6`). Ordered sublists use A. then a.

Strings:

- Message: "Copy your message", "Copied", "From another session".
- Turn footer: "Stopped", "Failed", "Worked for …", "N tokens".
- Tool verbs, done: "Ran", "Wrote", "Edited", "Searched", "Found files", "Listed", "Fetched", "Searched the web", "Updated the plan".
- Tool verbs, running: "Run", "Read", "Edit". The running verb shimmers.
- Permission results: "Waiting for you", "Allowed once", "Allowed for this session", "Denied", "Not answered".
- Asks: "Asked to run a command", "Asked you a question". Fix button: "Ask the agent to fix it".
- Output: "Show all {n} lines", "… {n} more lines", "Cut at 64 KiB.", "No result yet.", "Failed".
- Folds: "Show N earlier steps", "Thought for 14 s".
- Now line: "Thinking…", "Running", "Reading", "Editing", "Writing", "Searching", "Fetching", "Waiting for you", "Starting the session…". Then "· 0:12" in `faint` and "Esc to stop" at 12 `faint`.
- Code block: "Copy" becomes "Copied" for 2 s. "Run" shows on shell blocks.

### Permission card

The tray frame is px 10, py 6, gap 8, r 16, bg `raised`, with the lift shadow (`nexus-desktop-command-tray/src/lib.rs:120-144`).

- Head: min-h 32, px 6, r 6, title 14 medium. Exact request: py 8, px 12, r 6, bg `well`, mono 13/20 (`ui/permission_cards.rs:32-139`).
- Footer: gap 8, pt 12, top border, place line 12 `muted` (`ui/permission_cards.rs:179-195`).
- Buttons: h 32, px 14, hover .88, pressed .72, disabled .5 (`ui/buttons.rs:186-219`).
- Title pattern: "Claude Code wants to run a command".
- Buttons: "Allow" with "↵" at 11 px and 70%, "Allow for this session", "Deny", "Allow always…", "Deny with a reason…" (`permission_rules.rs:11-17`).
- Notes: "Allows this exact request once.", "On this computer", "On a cloud machine", "Sending…". Tray buttons: "Review", "Close".

## Composer

The default is the minimal one-line composer (`paths.rs:828-842`).

| Item | Value | Source |
|---|---|---|
| Shell | r 16, 1 px ring, bg `surface` | `ui/composer_parts.rs:17, 115-130` |
| Ring | ink .06 at rest, .20 when focused | `ui/composer_parts.rs:56-63` |
| Shadow | `--shadow-composer` | `ui/composer_parts.rs:42-52` |
| Line | items-end, gap 4, py 3, px 8 | `ui/composer_parts.rs:152-160` |
| Input | 14.5 px, line height 1.5, one line = 44 | `ui/composer_parts.rs:163-176` |
| Stack | pt 3, pb 8, px 8 | `ui/composer_parts.rs:195-227` |
| Classic layout | min-h 62, toolbar pt 14, pr 12, pb 10, pl 16 | same |
| Tool buttons | 28, line tools lift 5 | `ui/composer_parts.rs:144-148` |
| Attach | 28 circle, `control_ring` border, Plus 16 | `ui/composer_parts.rs:324-350` |
| Send | 28 circle, ml 4, bg `primary`, ArrowUp 16; disabled .4, hover .88, pressed .72 | `ui/composer_parts.rs:353-376` |
| Stop | 28 ring, 9 square r 2 in `foreground` at .85, arc turns in 1100 ms | `ui/composer_parts.rs:402-465` |
| Queue pill | h 28, pl 10, pr 12, border, 13 medium | `ui/composer_parts.rs:379-399` |
| Tray above | r 12, mx 12, pb 6 | `ui/composer_parts.rs:74-110` |
| Activity pill | h 28, px 6, gap 7, 13 `muted`, 6 dot breathing | `ui/composer_parts.rs:530-549` |
| Model chip | h 26, px 3, gap 5, mark 14, r 6, 13 px, label max 160 | `comp/marks.rs:53-75` |
| Toolbar chip | h 28, px 8, gap 6, r 6, 13/18, hover `menu_hover` | `nexus-desktop-new-session/src/chips.rs:132-153` |
| Max height in a session | 25% of the pane, 38 to 240 | `ui/composer_parts.rs` |

Strings:

- Placeholder on home: "Build anything, / for skills, @ for context" (`comp/lib.rs:36`).
- Other placeholders: "Reply to the agent", "Queue a follow-up while this answers", "Reply", "Ask Nexus" (`composer.rs:899-918`).
- Queue hint: "Enter queues for after this turn · ⌃↩ sends now". On Windows and Linux the key is Ctrl+Shift+Enter.
- Tooltips: "Add files and more", "Attach images or files", "Add artifacts…", "Paste from clipboard", "Send", "Queue", "Stop (Esc)", "Stop this agent".
- Notices: "Preparing attachments…", "Drop images or files to attach them".
- Model chip example: "Opus 5.5 High", effort in `muted`. Effort names include "Off", "Extra high", "Default".

Keys: Enter sends. Tab takes a suggestion. Cmd+Enter (Ctrl+Enter) sends now while a turn runs.

## Home screen

The new-session screen centers one column (`new_code.rs:1096-1110`).

- Column: max width = composer width, px 24, py 48.
- Nexus mark: 32.
- Title: "What should we build?", mt 8, 20/28, normal weight, centered.
- Composer, then a row of context chips.
- Recents card, 32 to 40 below: p 6, r 16, bg `surface`. Rows h 32, px 8, r 6, 13/18.
- Recents strings: "Pick up where you left off", "All sessions".

## Empty states

- Empty session: "Nothing in this session yet" (`code_view.rs:2431`).
- Project with no sessions: "No sessions yet. + starts one here."
- Search with no match: "No projects or sessions found", then "Try another name or branch.", and a "Clear search" button.

## Menus and popovers

- Box: min width 240, max height 420, p 4, gap 1, r 10, 1 px `menu_ring` border, pop shadow (`ui/menu.rs:41-59`).
- Section label: px 10, pt 6, pb 2, 11.5 medium `faint` (`ui/menu.rs:90-100`).
- Row: px 10, py 6, gap 8, r 8, label 13.5, hint 12/17 `muted`, check icon 14 (`ui/menu.rs:158-185`).
- Divider: mx 6, my 4, 1 px. Unavailable rows: opacity .4. Bottom fade 16.
- Placement: offset 8 from the trigger, snap margin 12 (`ui/menu.rs:188-205`).
- Other widths: snooze 304, confirm 340, person 288 (`ui/tokens.rs:84+`).

## Buttons

- Base: h 28, px 12, r 6, 13 medium (`ui/buttons.rs:54-66`). Glyph 14.
- Secondary: bg `selected` in dark, `hover` in light. Hover goes to `thumb` (`ui/buttons.rs:69-76`).
- Primary: bg `primary`, hover opacity .9 (`ui/buttons.rs:87-102`).
- Pressed: opacity .8 (`ui/buttons.rs:51`). Light buttons get the lift shadow. Dark gets none.
- Disclosure chevron rotates 90° over 180 ms (`ui/buttons.rs:129-137`).
- Badge: px 6, py 1, r 6, bg `hover`, 11 px (`ui/badge.rs`).

## Motion

Use only the durations and easings in `tokens.css`. Sources: `ui/motion.rs` and `ui/motion/*`.

| Movement | Spec |
|---|---|
| Hover fill | 150 ms, standard curve |
| Fade in / out | 160 ms / 120 ms |
| Menu open | 160 ms ease-out, fade + 4 px travel (up above the trigger, down below) |
| Menu close | 100 ms, back half the travel |
| Arrive | 200 ms ease-out, fade + rise. User message 12, now-line words 6, retitle 4 |
| Pop | 260 ms back-out, rise 6 |
| Sidebar collapse, slide in | 280 ms ease-out, slide 16 |
| Disclosure | 180 ms |
| Streaming text | each new word fades in over 280 ms, 10 ms stagger, no cursor |
| Shimmer on running verb | 2400 ms linear sweep, half width .45, `muted` to `strong` |
| Typing dots | dots 6, gap 4, 2400 ms, stagger .2 s, dim .45, scale .8 |
| Breathe | 3200 ms, opacity 1 to .62 |
| Tooltip | 1000 ms delay, 500 ms handoff |

Under reduced motion every animation shows its end state (`ui/zoom.rs`, `ui/os_motion.rs`). The pulse floor is .62 (`comp/status_marks.rs:193`).

## Focus rings

- Shadow form: `0 0 0 2px focus_ring` (`ui/palette.rs:320-328`). Light `#111113`, dark `#F5F5F7`.
- Controls use a 2 px spread ring in `muted` (`ui/buttons.rs:38-48`).
- Show the ring on keyboard focus only. Use `:focus-visible`.

## Text selection

- Light `#55A0FC`, dark `#1D4ED8` (`gpui-component default-theme.json:64,271`).
- Selection quads have r 6 in messages (`message_text.rs:280`).

## Scrollbars

The scrollbar overlays the content (`gbase scrollbar.rs:22-38`).

- Hit area 16 wide, thumb 6 (8 while hovered or dragged), inset 4, no radius, min thumb 48.
- Thumb: light `#A3A3A3E6` (hover `#A3A3A3`), dark `#525252E6` (hover `#525252`).
- It shows on scroll and hides after 2 s idle. Enter 300 ms, exit 500 ms, expand 300 ms.
- Chromium cannot fade a native scrollbar. A custom overlay is needed for the idle hide.
