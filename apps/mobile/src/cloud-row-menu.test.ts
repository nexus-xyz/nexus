// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { CloudListRow } from "./cloud-sessions";

// Archive with subsessions leaves the pinned subsessions, and says so before and after.

const fixture = vi.hoisted(() => ({ deleted: [] as string[], toast: vi.fn(), rows: [] as unknown[], core: {} as Record<string, unknown> }));
const text = ({ children }: { children?: ReactNode }) => createElement("p", null, children);
vi.mock("react-native", () => ({ Platform: { OS: "ios" }, Pressable: text, ScrollView: text, StyleSheet: { create: (styles: unknown) => styles } }));
vi.mock("@/auth", () => ({ useCore: () => fixture.core }));
vi.mock("@/cloud-side-chat-sheet", () => ({ CloudSideChatSheet: () => null }));
vi.mock("@/cloud-store", () => ({ forgetCloudRow: vi.fn(), useCloud: () => ({ rows: fixture.rows, refresh: vi.fn() }) }));
vi.mock("@/haptics", () => ({ haptic: vi.fn() }));
vi.mock("@/icon", () => ({ Icon: () => null }));
vi.mock("@/list", () => ({ Busy: () => null, Footnote: text }));
vi.mock("@/press", () => ({ pressedFill: () => null, ripple: () => null }));
vi.mock("@/rename-step", () => ({ RenameStep: () => null }));
vi.mock("@/sheet", () => ({
  Sheet: ({ visible, children }: { visible: boolean; children?: ReactNode }) => visible ? createElement("div", null, children) : null, SheetTitle: text,
  SheetRow: ({ label, onPress }: { label: string; onPress: () => void }) => createElement("button", { onClick: onPress }, label),
}));
vi.mock("@/theme", () => ({ useTheme: () => ({}) }));
vi.mock("@/toast", () => ({ useToast: () => fixture.toast }));
vi.mock("@/use-cloud-steer", () => ({ createCloudSteer: vi.fn() }));

const { useCloudRowActions } = await import("./cloud-row-menu");

const row = (name: string, fields: Partial<CloudListRow> = {}) => ({
  key: `cloud:${name}`, sessionId: `cs_${name}`, machineId: `cm_${name}`, machineState: "ready", threadId: "t_1", asleep: false, rootId: "cs_root", title: name, ...fields,
}) as CloudListRow;
const root = row("root", { rootId: null });

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers();
  fixture.deleted = [];
  fixture.toast.mockClear();
  fixture.core = { deleteCloudMachine: async (id: string) => { fixture.deleted.push(id); }, stopCloudSession: async () => undefined };
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

/** Archives `root` with `children`, which the list shows under it, and answers what the sheet and the toast said. */
async function archive(children: CloudListRow[], rows: CloudListRow[], keys: string[]) {
  fixture.rows = rows;
  const page = document.createElement("div");
  const reactRoot = createRoot(page);
  let menu!: ReturnType<typeof useCloudRowActions>;
  const Screen = () => { menu = useCloudRowActions({ keys, set: () => true }); return menu.sheets; };
  await act(async () => reactRoot.render(createElement(Screen)));
  const action = menu.actions(root, children).find(({ key }) => key === "archive-all");
  if (!action) return undefined;
  await act(async () => { action.onPress(); await vi.advanceTimersByTimeAsync(1_000); });
  const sheet = page.textContent;
  await act(async () => [...page.querySelectorAll("button")].find((button) => button.textContent === "Archive anyway")!.click());
  await act(async () => reactRoot.unmount());
  return { sheet, toast: fixture.toast.mock.calls.map(([{ text }]) => text) };
}

it("ends no pinned subsession's machine from Recents, which lists them under the root", async () => {
  const [a, b, c, d] = [row("a"), row("b"), row("c"), row("d", { machineState: "gone" })];
  const children = [a!, b!, c!, d!];
  const said = await archive(children, [root, ...children], ["cloud:b", "cloud:c"]);
  expect(said?.sheet).toContain("2 pinned subsessions will stay.");
  // The one whose machine was gone ended before the warning, and counts too.
  expect(fixture.deleted.sort()).toEqual(["cm_a", "cm_d", "cm_root"]);
  expect(said?.toast).toEqual(["Archived 3 sessions. 2 pinned subsessions stayed."]);
});

it("counts the pinned subsession that the drawer shows apart from its root", async () => {
  const [a, b] = [row("a"), row("b")];
  const said = await archive([a!], [root, a!, b!, row("x", { rootId: "cs_other" })], ["cloud:b", "cloud:x"]);
  expect(said?.sheet).toContain("1 pinned subsession will stay.");
  expect(fixture.deleted).toEqual(["cm_root", "cm_a"]);
  expect(said?.toast).toEqual(["Archived 2 sessions. 1 pinned subsession stayed."]);
});

it("says nothing of pins without a pinned subsession, and is not offered when every subsession is pinned", async () => {
  const a = row("a");
  const said = await archive([a], [root, a], []);
  expect(said?.sheet).not.toContain("pinned");
  expect(said?.toast).toEqual(["Archived 2 sessions."]);
  expect(await archive([a], [root, a], ["cloud:a"])).toBeUndefined();
});
