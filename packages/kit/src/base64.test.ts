import { describe, expect, it } from "vitest";
import { base64 } from "./base64";

describe("base64", () => {
  it("writes standard padded base64 at every length", () => {
    for (let length = 0; length < 70; length++) {
      const bytes = Uint8Array.from({ length }, (_, i) => (i * 37 + length) & 255);
      expect(base64(bytes)).toBe(Buffer.from(bytes).toString("base64"));
    }
  });
});
