// The parity proof: every case in packages/kit/fixtures/theme-rules answers what the Rust test
// (crates/nexus-theme-rules/tests/fixtures.rs) says it must, from the same files.
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import type { Json } from "./json";
import { check, contentHash, contrast, loadThemeRules, type ThemeRulesAnswer, type ThemeRulesKind } from "./index";

type Expect = { ok: boolean; code?: string; at?: string; codes?: string[] } & Record<string, unknown>;
type Case = { name: string; input: Json; expect: Expect; pending?: string };
type Suite = { suite: ThemeRulesKind | "content_hash"; cases: Case[] };

/** What a case's input gives: `check`'s answer, or for `content_hash` the page notice's fingerprint. */
const answer = (suite: Suite["suite"], input: Json): ThemeRulesAnswer =>
  suite === "content_hash" ? { ok: true, hash: contentHash(input) } : check(suite, input);

const FIXTURES = fileURLToPath(new URL("../../fixtures/theme-rules/", import.meta.url));

function suitesIn(dir: string): Suite[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((name) => name.endsWith(".json"))
    .sort()
    .map((name) => JSON.parse(readFileSync(join(dir, name), "utf8")) as Suite);
}

const suites = ["", "server", "attacks"].flatMap((dir) => suitesIn(join(FIXTURES, dir)));

/** Where `got` differs from what the case expects, or `null` when the case holds. */
function mismatch(want: Expect, got: ThemeRulesAnswer): string | null {
  if (want.ok) {
    if (!got.ok) return `refused (${JSON.stringify(got.refusals)})`;
    for (const [field, value] of Object.entries(want)) {
      if (field === "ok") continue;
      try {
        expect(got[field], field).toEqual(value);
      } catch {
        return `${field}: got ${JSON.stringify(got[field])}, want ${JSON.stringify(value)}`;
      }
    }
    return null;
  }
  if (got.ok) return `accepted (${JSON.stringify(got)}), expected ${want.code}`;
  if (got.code !== want.code) return `${JSON.stringify(got.refusals)}, expected ${want.code}`;
  if (want.at !== undefined && got.at !== want.at) return `at ${JSON.stringify(got.at)}, expected ${JSON.stringify(want.at)}`;
  if (want.codes && [...got.codes].sort().join() !== [...want.codes].sort().join()) {
    return `every refusal: ${got.codes.join()}, expected ${want.codes.join()}`;
  }
  return null;
}

describe("the theme rules", () => {
  it("runs at least the cases the Rust test runs", () => {
    expect(suites.reduce((sum, suite) => sum + suite.cases.length, 0)).toBeGreaterThanOrEqual(60);
  });

  for (const suite of suites) {
    for (const fixture of suite.cases) {
      it(`${suite.suite}: ${fixture.name}`, () => {
        const wrong = mismatch(fixture.expect, answer(suite.suite, fixture.input));
        // `pending`: a case the rules do not meet yet. It must still fail, so the flag goes once they meet it.
        if (fixture.pending) expect(wrong, "holds now; remove its `pending`").not.toBeNull();
        else expect(wrong).toBeNull();
      });
    }
  }

  it("answers contrast as WCAG does", () => {
    expect(contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(contrast("rgb(0 0 0)", "#fff")).toBeCloseTo(21, 5);
    expect(contrast("no colour", "#ffffff")).toBeNaN();
  });

  it("refuses input with no JSON form, and a kind it does not know", async () => {
    const rules = await loadThemeRules();
    expect(rules.check("layout", undefined)).toMatchObject({ ok: false, code: "not_object" });
    expect(rules.check("layout", { focus: { tool: 1n } })).toMatchObject({ ok: false, code: "not_json" });
    const cycle: Record<string, unknown> = {};
    cycle.self = cycle;
    expect(rules.check("layout", cycle)).toMatchObject({ ok: false, code: "not_json" });
    expect(rules.check("account_theme", { version: 1, name: "A\ud800", dark: { "nx-bg": "#101820" } })).toMatchObject({ ok: false, code: "not_json" });
    expect(rules.check("radio" as ThemeRulesKind, {})).toMatchObject({ ok: false, code: "unknown_kind", at: "radio", codes: ["unknown_kind"] });
  });

  it("reads own keys only: an inherited key is never a theme's", () => {
    const inherited = Object.create({ version: 1, name: "Proto", dark: { "nx-bg": "#101820" } }) as object;
    expect(check("account_theme", inherited)).toMatchObject({ ok: false, code: "bad_version" });
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
  });

  it("gives back a stored theme unchanged", () => {
    const first = check("account_theme", { version: 1, name: " Ink ", description: " Dark ", dark: { "nx-fg": "#EEE", "nx-bg": "rgb(16 24 32)" }, layout: { focus: { tool: "browser", width: 0.5, url: "https://arxiv.org/" } } });
    expect(first.ok).toBe(true);
    if (!first.ok) return;
    expect(first.json).toEqual({ version: 1, name: "Ink", description: "Dark", dark: { "nx-bg": "#101820", "nx-fg": "#eeeeee" }, layout: { focus: { tool: "browser", width: 0.5, url: "https://arxiv.org/" } } });
    expect(check("account_theme", first.json)).toMatchObject({ ok: true, json: first.json });
  });
});
