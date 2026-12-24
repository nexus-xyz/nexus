# Session store fixtures

Each file is a list of cases. A case starts with an empty store for the session `cs_a` and plays its steps in order.

- `push` applies one push of the session's subscription, as it comes on the wire.
- `watchAgain` and `reset` do what the app does after a reconnect and after `seq_ahead`.
- `started` is the server's answer to the watch: its events come after this `seq`.
- `earlier` puts older events in front, as `listSessionEvents` gives them.
- `applied` says what the push did: `changed`, `unchanged` or `watchAgain`. A step without it does not check.
- `expect` names the parts of the store to compare, exactly. A missing part is not checked.

| Part | Value |
| --- | --- |
| `seqs` | The `seq` of each event the store holds. |
| `after` | The `seq` to watch from. |
| `start` | The number of events before the store's first one. |
| `phase` | `catchingUp`, `live`, or the error `code` that ended the subscription. |
| `partials` | Each streaming item as `[id, text]`. |
| `partialKinds` | The `kind` of each streaming item, or `null`. |
| `questions` | The `questions` of the first open prompt. |
| `prompts` | The `requestId` of each open prompt. |
| `asks` | The kind and the feature of each open prompt, such as `["ui", "secret"]`. The feature is null without one. |
| `options` | The `decision` list of the first open prompt. |
| `queue` | The text of each message that waits, or `null` when the server does not say. |
| `requests` | The `id` of each request to the person, or `null` when the server does not say. |
| `actions` | The `run` of each change that can still be undone. |
| `turn` | The id of the turn that runs now, or `null`. |
| `turns` | Each turn as `[id, state]`. |
