# Layouts: what a theme may hide and reorder

A layout fits the app to a way of working. A researcher may keep only the Browser. Someone who only chats with a bot may not need the terminal, files or changes. A reviewer may put Changes first. A layout hides entries of the registries and changes their order. It never removes a way to reach anything.

This is an API. A theme names the ids below, so they stay as they are. **Version 1** (`ARRANGEMENT_VERSION` in `models/registry/public.ts`). A rename or a removal is a new version, with a note on how an old layout reads. A new id is no new version.

## The shape

Every id names its registry first: `<registry>:<id>`. The registries are `tool`, `slot`, `rail`, `command` and `menu`.

```ts
setArrangement({
  hide: ['slot:terminal', 'tool:files', 'tool:changes', 'command:terminal.toggle'],
  order: ['tool:browser', 'rail:channels'],
})
setArrangement(null) // the default interface
```

- `hide`: the entries to hide. `tool:artifacts` hides the side-pane tool, and `rail:artifacts` hides the rail tab.
- `order`: the entries that come first in their registry, in this order. The rest follow in their usual order.
- An id with no prefix (`terminal`), an unknown registry (`tools:files`) or an unknown id does nothing. So does an id that is `fixed`.
- A change shows at once, with no reload: every list that the registry gives is drawn again.

## A colour theme's layout

The worn colour theme's `layout` (`crates/nexus-theme-rules/src/layout.rs`) is checked by the shared rules, then becomes an arrangement of its own (`features/appearance/themeLayout.ts`, through `setThemeArrangement`). It lies over the person's own `setArrangement`: both hide, and the person's order comes first. Work modes and theme layouts stay separate: a mode writes the person's own layer, so its hides add to the theme's and its order comes before the theme's. No theme, a theme without a layout, or a layout the rules refuse leaves the person's own as it was.

| In the layout | In the registries |
| --- | --- |
| `sidePane.tabs` leaves out `changes`, `files` or `browser` | hides `tool:changes`, `tool:files`, `tool:browser` |
| `sidePane.tabs` leaves out `terminal` | hides `slot:terminal` and `menu:session.terminal` |
| the order of `sidePane.tabs` | the order of the `tool:` entries |
| `sidebar` leaves out `artifacts` | hides `rail:artifacts` |

The rules let a layout leave out only what the palette still opens, so no command is hidden. When the layout's `focus` names a page, `crates/nexus-theme-rules/src/page_notice.rs` says what happens: a theme picked in Settings asks first, with the host only ("Use Reading?" / "This theme suggests arxiv.org. You can open it in the Browser."); a theme that arrives already worn shows the notice "Reading suggests arxiv.org." with Open and Not now. Nothing opens the page by itself yet. An answer is kept on this device for that version of the theme, and only for what happened: Apply once the theme is saved, Open once the page opened, Not now when pressed (that version's notice does not come back; a new version, or picking the theme in Settings, asks again). Closing the notice answers nothing. A version is the theme as the rules keep it on the account, so the theme picked from a file and the same theme read back from the server are one version. A window that shows the default interface (`defaultInterface` in `models/surface.ts`) wears no arrangement at all and offers no page. **Restore default interface** clears the person's own arrangement and the chosen theme, and with that the theme's layout. The focused tool and its width are not read yet.

## Work modes

Settings › Appearance › **Work mode** offers three built-in layouts, each with a background. They keep Nexus's own colors. The lists are in `features/appearance/modes.ts`, and `modes.test.ts` fails when one names an id that is not in the table below or is `fixed`.

| Mode | Hides | First | Background |
| --- | --- | --- | --- |
| Research | The terminal and the editor (`slot:terminal`, `slot:ide`, `slot:ide.session`, their commands and session menu items), `tool:changes`, `command:changes.toggle` | `tool:browser`, `tool:files`, `tool:artifacts`, `command:browser.toggle` | Horizon |
| Chat | The terminal and the editor as in Research, plus `tool:changes`, `tool:files`, `tool:commands`, `command:changes.toggle`, `command:files.find`, `menu:session.copy-branch`, `menu:session.remove-worktree` | `rail:channels`, `command:bot.new`, `command:session.new` | Meadow |
| Review | Nothing | `tool:changes`, `tool:files`, `slot:ide`, `slot:terminal`, `command:changes.toggle`, `command:files.find`, `command:ide.toggle`, `menu:session.editor` | None |

**None** puts back the layout and background the person had before the first mode, unless they changed one while in a mode: then theirs stays. **Restore default interface** also ends the mode. This device keeps the choice, and every open window wears it at once, with its background.

A mode is the person's own layer, not a theme's layout. When a theme's layout is worn too, their hides combine, and the order of the person's own layer comes first.

## The rules

