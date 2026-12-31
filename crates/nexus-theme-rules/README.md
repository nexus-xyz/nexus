# nexus-theme-rules

The colour theme and layout rules every Nexus app follows, in one crate so each app accepts and refuses the same
themes. It has no UI toolkit and no I/O, and it builds for `wasm32-unknown-unknown`.

## Background

A theme (a catalog manifest or an account theme) may carry an optional `background` next to `light`, `dark` and
`layout`: a pixel scene the app draws itself. Every field is required, and any other field is refused.

```json
"background": {
  "kind": "pixel-scene",
  "scene": "sha256:<64 lower-case hex>",
  "mask": "sha256:<64 lower-case hex>",
  "size": [384, 216],
  "horizon": 0.514,
  "sky": ["#24193f", "#4e2a66", "#b9466a", "#f8bd92"],
  "clouds": 1.1,
  "wind": 1
}
```

- `kind`: `"pixel-scene"`. Anything else, a field it may not hold, or a background that is not an object:
  `bad_background`.
- `scene`, `mask`: images by content hash, `sha256:` and 64 lower-case hex digits (`bad_asset`). The rules check the
  syntax only and never fetch anything; the server validates the assets.
- `size`: `[width, height]` in art pixels, whole numbers, width 64 to 512, height 64 to 288 (`bad_size`).
- `horizon`: 0.2 to 0.8, the share of the height where the sky meets the land (`bad_horizon`).
- `sky`: 2 to 6 colours, `#rrggbb` only, top of the sky to the horizon (`bad_sky`, at the list or at the colour).
- `clouds`: 0 to 4 art pixels per second; `wind`: 0 to 1 (`bad_motion`).

Stored, the fields are in that order, sky colours lower-cased, and a whole number written as an integer (`1.0`
becomes `1`), so every reader writes the stored theme the same way.

JavaScript apps use the TypeScript port in the kit (`packages/kit/src/theme-rules/`).

## Fixtures

`packages/kit/fixtures/theme-rules/` holds the cases every implementation must agree on, in Rust or any other
language. This crate and the TypeScript port run the same files.

- Each file is `{ "suite", "about", "cases": [{ "name", "input", "expect", "pending"? }] }`.
- Suites: `account_theme` and `catalog_manifest` (a theme, each with its token set), `layout`, `account` (the
  account's choice). `server/` holds the server's forms: `catalog_stored` and `account_write`. `attacks/` holds
  hostile input that must be refused.
- `expect.ok` true: the input is accepted. Each other field in `expect` must equal what the implementation reports:
  `modes` (`["light"]`, `["dark"]` or both, in that order), `layout` and `background` (whether a theme carries one),
  `layoutJson` and `backgroundJson` (each as stored), `focus` and
  `tools` (a layout's), `worn` (the id an account puts on, or `null` for Nexus's own look). Fields it leaves out are
  not checked.
- `expect.ok` false: the input is refused with `expect.code`. `expect.at` is where the first refusal applies.
  `expect.codes` lists every refusal, in any order. The codes are listed on `Refusal`.
- `pending`: the rules do not meet the case yet, and the text says why. The runners check that the case still fails.
  Remove the flag in the change that makes the rules meet it.
- `tests/fixtures.rs` runs them for this crate; `packages/kit/src/theme-rules/theme-rules.test.ts` runs them for
  TypeScript.
