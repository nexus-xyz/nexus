import { describe, expect, it } from "vitest";
import { computerIssue, computerState, issueText, issueWords, STATE_DETAIL, STATE_WORDS } from "./computer-status";

describe("what the phone says about each computer", () => {
  it("names a verified computer's state: online, offline, or Remote control off", () => {
    expect(STATE_WORDS[computerState({ enabled: true }, true)]).toBe("Online");
    expect(STATE_WORDS[computerState({ enabled: true }, false)]).toBe("Offline");
    expect(computerState({ enabled: false }, true)).toBe("off");
    expect(STATE_DETAIL.off).toBe("Remote control is off on this computer.");
  });

  it("keeps a computer that does not verify, with its listed name and why", () => {
    expect(computerIssue({ computerId: "c1", runnerDeviceId: "dev_mac", name: " MacBook " }, { reason: "untrusted" }))
      .toEqual({ computerId: "c1", runnerDeviceId: "dev_mac", name: "MacBook", problem: { reason: "untrusted" } });
    expect(computerIssue(null, { reason: "invalid" })).toEqual({ computerId: "", name: "A computer", problem: { reason: "invalid" } });
    expect(computerIssue({ name: 7 }, { reason: "invalid" }).name).toBe("A computer");
  });

  it("says what fixes each reason", () => {
    expect(issueText({ reason: "organization", tenantId: "t" }, "Acme")).toBe("This computer is signed in to Acme. Switch to it to use this computer.");
    expect(issueText({ reason: "organization", tenantId: "t" })).toContain("another organization");
    expect(issueText({ reason: "unconfirmed" })).toContain("Confirm the device that approved this phone");
    expect(issueText({ reason: "untrusted" })).toContain("Connect them again");
    expect(issueText({ reason: "invalid" })).toContain("Couldn't verify");
    expect(issueWords({ reason: "unconfirmed" })).toBe("Not trusted yet");
  });
});
