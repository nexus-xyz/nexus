# Desktop update coordinator

This crate owns update feed handling, signatures and state for Nexus Desktop.
`nexus-remote` uses it to choose a channel and check the signature of a downloaded `nexus-host`.
The Electron app uses separate update feeds. See [Desktop releases](../../apps/desktop-next/docs/RELEASE.md#where-it-is).

The core has no window, network, or system-clock dependency.
A host supplies time and a feed, then publishes snapshots to its windows.

`verify` checks an update file's minisign signature and signed version. `manifest` reads a channel's `latest.json`.
`ChannelChoice` is the person's Stable or Beta choice, and `Keys` picks the key that checks each feed.
The choice alone decides which feeds a build reads. No account decides it.
The `net` feature adds the network side. `host_download` fetches a server's Nexus host from the public downloads.
`http` reads a feed and downloads a file. The host's reqwest features supply TLS.
Every request to a feed carries `User-Agent: nexus-desktop/<version> (<os>-<arch>; <channel>)`: the installed version,
the platform as the feed names it, and the channel of the feed it goes to. Nothing else is in it.

Run `cargo test --locked -p nexus-desktop-updates --features net` from the repository root.
The tests use fake clocks and feeds, and a local fake HTTP feed.
The Electron app's release design and updater are in `apps/desktop-next/docs/RELEASE.md`.
