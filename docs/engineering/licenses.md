# License policy for Nexus's code

This page says which license Nexus's own code carries, and how a file shows it.
It is for anyone who adds a crate, a package or a file, and for legal review of the published source.
The policy was approved by legal.

## The license

- Nexus's own Rust crates are MIT. Each crate says so in its `Cargo.toml`, with `license = "MIT"`.
- Nexus Desktop (`apps/desktop-next`), the CLI and the phone app are MIT.
- The repository carries the license text once, as `LICENSE` at its root, with a `NOTICE` beside it.
  MIT needs no `NOTICE` of its own. The file stays because third-party code needs its notices.
- Code that a project offers under "Apache-2.0 OR MIT" is taken under MIT, the same license as ours.
- Contributions come in under the same license, with a Developer Certificate of Origin sign-off on each commit.
  [CONTRIBUTING.md](../../CONTRIBUTING.md) says how.

## File headers

- A file Nexus wrote has no license header. The package's `license` field and the root `LICENSE` cover it.
- A file copied or adapted from another project keeps that project's license.
  Its first comment names the source, the license and the copyright line.
  The project also gets an entry in `NOTICE`.
- Do not add `SPDX-License-Identifier` lines to Nexus files one by one. If legal asks for them, add them to every
  file in one change, with a check, so that they never drift.

## The checks

- `cargo deny --locked check licenses sources` (`deny.toml`) checks every Rust crate the workspace builds,
  Nexus's crates included. A crate with no license, or a license outside the allowed list, fails.
- The Electron app's `NOTICE` names third-party marks and fonts. The build writes its npm notices with
  `apps/desktop-next/vite.notices.ts`.
