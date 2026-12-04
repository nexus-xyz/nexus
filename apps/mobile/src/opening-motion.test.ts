import { describe, expect, it } from "vitest";
import { cubicBezier, layerLight, stage } from "./opening-motion";

describe("a stage of the opening", () => {
  it("holds at its ends", () => {
    expect(stage(0, 200, 600)).toBe(0);
    expect(stage(400, 200, 600)).toBeCloseTo(0.5);
    expect(stage(900, 200, 600)).toBe(1);
  });
});

describe("a CSS cubic-bezier", () => {
  it("starts at 0 and ends at 1", () => {
    expect(cubicBezier(0, 0, 0.2, 1, 0)).toBe(0);
    expect(cubicBezier(0, 0, 0.2, 1, 1)).toBe(1);
  });

  it("is the straight line for linear control points", () => {
    for (const t of [0.1, 0.3, 0.5, 0.9]) expect(cubicBezier(0.25, 0.25, 0.75, 0.75, t)).toBeCloseTo(t, 4);
  });

  it("eases out: the settle is past half way by a quarter of the time", () => {
    expect(cubicBezier(0, 0, 0.2, 1, 0.25)).toBeGreaterThan(0.5);
  });

  it("only rises", () => {
    let last = 0;
    for (let step = 1; step <= 100; step++) {
      const value = cubicBezier(0.2, 0.7, 0.2, 1, step / 100);
      expect(value).toBeGreaterThanOrEqual(last - 1e-9);
      last = value;
    }
  });
});

describe("the mark's layers lighting", () => {
  const LAYERS = 11;
  const light = (layer: number, t: number) => layerLight(layer, LAYERS, t, 70, 280);

  it("lights the core first and the rim last", () => {
    expect(light(LAYERS - 1, 100)).toBeGreaterThan(0);
    expect(light(0, 100)).toBe(0);
    expect(light(0, 700)).toBe(0);
    expect(light(0, 840)).toBeGreaterThan(0.5);
  });

  it("is fully lit once the rim has risen", () => {
    for (let layer = 0; layer < LAYERS; layer++) expect(light(layer, 980)).toBe(1);
  });
});
