import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { gatewayOrigin } from "./protocol";

/**
 * The shared Gateway-origin cases (`origin-v1.fixture.json`, `[{ input, origin }]`, written by the computer side): the
 * prologue and Gateway's proof bind the browser's origin of Gateway's address, so both sides must read every case the
 * same way. Skipped while the file is absent.
 */
const FIXTURE = new URL("./origin-v1.fixture.json", import.meta.url);

describe.skipIf(!existsSync(FIXTURE))("the shared Gateway origin cases", () => {
  it("reads each address as the computer does", () => {
    const cases = JSON.parse(readFileSync(FIXTURE, "utf8")) as { input: string; origin: string }[];
    expect(cases.length).toBeGreaterThan(0);
    for (const { input, origin } of cases) expect([input, gatewayOrigin(input)]).toEqual([input, origin]);
  });
});
