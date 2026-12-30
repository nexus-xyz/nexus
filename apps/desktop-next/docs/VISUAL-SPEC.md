# Visual spec for the Electron desktop app

This spec lists the measurements the Electron app must match to look like the GPUI desktop app.
It is for people and agents who build the Electron renderer.
Colours, radii, type and motion live in [`tokens.css`](../src/renderer/src/ui/tokens.css).
This file covers layout, sizes and UI strings.

**Today's GPUI code wins over this file**, but for the motion, which is this app's own.

The window is see-through where the system blurs what is behind it: macOS, and Windows 11 from 22H2 (`src/shared/blur.ts`). Settings, Appearance, Transparency has Opaque, Frost (the usual) and Glass, with the numbers of `ui/frost.rs` (`models/glass.ts`). On Linux, on older Windows and with the system's "reduce transparency", it is opaque: Electron cannot ask a Linux desktop for the blur, which GPUI can on KDE and niri. A see-through window with Blur at 0 still has the system's own blur behind it: Electron has no way to turn off only that. `&wallpaper` in the address paints a desktop behind the page, for pictures.

All sizes are px at 100% zoom. Body text is 14 px (`ui/zoom.rs:24`). Zoom runs from 50% to 200%.

Path prefixes:

- `ui/` is `crates/nexus-desktop-ui/src/`.
- `comp/` is `crates/nexus-desktop-composer/src/`.
- `app/` is `apps/desktop/src/`.
- `gbase/` is the vendored `gpui-base` crate.

## Scope

- Target the default Brand v5 light and dark pair. Follow the system appearance.
- Both windows count, the see-through one and the opaque one.
- Do not port Graphite, Paper or Harbor. They are behind `NEXUS_DESKTOP_THEMES=1`.
- UI font: Inter on every system, not the system font of GPUI. Code font: Geist Mono (`ui/tokens.rs:54`).
- Shortcut hints and ages use the generic `monospace` family, not Geist Mono (`ui/rows.rs:333,355`).

## Window chrome

The window is one card on a ground. `app/Shell.tsx` lays it out.

1. The ground (`--color-ground`; see-through, `--color-window`) holds the title bar and the sidebar's rail. No line parts them from the card.
2. The card (`--color-sheet`) holds the sidebar's list, the page and the side pane, with a hairline between them.
   Files, editor and terminals are parts of it too. Only the card has round corners.

