# nexus-client-core

`nexus-client-core` is the portable part of the Rust client for Nexus Gateway.
It names Gateway's paths, reads its answers and errors, and decodes its chat stream.
It sends nothing itself: a transport implements its `Http` trait.

- `nexus-client` implements `Http` with reqwest on tokio, for the `nexus` CLI and the Rust services.
- The Electron app's page uses the TypeScript core protocol client in `packages/kit/src/protocol`.
  Its copy lives in `apps/desktop-next/src/shared/nexus-kit`.

The crate builds for every target, `wasm32-unknown-unknown` included.
It has no tokio, no reqwest and no TLS.
