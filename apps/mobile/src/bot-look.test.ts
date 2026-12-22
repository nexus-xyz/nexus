import { describe, expect, it } from "vitest";
import { LOOKS, lookOf, lookStrokes, nextLook, parseLook } from "./bot-look";

function reach(points: [number, number][]): number {
  return points.reduce((max, [x, y]) => Math.max(max, Math.hypot(x, y)), 0);
}

describe("bot looks", () => {
  it("reads the desktop keys, including the canvas names", () => {
    expect(parseLook("orbit")).toBe("orbit");
    expect(parseLook("Iris")).toBe("orbit");
    expect(parseLook(" lens ")).toBe("lens");
    expect(parseLook("ice")).toBe("triangle");
    for (const look of LOOKS) expect(parseLook(look)).toBe(look);
  });

  it("keeps one look for an id that has none saved", () => {
    expect(lookOf("orbit", "bot_1")).toBe("orbit");
    expect(lookOf(null, "bot_42")).toBe(lookOf("smiley", "bot_42"));
    const seen = new Set(Array.from({ length: 60 }, (_, i) => lookOf(null, `bot_${i}`)));
    expect(seen.size).toBe(LOOKS.length);
  });

  it("gives a new bot the next unused shape", () => {
    expect(nextLook([])).toBe("triangle");
    expect(nextLook(["triangle", "pentagon"])).toBe("diamond");
    expect(nextLook([...LOOKS, "triangle"])).toBe("diamond");
  });

  it("nests each layer inside the last", () => {
    for (const look of LOOKS) {
      for (const size of [16, 24, 48, 96]) {
        const lines = lookStrokes(look, size);
        const expected = size <= 20 ? 3 : size <= 32 ? 4 : size <= 56 ? 6 : 11;
        expect(lines, `${look} at ${size}`).toHaveLength(expected);
        for (let i = 1; i < lines.length; i += 1) {
          const outer = lines[i - 1];
          const inner = lines[i];
          if (!outer || !inner) continue;
          expect(reach(inner.points)).toBeLessThan(reach(outer.points));
        }
      }
    }
  });
});
