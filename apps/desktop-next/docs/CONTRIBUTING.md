# Add something to the app

## Set up, once

[START.md](START.md) has it: `npm ci`, and `npm run dev:web` fetches the made-up server by itself.
`npm run fake:build` builds that server from this checkout (Rust), for who changes it. `NEXUS_REPO` names another one.

## The loop

Both onboarding commands use made-up accounts. Add `--personal` after `--` for an account without a company.
“Set up Nexus” in the profile menu repeats the steps with your own account.

| Command | What it does | Time |
| --- | --- | --- |
| `npm run dev:web` | The app in a browser, with hot reload, on the fake. `?world=empty` picks a world. The fastest loop. | seconds |
| `npm run dev:onboarding` | [First run](START.md#try-the-first-run) on desktop. Press Enter in the terminal to start over. Choose “Continue without an account” for local work. | seconds |
| `npm run dev:onboarding -- --web` | First run on the website. Open the printed link again to start over. | seconds |
| `npm run dev:fake [world]` | The same in Electron. | seconds |
| `npm run check` | Types, lint, tests, and how much draws on a token, a key and a scroll (`dev/draws.ts`), at once. | 1 min, more on a busy computer |
| `npm run shots [feature[/state]]` | Pictures in light and dark, to `out/shots/<feature>/<state>.<theme>.png`. | 10 to 50 s |
| `npm run readme [name]` | The pictures of the repository's README, light and dark, to `docs/assets/readme`. | 1 min |
| `npm run film [name]` | The frames in between of each motion in the gallery, to `out/film/<name>.png`. | 1 min |
| `npm run flicker [names] [light] [dark-glass]` | One of each thing that opens, pressed twice, and every frame looked at: red when a box shows empty, scaled, changes its size or jumps, when a part comes later than the rest, or when a fill or a ring flashes. Then once more with all code late, as on a slow computer (`late`: only that). `film` keeps the frames, `app` runs it in the built app. | 1 min a look |
| `npm run faults [words]` | What must hold when something breaks: a call refused, lost or late, a dropped connection, two windows, another person, a server that restarts. On the real page with the fake (`dev/faults.ts`). | 1 to 2 min |
| `npm run faults typed words` | Nothing a person types is lost: real keys on a slow page while things load, change and come back. It says who changed the message box (`dev/typed.ts`). A part that loads late needs a `<Suspense>` of its own, or the whole view is hidden with its box. | 1 to 2 min |
| `npm run dev:site` | The built app on a small fake website: sign-in by a cookie, `/app/acme/…` addresses, the website's security policy. | 20 s |
| `npm run site:check` | A person on that website, at three screen sizes ([WEB.md](WEB.md)). Pictures in `out/site-shots`. | 1 to 3 min |
| `npm run build && npm run smoke` | The main path by hand, in Electron and in a browser. After each step the view is checked for what a screen reader and a finger need (dev/sound.ts). | 1 min |
| `npm run long [words]` | A long session that is read from its end: nothing moves when older rows come in, no wait at any speed of the wheel, find, jumps, copy, two windows, a connection that breaks. On the real page with the fake, also as a slow line (`dev/long.ts`). | 2 min |
| `npm run build && npm run perf [save]` | Start, scroll, streaming and typing, to `out/perf.json`. With `NEXUS_HOST_BINARY=<nexus-host>` also how long sessions of 20 and 800 rows take to open on that real engine, and the processor time of the page, which a busy computer moves less; `npm run perf engine [whole]` is only that, `whole` with 11,200 rows, and it exits with 1 when the middle of any is over 350 ms. GitHub runs it on every pull request (`opens in time`). `save` keeps the numbers as what this computer does; later runs compare, and exit with 1 when something is half as slow again. On a busy computer it judges nothing. A task or a frame of over 2 s leaves a trace of the app and of the computer in `out/slow-perf-*` (`dev/slow.ts`; open it in ui.perfetto.dev). | 1 min, 3 with the engine |
| `npm run build && npm run memory [minutes]` | The same round of work again and again, and what stays in memory after each, to `out/memory.json`. For a change to what lives longer than its view. An hour (`60`) shows slow leaks. `npx tsx dev/memory.ts check` is the short run of each day: it fails when listeners or connections climb. | 5 min |
| `npm run build && npx tsx dev/quiet.ts` | How often the app asks Nexus's server when nobody touches it: under 10 times a minute on screen, under 2 hidden. Connections that try again, signs of life and the engine's own calls are counted apart. | 7 min |
| `npm run build && npx tsx dev/desktop/run.ts [n/m] [words]` | What only the desktop app does: windows, tray, Browser, Ask Nexus, notifications, links, updates. Real Electron on a screen and D-Bus of its own. Linux only. | 15 min, less by words |
| `npm run build && npx tsx dev/desktop/pictures.ts [words]` | Pictures of the same, to `out/desktop`. | 2 min |
| `npm run build && npx tsx dev/voice.ts [browser\|electron] [words]` | Dictation and voice calls, with a sound file as the microphone and a made-up speech service. `VOICE_SHOTS=<folder>` keeps pictures. Needs Playwright's whole Chromium, not only its small one. | 3 min |
| `npm run build && npm run core:check` | The app on the real engine with a fake agent. Needs `NEXUS_HOST_BINARY`. | 30 s |
| `npm run phone` | How long a slow phone needs until somebody can type on the website, first and later visits. Red when a second one needs more than 2.5 s. `npm run phone trace` writes traces for DevTools. Only GitHub's numbers count: it runs once a day there. | 5 min |
| `OLD_HOST=<nexus-host> npm run upgrade:check` | A home that an older engine wrote, opened by the one we ship: sessions, settings, saved MCP values, messages that wait, and whose each session is. Also Stop, a failed turn, a crash, a restart, and the older engine making way: in a turn, with a busy terminal, and twelve times while messages are sent. No window. Needs both engines. GitHub runs it once a day on Linux, Mac and Windows. Before the app moves to a new engine, run `desktop-next-daily` on your branch. | 5 min |
| `npm run secrets:check` | The real engine and the app keep their secrets apart: it never finds our sign-in, and neither loses the other's change. Needs `NEXUS_HOST_BINARY`. | 15 s |

Each of these has a home with a space in its path. `NEXUS_LONG_HOME=1` before one makes it very long too: a socket's path may have 103 bytes on a Mac.

The agent in the fake reacts to words in a message: `permission`, `question`, `fail`, `stream` (dev/fake/agent.ts).
The real engine's fake agent has other words: `tool`, `slow`, `crash` and more (`fake-claude.rs` in `crates/nexus-workbench`).

The desktop checks need `xvfb`, `dbus`, `xdotool`, ImageMagick, `python3-dbus` and `libnotify4`. They never use your settings, keychain or tray.
`n/m` runs one part of m, so that a few can run side by side. More than three at once makes starts time out on a busy box.

## A feature

Make `src/renderer/src/features/<name>/`:

```text
register.ts     runs at the start: tells the registry what the feature adds. Keep it small, and load views lazily
index.ts        what other features may import. Leave it out if there is nothing
settingsPages.ts  its pages in Settings. They load after the start
components/     its views
*.test.ts       beside the file they test
```

`main.tsx` finds every `register.ts` and `settingsPages.ts`. Nothing lists them.
All of these come from `@/models/registry`. An `id` is used once: a second one fails in development and in tests.

| Call | Adds |
| --- | --- |
| `defineTool` | A tool of the side pane |
| `defineCommand` | A row of the palette, and its shortcut |
| `defineSettingsSection` | A page in Settings. Give each row the `words` a person would type to find it, and add a search to `settings/pages.test.ts` |
| `defineRailTab` | A tab of the sidebar's rail, with its list |
| `defineMenuItem` | An item of the session, project or person menu. `under: MOVE` or `COPY` puts it in a menu of its own |
| `defineSlot` | A part inside another feature's view: the session's title bar, the tray above the composer, the composer's toolbar, under the home composer |
| `defineOverlay` | A dialog or sheet. `openOverlay(id, props)` shows it |
| `defineToolBody` | How an opened tool call shows, by the tool's name |

`defineRoute` comes from `@/models/navigation`.
When no slot fits, add one to `Slots` in `models/registry/index.ts` and draw it with `<Slot name=… />`.
That beats an edit in another feature's view.

A layout may hide or reorder tools, commands, rail tabs, items of the session menu and slots ([ARRANGEMENT.md](ARRANGEMENT.md)). Give `fixed: true` to what a person must always reach, and to a slot part that nothing else opens. Read what the person sees with `all()` or `use()`, and what exists with `every()` or `get(id)`.

Rules that lint checks:

- A layer imports only from the ones below it: `app`, `features`, `models`, `services`, `ui`, `lib`.
- A feature imports another feature only through its `index.ts`.
- Only `services/` uses `fetch`, `WebSocket`, `localStorage` or `window.nexus`.

## A side-pane tool

A tool is a `register.ts` and a component. This is all of one:

```ts
// features/clock/register.ts
import { Clock } from 'lucide-react'
import { defineTool, part } from '@/models/registry'

defineTool({ id: 'clock', label: 'Clock', icon: Clock, order: 900, component: part(() => import('./Clock').then((m) => m.ClockView)) })
```

```tsx
// features/clock/Clock.tsx
export function ClockView({ session }: { session: string }) {
  return <p className="selectable p-4 text-sm">{session}</p>
}
```

A tool with a shortcut and data:

```ts
// features/changes/register.ts
import { FileDiff } from 'lucide-react'
import { defineCommand, defineTool, part } from '@/models/registry'
import { useNavigation } from '@/models/navigation'
import { toggleTool } from '@/models/pane'
import { sessionOf } from '@/models/sessions'

const open = () => sessionOf(useNavigation.getState().route)
defineTool({ id: 'changes', label: 'Changes', icon: FileDiff, order: 10, component: part(() => import('./Changes').then((m) => m.Changes)) })
defineCommand({ id: 'changes.toggle', label: 'Show changes', icon: FileDiff, keys: 'Mod+Shift+D', group: 'Session', when: () => !!open(), run: () => toggleTool(open()!, 'changes') })
```

The component gets `{ session }`.
`part` makes it load on first use, with a skeleton until then.
Two commands with the same shortcut fail a test.

## A page of settings

`defineSettingsSection` in the feature's `settingsPages.ts` adds it. `row` is its row in the list (`features/settings/rows.ts`), and two with one `row` are tabs of
one page. With `under` it opens from a row at that page's foot instead, with a way back. `rows` are the settings on it that the
search finds and a link may name; `useSign` is a word beside the row when it matters now, such as "Paused".

It is made of the parts in `features/settings/parts.tsx`: `Section` (a card), `Row`, `Block` with pictures to choose from,
`Options` (a choice whose answers need a line each), `Figure` (the number a page of money is about), `More` (what few need) and
`One` (one thing of a list, open). The rules:

- The name carries the setting. A hint is for where a person would choose wrong without it: one line, about 60 characters.
- No line on top that says what the page is for. What is about money, safety, or cannot be undone is said whole.
- What a person changes most comes first. What few need goes into `More`.
- A switch for on and off, segments for two to four short answers, a menu for more, a row with a chevron for a place to go.
- A setting that moves keeps its address: add it to `MOVED` or `ALSO` in `find.ts`, and its old name to `words`.

## A tab of the sidebar

The sidebar is a rail of tabs on the window's ground and, at the start of the window's card, the list of the picked tab.
The rail stays when the list is folded. A press on the tab that is marked brings the list back.

```ts
// features/inbox/register.ts
defineRailTab({
  id: 'inbox',
  label: 'Inbox',
  icon: Inbox,
  order: 30,                       // Work 10, Chat 20, Inbox 30, Artifacts 40
  account: true,                   // without an account the rail leaves it out, or, with `needs` on its route, the page says what one gives
  useDot: () => useUnread() > 0,   // a hook
  list: part(() => import('./InboxList').then((m) => m.InboxList)),
  open: () => navigate('inbox', {}), // what a click does besides showing the list
})
```

The list draws itself in `RailList` from `@/features/sidebar` (title, `actions`, `head`, rows).
Its rows are `ListRow`. `showRailTab(id)` picks a tab from elsewhere.

## A route

```ts
declare module '@/models/navigation/route' {
  interface Routes {
    pull: { session: string; number: string }
  }
}
import { defineRoute } from '@/models/navigation'

defineRoute({ id: 'pull', path: '/session/:session/pull/:number', title: 'Pull request', component: part(() => import('./PullView').then((m) => m.PullView)) })
```

`navigate('pull', { session, number })` opens it. Back, forward, a reload and a link work from the path.
A view starts with `<ViewBar>` from `@/ui`, which is also the window's title bar.

## Data

- **The core protocol has a word for it** (look in `src/shared/nexus-kit/protocol/types.ts`): call it from a model, never from a view.
  `core(server).call('getSessionChanges', …)` from `@/services/core`. `useServerOf(session)` in a view, or `knownSession(session)?.server`, says which server a session is on.
  Wrap a read in `useQuery`. Live things use a watch in `models/sessions`.
- **It does not**: add a REST domain, `src/shared/rest/<domain>.ts`. `orgs.ts` is the example. The file declares its calls and handles them.
  `defineRest<'billing'>` makes a missing handler a type error.
  Then `call('billing.plan')` from `@/services/platform` is typed, and works in Electron and in a browser.
- **Only a desktop can do it**: add it to `Platform` in `services/platform/types.ts`, with an answer in `electron.ts` and in `browser.ts`.
  Views ask `platform().has.<power>`, never which platform it is.
- **A change on a server** goes through `ask` or `inSession` from `@/models/change`, which look after its key. `catch(failed("Couldn't …"))` says a refusal and a missing answer in their own words.
- **Something to keep on this device** for the person is `kept(name)` from `@/models/kept`. Other state is `scopedStore` (a person's) or `deviceStore` (the device's) from `@/models/scope`.
- Views draw what models give them. Sorting, grouping and labels of sessions belong in `src/shared/view-models`, which plays the Rust crate's fixtures.

## A fake

- **Core protocol**: sessions, events and prompts of a world are in `dev/fake/worlds/<world>.ts`, with builders in `dev/fake/data.ts`.
  The Rust fake answers the calls by itself. The control words for what it cannot do alone are in `dev/fake/control.ts`.
- **REST**: one file per domain in `dev/fake/routes/<domain>.ts`:

  ```ts
  export default {
    'GET /v1/billing/plan': ({ world }) => part(world, 'billing', () => ({ plan: 'pro' })),
  } satisfies Routes
  ```

  The server finds the file. State kept with `part` lives as long as the world, and each tab has its own world.
  A path that is not faked answers 404 and prints its name.

## A picture

Make `dev/shots/<feature>.ts`:

```ts
export default {
  open: { path: '/session/cs_login', run: (page) => page.getByText('All 48 tests pass.').waitFor() },
} satisfies Shots
```

`run` clicks and waits. Wait for something that is on the screen, never for a time.
An error in the console fails the picture. Both themes come from one load.

## How things look and move

Style with Tailwind classes, in the component. An inline `style` is for a value that is worked out while the app runs, such as a measured width. What Tailwind cannot say goes into one of the three CSS files in `src/renderer/src/ui/`, which should cover all that the app needs:

| File | What goes in it |
|---|---|
| `tokens.css` | Values: colours, sizes, radii, shadows, motion, for light and dark. |
| `prose.css` | How the text of an answer looks (Markdown). |
| `styles.css` | The entry that loads the others, and the few app-wide effects that classes cannot say, such as faded scroll edges. |

A library may bring its own CSS (the terminal, the PDF viewer, math).

Build from `@/ui` and you have the look and the motion. `/gallery` shows every part, with **Play motion**.
Lint refuses a duration, a curve, an animation, a shadow, a corner or a colour of your own. What is missing goes in `ui/`, with a place in the gallery.

| You have | Use |
| --- | --- |
| Something that opens from a button | `Menu`, `ContextMenu`, `Select`, `Popover`, `HoverCard`. They come from its side |
| A question, or details at the side | `Dialog`, `Sheet`. `close()` may unmount them: they still leave softly |
| A search with rows to pick from | `SearchRow`, `PickerList`, `PickerRow`. You say which row is `active` |
| One of a few | `Segmented`, `Tabs`, or `Highlight` in a list of your own |
| A fold | `Collapse` under its button, and `Chevron`. In the transcript: `room="at-once"`. `fades` for one that closes by itself |
| A box that grows by a row | `Grows`; `of` says when |
| What was used, as small marks over each other | `MarkStack` |
| How one step of the work goes | `RunMark`: a ring, and the check that takes its place |
| Rows that come, go or change place, up to 80 | `AnimatedList`. `of` says what its children hold, `still` is for typing |
| A row of the sidebar | `ListRow`: icons in one column, words in the next. Without an icon: `indent={ROW_TEXT}`. A session under its project: `quiet` |
| A list that is cut at its edges | `scroll-edges` beside `scroll-y`, in the sidebar: while there is more, a line at the top and a fade at the foot |
| The logo of a service | `ServiceMark` in a tile, `ServiceGlyph` in a line. Where the first load must stay small: `ServiceIcon`, or `serviceIcon(id)` as an icon, from `@/features/service-icon` |
| A number or a word that changes | `Swap`; `line` for a whole line of text, `soft` for a few words that say how something goes on. When it changes faster than people read: `useCalm` before it |
| Content that is not here yet | `Loaded` with a `Skeleton` |
| How a session is | `StatusMark` |
| Any other thing that is pressed | `transition-state`, and `press` for a button |
| A card or line that comes into a view | `animate-arrive`; in place, `animate-fade`; what the person sent, `animate-sent` |

Motion has names for what it is for: `--press`, `--hover`, `--pop`, `--move`, `--reveal`, `--panel`, `--swap` in `tokens.css`. Each has its curve. What leaves is quicker than what comes (`--pop-out`).

- **Never moves**: a switch of session, typing, text that is already there. The palette has `Modal`: a very short fade.
- **Turns round**: a motion that is undone halfway goes back from where it is. CSS transitions do that; keyframes do not.
- **Whole, or not yet**: what opens shows with all that is in it. While its code loads the box stays out of sight (`Comes`, built in), and a list that waits for a server keeps the size it opened with (`SearchMenu`). A `part` written in a box is fetched while the app is idle, by itself. No `<Suspense>` without a fallback in a box: it would open empty.
- **Nothing with words or icons in it is scaled**, on a press or as it opens: it is drawn again at each size, and flickers. A press is a fill.
- **Costs little**: `translate` and `opacity`. A height that moves next to the transcript lays it out on each frame. In the transcript only a card of steps does it (`Grows`, and its fold), for its rows come one at a time and it stands at the end.
- **Less motion** is one block in `tokens.css` (`still`): nothing travels, things fade. You do nothing for it.
- **Corners**: `rounded-xs` 4 for marks, `-sm` 6 for small buttons, `-control` 8 for rows, buttons and fields, `-md` 12 for menus, cards and code, `-lg` 16 for dialogs, `-shell` 18 and `-tool` 10 for the message box and its buttons.
- `npm run film [name]` takes the frames in between, to `out/film`. A jump shows there, and not in a picture of the end.

## Words

- Only the text sizes in `ui/tokens.css`. No small heading over a heading, and no gray line that repeats its label.
- `Markdown` comes from `@/ui/Markdown`, not from `@/ui`: it is large, so it loads with the first session.
- Words are short and plain: say what happened and what the person can do.

## Traps

- **Measure an animation that runs while text streams.** A fade for each new word made a key take 170 ms instead of 25.
- **A menu item that moves the focus** needs `movesFocus: true`. Otherwise the closing menu takes the focus back.
- **A question can arrive as an `approval`.** Use `isQuestion` from the session feature, not `prompt.kind`.
- **A button that allows something goes through `useAim` (`src/renderer/src/ui/aim.ts`)**, or the card's own guard. A press on its way as it comes up allows nothing. What it allows is shown whole, with `showHidden`.
- **A zustand selector returns a stored value**, not a new object or array, or the view draws on every change.
- **Do not put a large feature in `register.ts`.** Everything it imports is part of the first load.
