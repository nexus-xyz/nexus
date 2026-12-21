# View model fixtures

These files hold the rules of Nexus's view models as JSON.
They are for anyone who writes the same view models in another language.
The Rust tests in `../tests/` play every case.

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
