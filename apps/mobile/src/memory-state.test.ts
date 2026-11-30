// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { AgentClient, AgentMemoryRead, AgentMemoryView } from "@nexus/kit";

// The memory hook (A16) that Memory and a memory file share, with a fake agent client: a read belongs to its client,
// and a change stops the read on its way.

const alerts = vi.hoisted(() => vi.fn());
vi.mock("react-native", () => ({ Alert: { alert: alerts }, StyleSheet: { create: (styles: unknown) => styles }, Text: () => null }));
vi.mock("@/controls", () => ({ TextInput: () => null }));
vi.mock("@/screen-focus", () => ({ useScreenFocused: () => true }));
vi.mock("@/sheet", () => ({ Sheet: () => null }));
vi.mock("@/sheet-rows", () => ({ SheetRow: () => null, SheetTitle: () => null }));
vi.mock("@/theme", () => ({ font: {}, text: {}, useTheme: () => ({}) }));

const { useMemory } = await import("./memory-state");

const VIEW: AgentMemoryView = {
  notes: [{ id: "n1", text: "Lily is in 1st grade.", createdAt: "2026-11-08T12:00:00.000Z", audience: "dm" }],
  savedModel: "auto",
  controls: true,
};

type Fake = { memory: ReturnType<typeof vi.fn<AgentClient["memory"]>>; changeMemory: ReturnType<typeof vi.fn<AgentClient["changeMemory"]>> };

function client(view: AgentMemoryView = VIEW): Fake {
  return {
    memory: vi.fn<AgentClient["memory"]>().mockResolvedValue({ kind: "view", view }),
    changeMemory: vi.fn<AgentClient["changeMemory"]>(),
  };
}

let host: HTMLDivElement;
let root: Root;
let memory: ReturnType<typeof useMemory>;

function Probe({ agent }: { agent: Fake }) {
  memory = useMemory(agent as unknown as AgentClient);
  return null;
}
const render = (agent: Fake) => act(async () => root.render(createElement(Probe, { agent })));
const notes = () => (memory.read.kind === "view" ? memory.read.view.notes.map((note) => note.id) : memory.read.kind);

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  alerts.mockReset();
  host = document.createElement("div");
  root = createRoot(host);
});
afterEach(() => act(() => root.unmount()));

it("starts from loading for another sign-in, so Forget all never reaches it from the old list", async () => {
  const first = client();
  await render(first);
  expect(notes()).toEqual(["n1"]);
  const next = client();
  next.memory.mockReturnValue(new Promise<AgentMemoryRead>(() => undefined));
  await render(next);
  expect(memory.read.kind).toBe("loading");
  expect(await act(async () => memory.change({ forgetAll: true }))).toBeUndefined();
  expect(next.changeMemory).not.toHaveBeenCalled();
  expect(first.changeMemory).not.toHaveBeenCalled();
});

it("does not bring a forgotten note back when a read from before the change completes", async () => {
  const agent = client();
  await render(agent);
  let respond: (read: AgentMemoryRead) => void = () => undefined;
  agent.memory.mockReturnValue(new Promise<AgentMemoryRead>((resolve) => (respond = resolve)));
  await act(async () => memory.refresh());
  agent.changeMemory.mockResolvedValue({ kind: "forgotten", count: 1 });
  await act(async () => void (await memory.change({ forget: "n1" })));
  expect(notes()).toEqual([]);
  await act(async () => respond({ kind: "view", view: VIEW }));
  expect(notes()).toEqual([]);
});

it("keeps the list and says why when a change fails", async () => {
  const agent = client();
  await render(agent);
  agent.changeMemory.mockResolvedValue({ kind: "failed", failure: { status: 503 } });
  expect(await act(async () => memory.change({ forget: "n1" }))).toBeUndefined();
  expect(notes()).toEqual(["n1"]);
  expect(alerts).toHaveBeenCalledTimes(1);
});
