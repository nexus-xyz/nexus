import { CoreError } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import { CLOUD_OFF, cloudOff } from "./cloud-off";

describe("cloudOff", () => {
  it("reads a Gateway without cloud sessions, an organization that has them off and a role that may not use them as off", () => {
    expect(cloudOff(new CoreError(404, "not found"))).toBe(true);
    expect(cloudOff(new CoreError(403, "cloud machines are not enabled for this organization", "cloud_not_enabled"))).toBe(true);
    // Gateway's role check: `CoreError::forbidden(..).with_code("role_required")`.
    expect(cloudOff(new CoreError(403, "your role may not use cloud machines", "role_required"))).toBe(true);
    expect(cloudOff(new CoreError(403, "role required", "forbidden"))).toBe(true);
    expect(cloudOff(new CoreError(403, "role required"))).toBe(true);
  });

  it("leaves a refusal that says what to fix, and a failed call, to the error's own words", () => {
    expect(cloudOff(new CoreError(403, "connect GitHub", "github_connection_required"))).toBe(false);
    expect(cloudOff(new CoreError(403, "no access", "repo_setup_unavailable"))).toBe(false);
    expect(cloudOff(new CoreError(500, "boom"))).toBe(false);
    expect(cloudOff(new CoreError(429, "busy", "cloud_trial_busy"))).toBe(false);
    expect(cloudOff(new Error("offline"))).toBe(false);
    expect(cloudOff(undefined)).toBe(false);
  });

  it("states the fact, with no pointer to pay or to an error", () => {
    expect(CLOUD_OFF).not.toMatch(/billing|credits|card|plan|buy|pay|error|failed/i);
  });
});
