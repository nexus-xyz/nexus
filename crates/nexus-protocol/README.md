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

## Wire rules

- Ids are strings. Whole numbers stay below 2^53, so JavaScript reads them exactly.
- Times are RFC 3339 strings in UTC (`wire::Time`).
- Enums are strings. A reader keeps an unknown value as `Other` (`open_enum!`). The schema marks such a set with
  `"x-nexus-open": true`.
- Unions carry a `kind` tag. The envelope is the one exception: its shapes differ by their keys, as in version 1.

The crate has no I/O and builds for `wasm32-unknown-unknown`, so the browser app uses the same types.
