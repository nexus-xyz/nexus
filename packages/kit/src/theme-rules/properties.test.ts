// Property tests, as the Rust crate's tests/properties.rs: hostile input never throws, and what the rules accept comes
// out inert (lower-case hex colours, known keys) and the same when it is checked again.
import fc from "fast-check";
import { describe, expect, it } from "vitest";
import { check, type ThemeRulesKind } from "./index";

const KINDS: ThemeRulesKind[] = ["account_theme", "catalog_manifest", "layout", "account", "catalog_stored", "account_write"];
const RUNS = { numRuns: 512, seed: 0x7e3e5eed };

const fragment = fc.constantFrom("url(x)", "var(--x)", "<b>", "javascript:", "\u{202e}", "\u{200b}", "\u{0}", "#fff", "#FFFFFF", "rgb(0 0 0)", "oklch(50% 0.1 90)", "https://arxiv.org/", "__proto__");
const text = fc.oneof(fc.string(), fragment);
const json = fc.letrec((tie) => ({
  value: fc.oneof({ depthSize: "small" }, fc.constant(null), fc.boolean(), fc.double(), text, fc.array(tie("value"), { maxLength: 4 }), fc.dictionary(fc.oneof(text, fc.constantFrom("version", "name", "dark", "light", "layout", "nx-bg", "nx-fg", "main", "text", "focus", "selected", "imported")), tie("value"), { maxKeys: 5 })),
})).value;

/** A valid account theme with one field replaced by hostile input. */
const mutated = fc.record({
  key: fc.constantFrom("name", "description", "dark", "layout", "background", "version"),
  value: json,
}).map(({ key, value }) => ({ version: 1, name: "Base", dark: { "nx-bg": "#101820", "nx-fg": "#e8e8e8" }, [key]: value }));

const HEX = /^#[0-9a-f]{6}([0-9a-f]{2})?$/;

describe("the theme rules on hostile input", () => {
  it("never throw, and always answer ok or a refusal with a code", () => {
    fc.assert(fc.property(fc.constantFrom(...KINDS), json, (kind, input) => {
      const got = check(kind, input);
      expect(got.ok || (typeof got.code === "string" && got.code !== "")).toBe(true);
    }), RUNS);
  });

  it("give back an accepted account theme as lower-case hex, the same when checked again", () => {
    fc.assert(fc.property(mutated, (input) => {
      const got = check("account_theme", input);
      if (!got.ok) return;
      const stored = got.json as Record<string, unknown>;
      expect(Object.keys(stored).every((key) => ["version", "name", "description", "light", "dark", "layout", "background"].includes(key))).toBe(true);
      for (const mode of ["light", "dark"]) {
        for (const colour of Object.values((stored[mode] ?? {}) as Record<string, string>)) expect(colour).toMatch(HEX);
      }
      expect(check("account_theme", stored)).toMatchObject({ ok: true, json: stored });
    }), RUNS);
  });
});
