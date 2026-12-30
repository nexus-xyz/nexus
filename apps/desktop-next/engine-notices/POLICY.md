# License policy for the Nexus desktop engine

Use this guide when you add code or dependencies to `nexus-host` or review its notices.
Electron ships the engine notices as `ENGINE_THIRD_PARTY_NOTICES.txt`.
The app build writes separate notices for npm packages.

## Source files

- Declare `license = "MIT"` in each Nexus crate. The repository's `LICENSE` covers Nexus code.
- Do not add license headers or individual SPDX tags to files that Nexus wrote.
- Keep the original license on copied or adapted files. Name the source, license and copyright in the first comment.
  Add the attribution to `NOTICE` and include the license in the engine notices.
- Keep the license files of vendored crates. Mark changes with comments that start with `Nexus`.
- Choose MIT when a project offers `Apache-2.0 OR MIT`.
- Contribute under the same license. Sign each commit as [CONTRIBUTING.md](../../../CONTRIBUTING.md) requires.

## Generate and check the notices

Run these commands from the repository root with Python 3.11 or later and `cargo-about` 0.9.3 on `PATH`:

```sh
cargo fetch --locked
cargo deny --locked check licenses sources
python3 apps/desktop-next/engine-notices/notices.py
python3 apps/desktop-next/engine-notices/notices.py --check
```

`cargo deny` checks the licenses and sources against `deny.toml`.
The generator checks the license of each Nexus crate in the engine, including private crates.
It compares the notices with the normal dependencies for each target in `inputs.toml`.
`--check` also fails if the committed file differs from the generated text.

When you change the engine, check the targets and features against `.github/workflows/desktop-next-engine.yml`.
Review bundled code and data for notices that Cargo cannot find.
List those in `inputs.toml` and commit `THIRD_PARTY_NOTICES.txt` with the change.
