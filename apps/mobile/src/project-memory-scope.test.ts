import type { MemoryAnswer, MemoryReset, ProjectMemoryClient, WireMemoryState } from "@nexus/kit";
import { beforeEach, describe, expect, it, vi } from "vitest";

const disk = vi.hoisted(() => new Map<string, string>());
vi.mock("expo-sqlite/kv-store", () => {
  const storage = {
    getItemSync: (key: string) => disk.get(key) ?? null,
    setItemSync: (key: string, value: string) => void disk.set(key, value),
    removeItemSync: (key: string) => void disk.delete(key),
    getAllKeysSync: () => [...disk.keys()],
  };
  return { default: storage, SQLiteStorage: class {} };
});
vi.mock("./development", () => ({ DEVELOPMENT_GATEWAY: undefined }));

const { clearProjectScope, endMemorySession, startSync } = await import("./project-memory-scope");
const { memoryKey } = await import("./project-memory-store");

const KEY = memoryKey({ gateway: "https://api.nexus.inc", user: "usr_ana", tenant: "ten_acme" }, "prj_1")!;
const STATE: MemoryAnswer<WireMemoryState> = { ok: true, value: { enabled: true, memberWrite: false, generation: 1, version: 1, access: { read: true, write: true, admin: false } } };
const RESET: MemoryAnswer<MemoryReset> = {
  ok: true,
  value: { generation: 1, canWrite: true, notes: [{ id: "a", revision: 1, title: "a", body: "secret", tags: [], updatedAt: "2026-12-19T12:00:00.000Z" }], cursor: "s1", changes: [], changesCursor: "s2" },
};

/** A client whose answers wait until `release`: a slow network, for a reply that lands after the scope ended. */
function slowClient() {
  const calls: string[] = [];
  let release!: () => void;
  const gate = new Promise<void>((resolve) => (release = resolve));
  const client = {
    state: async () => (calls.push("state"), await gate, STATE),
    reset: async () => (calls.push("reset"), RESET),
    pull: async () => {
      throw new Error("not used");
    },
    send: async () => {
      throw new Error("not used");
    },
  } as unknown as ProjectMemoryClient;
  return { client, calls, release };
}

describe("project memory scope", () => {
  beforeEach(() => disk.clear());

  it("keeps nothing from a reply that lands after sign-out", async () => {
    const { client, release } = slowClient();
    const shown = vi.fn();
    const sync = startSync(KEY, "prj_1", client, shown);
    endMemorySession();
    release();
    expect(await sync).toBe("ended");
    expect(disk.has(KEY)).toBe(false);
    expect(shown).not.toHaveBeenCalled();
  });

  it("starts no queued sync after sign-out", async () => {
    const first = slowClient();
    const second = slowClient();
    const running = startSync(KEY, "prj_1", first.client, () => undefined);
    const queued = startSync(KEY, "prj_1", second.client, () => undefined);
    endMemorySession();
    first.release();
    second.release();
    expect(await running).toBe("ended");
    expect(await queued).toBe("ended");
    expect(second.calls).toEqual([]);
  });

  it("keeps nothing from a sync of a project that left the list meanwhile", async () => {
    const { client, release } = slowClient();
    const sync = startSync(KEY, "prj_1", client, () => undefined);
    clearProjectScope(KEY);
    release();
    expect(await sync).toBe("ended");
    expect(disk.has(KEY)).toBe(false);
    // A sync asked for after the clear works again.
    const next = slowClient();
    next.release();
    expect(await startSync(KEY, "prj_1", next.client, () => undefined)).toBe("synced");
    expect(disk.get(KEY)).toContain("secret");
  });
});
