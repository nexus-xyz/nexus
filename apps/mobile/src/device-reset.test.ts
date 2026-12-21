import type { DeviceReset, E2eDevice } from "@nexus/kit";
import { b64u, fromB64u, generateDeviceKey, resetCancelMessage, verify } from "@nexus/kit/e2e";
import { describe, expect, it } from "vitest";
import { cancelResetBody, phoneSigner, resetText, shownReset } from "./device-reset";

const NOW = Date.parse("2026-12-18T12:00:00Z");
const reset = (over: Partial<DeviceReset> = {}): DeviceReset => ({
  id: "drs_1", tenantId: "ten_1", personId: "usr_ada", startedBy: "usr_admin", state: "waiting",
  createdAt: NOW, readyAt: Date.parse("2026-12-19T15:30:00"), expiresAt: NOW + 7 * 86_400_000, closedAt: null, closedBy: null, deviceId: null, ...over,
});
const phone = (over: Partial<E2eDevice> = {}): E2eDevice => ({
  id: "dev_phone", name: "iPhone", encryptionKey: "", signingKey: "", state: "trusted", approvedBy: null, approvalSignature: null,
  createdAt: "2026-11-01T00:00:00Z", approvedAt: null, revokedAt: null, ...over,
});

describe("device reset", () => {
  it("shows a waiting reset only, with when it is ready", () => {
    expect(shownReset(reset())?.id).toBe("drs_1");
    for (const state of ["canceled", "claimed", "expired", "a_later_state"]) expect(shownReset(reset({ state }))).toBeUndefined();
    expect(shownReset(null)).toBeUndefined();
    expect(resetText(reset())).toBe("An admin started a reset of your devices. It is ready at Dec 19, 3:30 PM. Not you? Cancel it.");
  });

  it("signs only as a trusted phone with a key", async () => {
    const holder = await generateDeviceKey();
    expect(phoneSigner(phone(), undefined)).toBeUndefined();
    expect(phoneSigner(undefined, holder)).toBeUndefined();
    expect(phoneSigner(phone({ state: "pending" }), holder)).toBeUndefined();
    expect(phoneSigner(phone(), holder)?.device.id).toBe("dev_phone");
  });

  it("signs Cancel reset with this phone's key", async () => {
    const holder = await generateDeviceKey();
    const signer = phoneSigner(phone(), holder)!;
    const canceled = await cancelResetBody(signer, "drs_1");
    expect(canceled).toMatchObject({ resetId: "drs_1", deviceId: "dev_phone" });
    expect(await verify(holder.signingKey, resetCancelMessage("drs_1"), fromB64u(canceled.signature)!)).toBe(true);
    expect(canceled.signature).not.toContain("=");
    expect(b64u(fromB64u(canceled.signature)!)).toBe(canceled.signature);
  });
});
