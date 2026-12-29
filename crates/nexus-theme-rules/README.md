# nexus-theme-rules

The colour theme and layout rules every Nexus app follows, in one crate so each app accepts and refuses the same
themes. It has no UI toolkit and no I/O, and it builds for `wasm32-unknown-unknown`.

The desktop app uses it today (`crates/nexus-desktop-ui`: `colour_theme`, `colour_theme_account`,
`colour_theme_builtin`, `theme_layout`), and keeps only what draws: the palette mapping and the worn theme.
JavaScript apps use the TypeScript port in the kit (`packages/kit/src/theme-rules/`).

## Fixtures

`packages/kit/fixtures/theme-rules/` holds the cases every implementation must agree on, in Rust or any other
language. This crate and the TypeScript port run the same files.

- Each file is `{ "suite", "about", "cases": [{ "name", "input", "expect", "pending"? }] }`.
- Suites: `account_theme` and `catalog_manifest` (a theme, each with its token set), `layout`, `account` (the
  account's choice). `server/` holds the server's forms: `catalog_stored` and `account_write`. `attacks/` holds
  hostile input that must be refused.
- `expect.ok` true: the input is accepted. Each other field in `expect` must equal what the implementation reports:
  `modes` (`["light"]`, `["dark"]` or both, in that order), `layout` (whether a manifest carries one), `focus` and
  `tools` (a layout's), `worn` (the id an account puts on, or `null` for Nexus's own look). Fields it leaves out are
  not checked.
- `expect.ok` false: the input is refused with `expect.code`. `expect.at` is where the first refusal applies.
  `expect.codes` lists every refusal, in any order. The codes are listed on `Refusal`.
- `pending`: the rules do not meet the case yet, and the text says why. The runners check that the case still fails.
  Remove the flag in the change that makes the rules meet it.
- `tests/fixtures.rs` runs them for this crate; `packages/kit/src/theme-rules/theme-rules.test.ts` runs them for
  TypeScript.
