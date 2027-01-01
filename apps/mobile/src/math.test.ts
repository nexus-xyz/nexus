import { existsSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { formula } from "./math";

// MathJax is the app's own dependency. The root test run (CI's "tests (kit and app)") comes before the app's install.
const installed = existsSync(new URL("../node_modules/mathjax-full/package.json", import.meta.url));

describe.skipIf(!installed)("formulas", () => {
  it("draws TeX as SVG paths with its size, MathJax loaded at the first one", () => {
    const drawn = formula("x^2 + \\frac{a}{b}", false);
    expect(drawn?.svg).toMatch(/^<svg[^>]*viewBox=/);
    expect(drawn?.width).toBeGreaterThan(0);
    expect(drawn?.height).toBeGreaterThan(0);
    expect(formula("\\sum_{i=1}^n i", true)?.svg).toContain("<path");
  });
});

describe("formulas that are not drawn", () => {
  it("says nothing for TeX it cannot read, or that is too long", () => {
    expect(formula("\\frac{a}{", false)).toBeUndefined();
    expect(formula("x".repeat(2_001), false)).toBeUndefined();
  });
});
