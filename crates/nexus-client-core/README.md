# nexus-client-core

`nexus-client-core` is the portable part of the Rust client for Nexus Gateway.
It names Gateway's paths, reads its answers and errors, and decodes its chat stream.
It sends nothing itself: a transport implements its `Http` trait.

- `nexus-client` implements `Http` with reqwest on tokio, for Nexus Desktop and the `nexus` CLI.
- The browser app (`apps/web`) implements it with the browser's `fetch`.

The crate builds for every target, `wasm32-unknown-unknown` included.
It has no tokio, no reqwest and no TLS.
