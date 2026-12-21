# View model fixtures

These files hold the rules of Nexus's view models as JSON.
They are for anyone who writes the same view models in another language.
The Rust tests in `../tests/` play every case.
The TypeScript copy in `packages/kit/src/protocol/session.ts` plays `session/`.

## `sidebar/`

Each file has `cases`.
A case gives the input, and `expect` gives the sidebar.

| Field | Meaning |
| --- | --- |
| `projects` | The projects, in the order the server gives them. |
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
- a group's `name`, except for the default section's;
- an empty `snoozed`, `settled` or `archived` list, and `needsYou` when it is 0.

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
