import type { NotificationItem } from "@nexus/kit";
import { describe, expect, it, vi } from "vitest";
import { itemTarget, kindLook, shownGroup, shownItem } from "./inbox";
import { itemLanding, onScreen, pushData, pushLanding } from "./push";
import { registerPushDevice, revokePushDevice } from "./push-device";

const item = (fields: Partial<NotificationItem>): NotificationItem => ({
  id: "ntf_1", kind: "sessions.needs_you", group: "my_sessions", subjectText: "A session needs you", subject: { type: "user", id: "usr_1" },
  sources: [{ type: "session", machineId: "cm_1", threadId: "t_1", seq: 7 }], count: 1, createdAt: "2026-11-30T12:00:00Z", updatedAt: "2026-11-30T12:00:00Z", ...fields,
});

describe("a push's data", () => {
  it("reads the payload's ids wherever the platform put them, text only", () => {
    expect(pushData({ kind: "sessions.needs_you", eventId: "ntf_1", path: "/app" })).toEqual({ kind: "sessions.needs_you", eventId: "ntf_1", path: "/app" });
    // iOS: Gateway's keys at the payload's top, or under `data`; the first place that has one wins.
    expect(pushData({}, { aps: { alert: "x" }, data: { machineId: "cm_1", threadId: "t_1" }, eventId: 7 })).toEqual({ machineId: "cm_1", threadId: "t_1" });
    expect(pushData(null, undefined, "text")).toEqual({});
  });
});

describe("where a tap on a push lands", () => {
  it("opens the session a push names, with its requests open when it needs you", () => {
    expect(pushLanding({ kind: "sessions.needs_you", machineId: "cm_1", threadId: "t_1" }, true)).toEqual({
      kind: "screen", target: { pathname: "/cloud-sessions/[id]", params: { id: "cm_1", thread: "t_1", ask: "1" } },
    });
    expect(pushLanding({ kind: "sessions.failed", path: "/app/sessions/cm_9/t_abc" }, true)).toEqual({
      kind: "screen", target: { pathname: "/cloud-sessions/[id]", params: { id: "cm_9", thread: "t_abc" } },
    });
    expect(pushLanding({ path: "/v1/cloud/machines/cm_2/history/t_2/events" }, true)).toMatchObject({ target: { params: { id: "cm_2", thread: "t_2" } } });
  });

  it("opens the Inbox for a session's push in a build without cloud sessions", () => {
    expect(pushLanding({ kind: "sessions.needs_you", machineId: "cm_1", threadId: "t_1" }, false)).toEqual({ kind: "inbox" });
    expect(pushLanding({ path: "/app/sessions/cm_9/t_abc" }, false)).toEqual({ kind: "inbox" });
    expect(pushLanding({ kind: "sessions.finished", eventId: "ntf_1" }, false)).toEqual({ kind: "inbox" });
    // Other pushes land as before.
    expect(pushLanding({ kind: "usage.budget_near", eventId: "ntf_2" }, false)).toEqual({ kind: "item", eventId: "ntf_2", pushKind: "usage.budget_near" });
  });

  it("reads the inbox item when the push names only it, and opens the Inbox when it names nothing", () => {
    expect(pushLanding({ kind: "sessions.needs_you", eventId: "ntf_1", path: "/app" }, true)).toEqual({ kind: "item", eventId: "ntf_1", pushKind: "sessions.needs_you" });
    expect(pushLanding({ path: "/app/usage" })).toEqual({ kind: "inbox" });
  });

  it("finds the item's session, and the Inbox when the item is gone or opens on the web", () => {
    expect(itemLanding([item({})], "ntf_1", true)).toEqual({ pathname: "/cloud-sessions/[id]", params: { id: "cm_1", thread: "t_1", ask: "1" } });
    expect(itemLanding([item({})], "ntf_1", false)).toBe("/inbox");
    expect(itemLanding([item({})], "ntf_gone")).toBe("/inbox");
    expect(itemLanding([item({ sources: [{ type: "approval", approvalId: "apr_1" }] })], "ntf_1")).toBe("/inbox");
  });
});

describe("the screen in front", () => {
  it("is the push's screen when its path and thread match", () => {
    const target = { pathname: "/cloud-sessions/[id]" as const, params: { id: "cm_1", thread: "t_1", ask: "1" } };
    expect(onScreen(target, "/cloud-sessions/cm_1", { id: "cm_1", thread: "t_1" })).toBe(true);
    expect(onScreen(target, "/cloud-sessions/cm_1", { id: "cm_1", thread: "t_2" })).toBe(false);
    expect(onScreen(target, "/cloud-sessions/cm_2", { id: "cm_2", thread: "t_1" })).toBe(false);
    expect(onScreen({ pathname: "/artifact/[id]", params: { id: "a_1" } }, "/artifact/a_1", { id: "a_1" })).toBe(true);
    expect(onScreen("/inbox", "/inbox", {})).toBe(true);
    expect(onScreen("/inbox", "/spend", {})).toBe(false);
  });
});