1. **Fixed stays.** An entry with `fixed: true` is never hidden and keeps its place. The other entries fill the places between the fixed ones.
2. **Hidden is not gone.** `get(id)` still finds a hidden entry. What the agent or a link opens by its id opens, and its side-pane tab shows while it is open. Its shortcut still works.
3. **The palette finds it.** Search lists what the layout hides under **Hidden by this layout**: commands, items of the session menu, side-pane tools and rail tabs.
4. **Only the session menu loses items.** The project, section and person menus stay whole, because the palette has no place for their items.
5. **Settings, overlays, routes and tool bodies are never arranged.** Settings is always whole, and so are its search and every dialog, such as installing from the catalog or signing out.

## Ids a layout may name

Each id below goes after its prefix: `tool:changes`, `slot:terminal`, `command:changes.toggle`, `menu:session.share`.

| Prefix | Ids |
| --- | --- |
| `tool:` the side pane | `changes`, `files`, `browser`, `agents`, `commands`, `artifacts` |
| `slot:` buttons in the session's title bar | `terminal`, `ide`, `ide.session`, `pane`, `share` |
| `rail:` the sidebar's tabs | `work` and `inbox` (fixed), `channels`, `artifacts` |
| `command:` rows of the palette | `session.new`, `changes.toggle`, `files.find`, `browser.toggle`, `terminal.toggle`, `terminal.new`, `terminal.split`, `terminal.maximize`, `ide.toggle`, `ide.session`, `artifacts.toggle`, `pane.toggle`, `bot.new`, `nexus.open`, `library.open`, `issues.open`, `inbox.open` (fixed), `schedule.new`, `project.new`, `project.open`, `session.share`, `session.side-chat`, `voice.start`, `dictation.toggle`, `settings.open` (fixed), `interface.restore` (fixed) |
| `menu:` the session menu | `session.editor`, `session.terminal`, `session.share`, `session.fork`, `session.copy-branch`, `session.remove-worktree`, `session.menu.export` |

The terminal is no side-pane tool: hide `slot:terminal` (its title-bar button), `command:terminal.toggle` and `menu:session.terminal`. The editor is the same with `slot:ide`, `command:ide.toggle` and `menu:session.editor`. Bots have no tab or tool yet: `command:bot.new` is their command.

Other ids are internal and may change. `features.test.ts` fails when an id of this table is missing.

## What is fixed, and why

| Entry | Why |
| --- | --- |
| Commands `settings.open`, `palette.open` | Settings, and the palette that finds everything a layout hides |
| Command `interface.restore` | The way back to the default interface |
| Command `account.switch`; person menu (Settings, Sign out, Set up Nexus…) | The account, and the way to Settings |
| Commands `session.allow`, `session.stop` | Answering the agent, and stopping it |
| Command `inbox.open`, rail tabs `inbox` and `work` | What waits for the person, with the answers, and what their agents finished; the sessions that wait for an answer |
| Every slot in `session.tray` and `home.setup` | Cards that need an answer: held requests, payment, the Browser asking to open a page, folder trust |
| Slots `session.folder-trust`, `pay.home` | Folder trust in the title bar; Billing on the home screen |
| Slots `follow`, `cloud.panel`, `library.answers`, `pull`, `pull.agents`, `session.crew-pill`, `links.notes`, `bots.nexus`, `voice` | Nothing else opens them |
| Session menu `session.mute` | A hidden Mute would leave a session muted |
| Project and section menus | The palette has no place for their items |

Not in a registry, so no layout reaches them: the cards that ask (questions, approvals, secret requests), the Browser's address field (it is part of the Browser), sign-in, and every dialog.

## The way back

**Restore default interface** (`restoreDefaultInterface` in `models/interface.ts`) is the fixed command `interface.restore`, a row in Settings › Appearance, and an item of the app's View menu, which no theme reaches. All three restore every open window: main pushes `app.restoreDefaultInterface` to each, and each runs `restoreHere`. That calls `setArrangement(null)`, wears the Nexus colors and takes the background away. Again does nothing more. A feature that keeps its own look adds what it puts back with `onRestore(fn)`.

It deletes nothing. Imported themes and the one the account chose stay in the account: this device wears the Nexus colors until the person chooses colors again in Settings. Another device keeps its colors.

**The default interface for a run** (`src/main/defaultInterface.ts`): the window, and every window that opens while it holds, has `?interface=default` and wears no color theme, layout or background of the person's. Nothing is deleted, and `setArrangement` does nothing there. A notice and the row in Settings offer **Reopen normally**: it ends for the whole app, and each window that had it loads again without it. Two ways start it:

- Start the app with `--default-interface` (on a Mac: `open -a Nexus --args --default-interface`). With the app open, the same opens one more window, and the rest of the run has it too. No system tells an app reliably which keys were held as it started, so there is no key for it.
- **Open with the default interface** in the dialog after a window crashed twice in a minute.
