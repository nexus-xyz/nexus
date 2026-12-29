// The parity proof: every case in crates/nexus-theme-rules/fixtures, run through the WebAssembly build, answers what
// the Rust test (crates/nexus-theme-rules/tests/fixtures.rs) says it must.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { loadThemeRules, type ThemeRulesKind } from "./index";

type Case = { name: string; input: unknown; expect: { ok: boolean; code?: string } & Record<string, unknown> };
type Suite = { suite: ThemeRulesKind; cases: Case[] };

const FIXTURES = fileURLToPath(new URL("../../../../crates/nexus-theme-rules/fixtures/", import.meta.url));
const suites: Suite[] = readdirSync(FIXTURES)
  .filter((name) => name.endsWith(".json"))
  .sort()
  .map((name) => JSON.parse(readFileSync(join(FIXTURES, name), "utf8")) as Suite);

describe("the theme rules through WebAssembly", () => {
  it("runs at least the cases the Rust test runs", () => {
    expect(suites.reduce((sum, suite) => sum + suite.cases.length, 0)).toBeGreaterThanOrEqual(60);
  });

  for (const suite of suites) {
    for (const fixture of suite.cases) {
      it(`${suite.suite}: ${fixture.name}`, async () => {
        const rules = await loadThemeRules();
        const got = rules.check(suite.suite, fixture.input);
        if (fixture.expect.ok) {
          expect(got.ok, JSON.stringify(got)).toBe(true);
          for (const [field, want] of Object.entries(fixture.expect)) {
            if (field !== "ok") expect((got as Record<string, unknown>)[field], field).toEqual(want);
          }
        } else {
          expect(got.ok, JSON.stringify(got)).toBe(false);
          if (got.ok) return;
          expect(got.code).toBe(fixture.expect.code);
          // `codes`: every refusal, in any order.
          const codes = fixture.expect.codes as string[] | undefined;
          if (codes) expect([...got.codes].sort()).toEqual([...codes].sort());
        }
      });
    }
  }

  it("answers contrast as WCAG does", async () => {
    const rules = await loadThemeRules();
    expect(rules.contrast("#000000", "#ffffff")).toBeCloseTo(21, 5);
    expect(rules.contrast("no colour", "#ffffff")).toBeNaN();
  });

  // As crates/nexus-theme-rules/src/page_notice_tests.rs.
  describe("the page notice", () => {
    const theme = (url: string, openOnStart?: boolean) => ({
      version: 1,
      name: "Research",
      dark: { "nx-bg": "#000000" },
      layout: { focus: { tool: "browser", url, ...(openOnStart === undefined ? {} : { openOnStart }) } },
    });
    const page = async (url: string, openOnStart?: boolean) => (await loadThemeRules()).themePage("custom-research", theme(url, openOnStart))!;

    it("asks nothing for a theme without a page", async () => {
      const rules = await loadThemeRules();
      expect(rules.themePage("custom-plain", { version: 1, name: "Plain", layout: { focus: { tool: "terminal" } } })).toBeNull();
      expect(rules.themePage("custom-plain", { name: "Plain" })).toBeNull();
      expect(rules.decide(null, false, null, "picked")).toBe("nothing");
      expect(rules.decide(null, false, null, "synced")).toBe("nothing");
    });

    it("trusts only Nexus's and verified catalog themes", async () => {
      const rules = await loadThemeRules();
      expect([rules.trusted("nexus"), rules.trusted("verified")]).toEqual([true, true]);
      expect([rules.trusted("community"), rules.trusted(""), rules.trusted(null)]).toEqual([false, false, false]);
    });

    it("decides as the rules do", async () => {
      const rules = await loadThemeRules();
      const one = await page("https://arxiv.org/list/cs.AI/recent");
      expect(one).toMatchObject({ theme: "custom-research", name: "Research", url: "https://arxiv.org/list/cs.AI/recent", onStart: true });
      expect(rules.decide(one, true, null, "synced")).toBe("open");
      expect(rules.decide(one, false, null, "picked")).toBe("ask");
      expect(rules.decide(one, false, "agreed", "synced")).toBe("open");
      expect(rules.decide(one, false, null, "synced")).toBe("offer");
      expect(rules.decide(one, false, "not_now", "synced")).toBe("closed");
      expect(rules.decide(one, false, "not_now", "picked")).toBe("ask");
      const later = await page("https://arxiv.org/", false);
      expect(rules.decide(later, false, null, "picked")).toBe("ask");
      expect(rules.decide(later, false, null, "synced")).toBe("nothing");
    });

    it("tells versions apart, and shows the host and never the path", async () => {
      const rules = await loadThemeRules();
      expect((await page("https://arxiv.org/a")).hash).not.toBe((await page("https://arxiv.example/a")).hash);
      expect(rules.pageHost(await page("https://Arxiv.org./list/cs.AI/recent?q=1#top"))).toBe("arxiv.org");
      expect(rules.pageHost(await page("https://arxiv.org:8443/x"))).toBe("arxiv.org");
    });
  });

  it("refuses text that is not JSON, and a kind it does not know", async () => {
    const rules = await loadThemeRules();
    expect(rules.check("layout" as ThemeRulesKind, undefined)).toMatchObject({ ok: false });
    expect(rules.check("radio" as ThemeRulesKind, {})).toMatchObject({ ok: false, code: "unknown_kind", at: "radio", codes: ["unknown_kind"] });
  });
});
