import { CoreError } from "@nexus/kit";
import { expect, it } from "vitest";
import { transientError } from "./connection-errors";

it("retries a lost connection, a timeout or a busy Gateway, and stops on a definite refusal", () => {
  expect(transientError(new TypeError("Network request failed"))).toBe(true);
  expect(transientError(Object.assign(new Error("deadline"), { name: "TimeoutError" }))).toBe(true);
  expect(transientError(new CoreError(503, "Unavailable"))).toBe(true);
  expect(transientError(new CoreError(429, "Slow down"))).toBe(true);
  expect(transientError(new CoreError(403, "Not allowed"))).toBe(false);
  expect(transientError(new CoreError(410, "Expired"))).toBe(false);
  expect(transientError(new Error("This phone was revoked."))).toBe(false);
});
