import type { CodeAction } from "@nexus/kit";
import { describe, expect, it } from "vitest";
import type { Delivery } from "./code-control";
import { canSendLater, showsOwnReceipt } from "./code-send-later";

const action: CodeAction = { kind: "send", text: "Run the slow suite" };
const waiting = (kind: "queued" | "claimed" | "completed" | "rejected" | "expired" | "cancelled"): Delivery => ({ kind, id: "c1", action, waitsFor: "Mac" });
const asleep = { ready: false, asleep: "Mac", stopping: false };

describe("Send when the computer is back", () => {
  it("shows again once a waiting message ends, while the computer still sleeps", () => {
    for (const kind of ["completed", "cancelled", "rejected", "expired"] as const) {
      expect(canSendLater({ ...asleep, delivery: waiting(kind) }), kind).toBe(true);
    }
  });

  it("waits one message at a time: hidden while one is still pending", () => {
    for (const kind of ["queued", "claimed"] as const) {
      expect(canSendLater({ ...asleep, delivery: waiting(kind) }), kind).toBe(false);
    }
    expect(canSendLater({ ...asleep, delivery: { kind: "unknown", id: "c1", action, waitsFor: "Mac", message: "Checking" } })).toBe(false);
  });

  it("shows only while the computer sleeps and the person is not stopping a run", () => {
    expect(canSendLater({ ...asleep, delivery: { kind: "idle" } })).toBe(true);
    expect(canSendLater({ ...asleep, ready: true, delivery: { kind: "idle" } })).toBe(false);
    expect(canSendLater({ ...asleep, asleep: undefined, delivery: { kind: "idle" } })).toBe(false);
    expect(canSendLater({ ...asleep, stopping: true, delivery: { kind: "idle" } })).toBe(false);
  });
});

describe("a waiting message's receipt", () => {
  it("shows while it waits and after it ended without running, and gives way once it completed", () => {
    expect(showsOwnReceipt(waiting("queued"))).toBe(true);
    expect(showsOwnReceipt(waiting("cancelled"))).toBe(true);
    expect(showsOwnReceipt(waiting("expired"))).toBe(true);
    expect(showsOwnReceipt(waiting("completed"))).toBe(false);
    expect(showsOwnReceipt({ kind: "completed", id: "c1", action })).toBe(false);
    expect(showsOwnReceipt({ kind: "idle" })).toBe(false);
  });
});