describe("a session's item in the inbox", () => {
  it("is not shown, and opens nothing, in a build without cloud sessions", () => {
    expect(shownItem(item({}), false)).toBe(false);
    expect(shownItem(item({}), true)).toBe(true);
    expect(shownItem(item({ kind: "member.joined", sources: [{ type: "member", userId: "usr_2" }] }), false)).toBe(true);
    expect(itemTarget(item({}), false)).toBeUndefined();
    expect(shownGroup("my_sessions", false)).toBe(false);
    expect(shownGroup("usage_and_billing", false)).toBe(true);
    expect(shownGroup("my_sessions", true)).toBe(true);
  });

  it("opens the session, and asks only when it needs you", () => {
    expect(itemTarget(item({ kind: "sessions.finished" }), true)).toEqual({ pathname: "/cloud-sessions/[id]", params: { id: "cm_1", thread: "t_1" } });
    expect(kindLook(item({}))).toEqual({ icon: "chats", where: "Sessions", attention: true });
    expect(kindLook(item({ kind: "sessions.finished" })).attention).toBeUndefined();
  });
});

describe("this phone as a push device", () => {
  /** One sign-in's Gateway client: each organization holds its own device. */
  const signIn = (id: string) => {
    const device = { id, platform: "ios" as const, createdAt: "", lastSeenAt: "" };
    return {
      registerNotificationDevice: vi.fn(async () => device),
      revokeNotificationDevice: vi.fn(async () => device),
    };
  };

  it("registers with the sign-in, and sign-out revokes it once, as signed out", async () => {
    const artifacts = signIn("ndv_1");
    expect(await registerPushDevice(artifacts, "ios", "apns-token")).toBe("ndv_1");
    expect(artifacts.registerNotificationDevice).toHaveBeenCalledWith("ios", "apns-token");
    await revokePushDevice(artifacts);
    await revokePushDevice(artifacts);
    expect(artifacts.revokeNotificationDevice).toHaveBeenCalledTimes(1);
    expect(artifacts.revokeNotificationDevice).toHaveBeenCalledWith("ndv_1", "signed_out");
  });

  it("revokes the old organization's device on a switch, and sign-out then revokes the new one", async () => {
    const personal = signIn("ndv_personal");
    const acme = signIn("ndv_acme");
    await registerPushDevice(personal, "ios", "apns-token");
    // The new organization's registration lands first; the switch then gives up the old sign-in.
    await registerPushDevice(acme, "ios", "apns-token");
    await revokePushDevice(personal);
    expect(personal.revokeNotificationDevice).toHaveBeenCalledWith("ndv_personal", "signed_out");
    expect(acme.revokeNotificationDevice).not.toHaveBeenCalled();
    await revokePushDevice(acme);
    expect(acme.revokeNotificationDevice).toHaveBeenCalledWith("ndv_acme", "signed_out");
  });

  it("revokes the old organization's device on a switch, in either order", async () => {
    const personal = signIn("ndv_personal");
    const acme = signIn("ndv_acme");
    await registerPushDevice(personal, "ios", "apns-token");
    await revokePushDevice(personal);
    expect(personal.revokeNotificationDevice).toHaveBeenCalledWith("ndv_personal", "signed_out");
    await registerPushDevice(acme, "ios", "apns-token");
    await revokePushDevice(acme);
    expect(acme.revokeNotificationDevice).toHaveBeenCalledWith("ndv_acme", "signed_out");
  });

  it("revokes a device whose registration lands after its sign-in was given up", async () => {
    const personal = signIn("ndv_personal");
    let land!: () => void;
    personal.registerNotificationDevice.mockImplementationOnce(() => new Promise((resolve) => {
      land = () => resolve({ id: "ndv_personal", platform: "ios", createdAt: "", lastSeenAt: "" });
    }));
    const registering = registerPushDevice(personal, "ios", "apns-token");
    await revokePushDevice(personal);
    expect(personal.revokeNotificationDevice).not.toHaveBeenCalled();
    land();
    await registering;
    expect(personal.revokeNotificationDevice).toHaveBeenCalledWith("ndv_personal", "signed_out");
  });
});
