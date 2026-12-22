# View model fixtures

These files hold the rules of Nexus's view models as JSON.
They are for anyone who writes the same view models in another language.
The Rust tests in `../tests/` play every case.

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

## `limit.json`

The bar over the composer when the person's plan stopped the last turn at its usage limit.
Each case gives fields of a session's `row`, over a session at rest.
`expect` gives the bar's `text` at the time `now`, in UTC, or `null` when there is no bar.
`atReset` is the second button: its label, and the `continueAtReset` that a press sends. "Continue now" is always there.
`when` is the time of the reset in words, for a version that takes it from the app.