| Item | Value |
|---|---|
| Title bar | 36 high. The Mac's lights at (16, 11), then the buttons |
| Buttons | 28 square, icon 16 in `icon`, hover fill: sidebar, Search, Back, Forward |
| Windows and Linux | The system's buttons are 36 high, on the ground at the right. They are never over the page |
| Browser | No title bar: 8 of ground. The sidebar button and Search stand at the head of the rail. Back and Forward are the browser's own |
| Rail | 52 wide, buttons of 36, all 8 from the card and from the window's edge |
| Card | 8 from the right and the bottom, radius 12, a 1 px ring and a `0 1px 3px` drop |
| A view's own bar | 40 high (`--spacing-bar`), level with the head of the list |
| Folded | The list goes. The rail and the card stay where they are |
| Below 680 | No ground and no round corners: the page is the window. Its bar holds the buttons, and the sidebar lies over it with the rail in it |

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
| Shell | One shape, `rounded-shell` 18: the box with the text, and a tray under it in `--color-tray` (`features/composer/shell.tsx`) | This app's own |
| Ring | ink .06 at rest, .20 when focused | `ui/composer_parts.rs:56-63` |
| Shadow | `--shadow-composer` | `ui/composer_parts.rs:42-52` |
| Line | items-end, gap 4, py 3, px 8 | `ui/composer_parts.rs:152-160` |
| Input | 14.5 px, line height 1.5, one line = 44 | `ui/composer_parts.rs:163-176` |
| Stack | pt 3, pb 8, px 8 | `ui/composer_parts.rs:195-227` |
| Classic layout | min-h 62, toolbar pt 14, pr 12, pb 10, pl 16 | same |
| Tool buttons | Mic, voice and Stop or Send are one joined group, `rounded-tool` 10 | This app's own |
| Attach | 28 circle, `control_ring` border, Plus 16 | `ui/composer_parts.rs:324-350` |
| Send | There only while there is something to send. ArrowUp 16 on `primary` | This app's own |
| Stop | A square on `--color-stop`, red | This app's own |
| Queue pill | h 28, pl 10, pr 12, border, 13 medium | `ui/composer_parts.rs:379-399` |
| Tray above | r 12, mx 12, pb 6 | `ui/composer_parts.rs:74-110` |
| Activity pill | h 28, px 6, gap 7, 13 `muted`, 6 dot breathing | `ui/composer_parts.rs:530-549` |
| Tray | Left: the project and the place in one word (Local, Worktree, Cloud), and the branch it starts from when it has a worktree; in a session, its branch. Right: "Opus 5.6 High" (account, model, effort and Fast mode in one menu), the permissions, on a plan the ring of what is left. No chevrons | This app's own |
| Its menus | At the button: down on New session, up in a session, over the box if need be. See-through with a blur, by Settings › Appearance | This app's own |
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
- Composer, then its row (see Composer), then the plan line until it is closed or three starts are done.
- "Start from an example": rows of 32, 40 below.
- "Background" button in the corner: None (default), Daily, or one of seven arts, drawn by `features/backgrounds`: the six of GPUI and Meadow, which is this app's own. The arts are drawn in the theme's ink. Meadow alone has a "Coloured" switch in the picker: its sky, clouds, hills and grass then take `--color-meadow-*`, over any Transparency, with nothing new blurred. Daily goes on through the same seven. It moves at 20 frames a second and only in a focused window, and never with reduced motion.
- Recents card, 32 to 40 below: p 6, r 16, bg `surface`. Rows h 32, px 8, r 6, 13/18.
- Recents strings: "Pick up where you left off", "All sessions".

## Empty states

- Empty session: "Nothing in this session yet" (`code_view.rs:2431`).
- Project with no sessions: "No sessions yet. + starts one here."
- Search with no match: "No projects or sessions found", then "Try another name or branch.", and a "Clear search" button.

## Menus, buttons, motion, focus

Built into `ui/`, with their values in `tokens.css`. `/gallery` shows them. See "How things look and move" in [CONTRIBUTING.md](CONTRIBUTING.md).

**The focus ring** shows only when the person moves with Tab or the arrows. When the page gives the focus (a step or a dialog opens, a menu closes) there is none: `ringForKeys` in `app/typing.ts` makes `--color-focus` clear for as long. So draw a ring with `focus` and nothing else with it (`grip` has the same gray), and show what is picked by its fill and a check, never by a ring.

## Icons and keys

Icons are Lucide's, one name for one meaning. Signs are never typed as letters (`×`, `▾`, `⌘`): use an icon, or `Keys` for a shortcut.

- `<Icon>`: the line is 1.4 px at every size, and every icon goes through it (`ui/Icon.test.ts`). 18 px in a list of places, 16 px in a menu or a list, 15 px in a button, 14 px in a key and for a fold.
- `<Keys caps={keyCaps('Mod+N')} />`: drawn keys, 24 px high. `small` is 20 px, in a line of small words. `quiet` has no caps, for a hint beside a name: menus and tooltips take the same `keyCaps`.
- Font: Inter on every system, from our own files. Numbers that change or stand in a column take `tabular-nums`.

### Controls

One light, from above, and three materials:

- **Raised**, what a person presses: `bg-control shadow-raised` (secondary buttons, selects, the picked segment). On a solid colour, `shadow-solid`.
- **Pressed in**, what holds something: `bg-sunk shadow-sunk` (`SearchField`, the track of the tabs).
- **Flat**: rows, and ghost buttons until the pointer is on them.

A flat grey fill is none of them. Every search is `SearchField`.

## Text selection

- Light `#55A0FC`, dark `#1D4ED8` (`gpui-component default-theme.json:64,271`).
- Selection quads have r 6 in messages (`message_text.rs:280`).
