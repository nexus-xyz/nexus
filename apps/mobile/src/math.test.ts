import { describe, expect, it } from "vitest";
import { formula } from "./math";

describe("formulas", () => {
  it("draws TeX as SVG paths with its size, MathJax loaded at the first one", () => {
    const drawn = formula("x^2 + \\frac{a}{b}", false);
    expect(drawn?.svg).toMatch(/^<svg[^>]*viewBox=/);
    expect(drawn?.width).toBeGreaterThan(0);
    expect(drawn?.height).toBeGreaterThan(0);
    expect(formula("\\sum_{i=1}^n i", true)?.svg).toContain("<path");
  });

  it("says nothing for TeX it cannot read, or that is too long", () => {
    expect(formula("\\frac{a}{", false)).toBeUndefined();
    expect(formula("x".repeat(2_001), false)).toBeUndefined();
  });
});
