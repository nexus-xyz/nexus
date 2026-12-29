// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// The files of a cloud start live in memory. After the app closes, the session says which ones did not arrive.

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
vi.mock("./auth", () => ({ useAuth: () => ({ org: "acme" }) }));
const text = ({ children }: { children?: ReactNode }) => createElement("p", null, children);
vi.mock("react-native", () => ({ StyleSheet: { create: (styles: unknown) => styles }, Text: text, View: text }));
vi.mock("./list", () => ({ Row: ({ label, onPress }: { label: string; onPress: () => void }) => createElement("button", { onClick: onPress }, label) }));
vi.mock("./theme", () => ({ font: {}, text: {}, useTheme: () => ({}) }));

/** What the phone keeps for the starts. The store also keeps its own format number. */
const kept = () => [...disk].flatMap(([key, value]) => key === "cache-format" ? [] : [value]);
const file = (name: string) => ({ name, mimeType: "text/plain", bytes: new Uint8Array([83, 69, 67]) });
const ready = { state: "running", threadId: "t_1", machine: { id: "cm_1", state: "ready", hostOnline: true } };
const starting = { ...ready, machine: { ...ready.machine, hostOnline: false } };

/** The app from a fresh start: its modules, and so the files in memory, are new. What is on disk stays. */
async function open(session: unknown = starting) {
  vi.resetModules();
  const { keepCloudStartFiles } = await import("./cloud-start-files");
  const { useStartRecords } = await import("./cloud-start-record");
  const { CloudStartNotice, useCloudStartFiles } = await import("./cloud-start-notice");
  const { forgetAll } = await import("./store");
  const core = { cloudSession: async () => session } as never;
  const page = document.createElement("div");
  const root = createRoot(page);
  let records!: ReturnType<typeof useStartRecords>;
  const Screen = ({ attached = false }: { attached?: boolean }) => {
    records = useStartRecords();
    return createElement(CloudStartNotice, { files: useCloudStartFiles(core, "cs_1", attached), onAttach: () => undefined });
  };
  const show = (attached = false) => act(async () => root.render(createElement(Screen, { attached })));
  await show();
  return {
    page, show, forgetAll, close: () => act(async () => root.unmount()),
    start: (names: string[], send: () => Promise<void>) => act(async () => {
      keepCloudStartFiles(core, "cs_1", names.map(file), send, records);
      await vi.advanceTimersByTimeAsync(0);
    }),
    press: (label: string) => act(async () => {
      [...page.querySelectorAll("button")].find((button) => button.textContent === label)!.click();
      await vi.advanceTimersByTimeAsync(0);
    }),
  };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  disk.clear();
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

it("names the files after the app closed before the machine was ready, and keeps no contents", async () => {
  const before = await open();
  await before.start(["a.png", "b.pdf", "c.txt"], async () => undefined);
  await before.show();
  expect(before.page.textContent).toContain("Your files go in once the machine is up.");
  expect(before.page.textContent).not.toContain("Attach again");
  expect(kept()).toEqual(['{"names":["a.png","b.pdf","c.txt"],"state":"waiting"}']);
  await before.close();

  const after = await open();
  expect(after.page.textContent).toContain("3 files weren't sent");
  expect(after.page.textContent).toContain("The app closed before the machine was ready, so the agent doesn't have them: a.png, b.pdf and c.txt.");
  await after.press("Dismiss");
  expect(after.page.textContent).toBe("");
  expect(kept()).toEqual([]);
  await after.close();
});

it("claims no loss when the app closed during the send", async () => {
  const before = await open(ready);
  await before.start(["a.png"], () => new Promise(() => undefined));
  await before.close();
  const after = await open();
  expect(after.page.textContent).toContain("a.png may not have been sent");
  expect(after.page.textContent).not.toContain("wasn't sent");
  await after.show(true);
  expect(after.page.textContent).toBe("");
  expect(kept()).toEqual([]);
  await after.close();
});

it("keeps a send that nobody confirmed as unknown, also when the retry fails", async () => {
  const before = await open(ready);
  // The class of this start's modules, which `open` made new.
  const { RelayError } = await import("@nexus/kit/cloud-relay");
  const send = vi.fn().mockRejectedValueOnce(new RelayError("The files may have been sent.", "unconfirmed")).mockRejectedValue(new Error("Offline"));
  await before.start(["a.png"], send);
  await before.show();
  await before.press("Retry sending files");
  expect(send).toHaveBeenCalledTimes(2);
  await before.close();
  const after = await open();
  expect(after.page.textContent).toContain("a.png may not have been sent");
  await after.close();
});

it("says that the phone could not send a file, and forgets it once a send works or the person signs out", async () => {
  const before = await open(ready);
  const send = vi.fn().mockRejectedValueOnce(new Error("Offline")).mockResolvedValue(undefined);
  await before.start(["a.png"], send);
  await before.close();
  const after = await open(ready);
  expect(after.page.textContent).toContain("a.png wasn't sent");
  expect(after.page.textContent).toContain("The phone couldn't send it, so the agent doesn't have it.");
  after.forgetAll();
  expect(kept()).toEqual([]);
  await after.start(["a.png"], send);
  expect(send).toHaveBeenCalledTimes(2);
  expect(kept()).toEqual([]);
  await after.close();
});

it("shortens a long list to two names", async () => {
  const { lostFilesText } = await import("./cloud-start-record");
  expect(lostFilesText({ names: ["a", "b", "c", "d", "e"], state: "waiting" })).toEqual({
    title: "5 files weren't sent",
    body: "The app closed before the machine was ready, so the agent doesn't have them: a, b and 3 more.",
  });
});
