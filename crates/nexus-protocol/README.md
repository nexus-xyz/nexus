# nexus-protocol

The wire types of the Nexus core protocol, version 2.
Read this to change the protocol, or to generate a client from it.
The spec is [docs/protocol/README.md](../../docs/protocol/README.md).

The Rust types in `src/` are the source of the schema.
A test writes [`protocol.json`](protocol.json) from them: a JSON Schema 2020-12 for every message, the operation
table, the pushes and the error codes.
The same test writes the spec's operation tables from it.
CI fails when either is stale.

## Change the protocol

1. Change the types in `src/`. Inside version 2, every change adds: an operation, an optional field, an enum value,
   an event kind or an error code.
2. An operation's doc comment in `src/ops.rs` is its sentence in the spec's table. `ops::PLANNED` lists the operations
   the spec names that have no types yet. Give one its types by moving its row to the table.
   `ops::BECOMES` lists the operations whose level waits for the spec's shape.
3. Write `protocol.json` and the spec's tables again, and commit them with the change:

   ```sh
   NEXUS_WRITE_PROTOCOL=1 cargo test --locked -p nexus-protocol --test protocol_json
   ```

4. Update the rest of the spec in the same pull request.

## Checks on protocol.json

`tests/checks.rs` runs two checks:

- The wire-rule lint (`src/lint.rs`) finds Rust shapes in the schema: an unbounded whole number, a closed enum, a
  numeric id, a time that is not RFC 3339, a union without `kind`.
- The breaking-change check (`src/compat.rs`) compares the file with the base branch's copy.
  A stable operation must not go away, need a new argument, or drop a field that apps read.
  CI writes the base's file and names it in `NEXUS_PROTOCOL_BASE`. Without that variable, the check does not run.

Run the breaking-change check against `main`:

```sh
git show origin/main:crates/nexus-protocol/protocol.json > /tmp/protocol-base.json
NEXUS_PROTOCOL_BASE=/tmp/protocol-base.json cargo test --locked -p nexus-protocol --test checks
```

## Conformance scenarios

[`conformance/`](conformance) holds the scenarios that every server and every client library must pass.
A scenario is a JSON file: a setup, then steps that send frames, expect frames, move the clock or make the engine act.
The workspace and terminal scenarios are in their own folders.
`src/conformance.rs` describes the format and its wildcards, and runs a scenario against a `Target`.
A real server skips the scenarios whose `needs` it cannot meet, such as a fake clock.

Two fake servers play every scenario: `crates/nexus-protocol-fake` in Rust, and
`packages/kit/src/protocol/fake-server.ts` in TypeScript.
When you add a scenario, add its name to `BUNDLED` in `src/conformance.rs`, and make both pass it.

## Wire rules

- Ids are strings. Whole numbers stay below 2^53, so JavaScript reads them exactly.
- Times are RFC 3339 strings in UTC (`wire::Time`).
- Enums are strings. A reader keeps an unknown value as `Other` (`open_enum!`). The schema marks such a set with
  `"x-nexus-open": true`.
- Unions carry a `kind` tag. The envelope is the one exception: its shapes differ by their keys, as in version 1.

The crate has no I/O and builds for `wasm32-unknown-unknown`, so the browser app uses the same types.
