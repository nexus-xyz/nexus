import { describe, expect, it, vi } from "vitest";
import { needsFirstComputer, noteSignIn, signedInNow, takeSignIn, type FirstRunReads } from "./first-run-connect";

function reads(trust: "approvals" | "gateway", trusted: boolean, computers: number): FirstRunReads & { computers: ReturnType<typeof vi.fn> } {
  return { phone: vi.fn(async () => ({ trust, trusted })), computers: vi.fn(async () => computers) };
}

describe("Connect a computer after a sign-in", () => {
  it("opens for a phone no device approved yet, without reading computers", async () => {
    const read = reads("approvals", false, 0);
    expect(await needsFirstComputer(read)).toBe(true);
    expect(read.computers).not.toHaveBeenCalled();
  });

  it("opens for a trusted phone with no computer, and not with one", async () => {
    expect(await needsFirstComputer(reads("approvals", true, 0))).toBe(true);
    expect(await needsFirstComputer(reads("approvals", true, 1))).toBe(false);
  });

  it("never opens when Gateway vouches for the person's devices: computers show up with no scan", async () => {
    expect(await needsFirstComputer(reads("gateway", true, 0))).toBe(false);
    expect(await needsFirstComputer(reads("gateway", false, 0))).toBe(false);
  });

  it("counts only a sign-in made in this run, once", () => {
    expect(signedInNow()).toBe(false);
    expect(takeSignIn()).toBe(false);
    noteSignIn();
    expect(signedInNow()).toBe(true);
    expect(takeSignIn()).toBe(true);
    expect(signedInNow()).toBe(false);
    expect(takeSignIn()).toBe(false);
  });
});
