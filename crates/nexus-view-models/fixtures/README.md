# View model fixtures

These files hold the rules of Nexus's view models as JSON.
They are for anyone who writes the same view models in another language.
The Rust tests in `../tests/` play every case.
The TypeScript copies in `packages/kit/src/protocol/` play `session/`, `transcript/`, `limit.json` and `waiting.json`.

## `sidebar/`

`moves.json` has its own form, described below. Each other file has `cases`.
A case gives the input, and `expect` gives the sidebar.

| Field | Meaning |
| --- | --- |
| `projects` | The projects, in any order. |
| `sessions` | Session rows of the core protocol. A field left out has its default. |
| `arrangement` | What the person chose: sections, orders, pins, folds and what they have seen. |
| `open` | The session on screen. |
| `query` | The text in the find field. |
| `now` | The time, in milliseconds since 1970. |

A session's defaults are a code session at rest, in project `p`, with its id as its title.

`expect` leaves out a field at its usual value:

- a group's `pinned`, `folded` and `hidden`, and its `mark` when it has none;
- a row's `kind` when it is `code`, its `mark` when it is `idle`, and its `depth` when it is 0;
- a row's `title` when it is the session's own title;
- a row's `keepsListing`, when its server does not keep a pin, a snooze or a settle, and its `from` when it has none;
- a row's `keepsName`, when its server does not keep a name, and its `name` when it has none;
- a group's `name`, except for the default section's;
- an empty `snoozed`, `settled` or `archived` list, and `needsYou` when it is 0.

### `moves.json`

A pin, a snooze and a settle belong to the session.
An app that kept them on the device moves each one once.
Each case gives the device's `arrangement`, and `moves` gives what the app sends with `updateSession`.
`after` has the rows that the server then answers, and `left` is what the device still keeps.

## `session/`

`streaming.json` holds the replies that stream.
A case has the person's `mode` for "Show replies" and its `steps`.

| Field | Meaning |
| --- | --- |
| `at` | The time of the step, in milliseconds. |
| `partials` | The texts that stream now, each one whole. Absent: as they were. |
| `events` | The events stored since the last step. |
| `stop` | The person stopped the run. |
| `expect.drafts` | What shows, in order. |
| `expect.wakeAt` | When more shows with no new text. |

The rules for one reply are in `crates/nexus-session-types/fixtures/reply-reveal.json`.

`words.json` holds the words.
`status` gives a session's state in its header, and `events` gives the note for an event that cannot show.

`settings.json` holds the agent's settings that a session's row says are in force.
`null` in `expect` is the default. A field left out of `expect` is not known, so an app shows no choice as current.

## `transcript/`

How a transcript reads.

### `tools.json`

`tools` has the words of a tool call. A case gives the `tool`'s name and sometimes its `input`.

| Field of `expect` | Meaning |
| --- | --- |
| `kind` | What the call does, for its icon. |
| `verb`, `done`, `now` | Its verb before it ran, after it ran, and in the line that says what the agent does now. |
| `target` | What it was called on, in one line. |
| `ask`, `askLine` | What a request for permission says, after "wants to" and in the transcript. |
| `app` | The app of an MCP tool's server, for its icon only. A lookalike's points there too. |

`answers` has what a request's line says once it is answered. No `answer`: it still waits.
`moved` says that the person took the plan to a new session.

### `steps.json`

`cases` has how the steps between two answers fold into cards. `rows` is the transcript, and a row is one of:

- a tool's name, or `{ "tool", "failed", "marked" }`. A `marked` call stays in view: it waits, was denied or has images;
- `thought`;
- `message`, from the person or another session. It ends a run of steps, but not the agent's work;
- `other`: an answer, a turn's end, or anything else.

`expect` has the transcript in order. A number is a row's place in `rows`, and a call that shows nothing is left out.
A card has its rows in `card`, its `label`, how many `failed` when any did, and its `parts`: a row, or a `fold` of rows.
`earlier` says how many first `parts` an open card leaves out until asked, and the `steps` in them.
Cards and folds start closed. Which ones are open is the view's own.

`thoughts` has a thought's words by its time, and `earlier` the words of the button for the parts left out.

## `limit.json`

The bar over the composer when the person's plan stopped the last turn at its usage limit.
Each case gives fields of a session's `row`, over a session at rest.
`expect` gives the bar's `text` at the time `now`, in UTC, or `null` when there is no bar.
`atReset` is the second button: its label, and the `continueAtReset` that a press sends. "Continue now" is always there.
`when` is the time of the reset in words, for a version that takes it from the app.

## `waiting.json`

Resume, over the message box, for the messages that wait for the person.
`held` says of each message that waits, the next one first, whether it is held.
`heldBy` says who holds each one, when the case names it. `null`: the server does not say.
`goes` says of each one whether Resume lets it go.
`working` and `limited` say that a turn runs, and that the plan's usage limit stopped the session.
`expect` is the place in `held` of the message that Resume sends, or `null` when Resume does not show.
