// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// What the phone says before Archive or Delete ends a cloud machine. The row menu and the session's screen show it.

const text = ({ children }: { children?: ReactNode }) => createElement("p", null, children);
vi.mock("react-native", () => ({ Pressable: text, ScrollView: text, StyleSheet: { create: (styles: unknown) => styles } }));
vi.mock("@/cloud-side-chat-sheet", () => ({ CloudSideChatSheet: () => null }));
vi.mock("@/icon", () => ({ Icon: () => null }));
vi.mock("@/list", () => ({ Busy: () => null, Footnote: text }));
vi.mock("@/press", () => ({ pressedFill: () => null, ripple: () => null }));
vi.mock("@/theme", () => ({ useTheme: () => ({}) }));
vi.mock("@/sheet", () => ({
  Sheet: text, SheetTitle: text,
  SheetRow: ({ label, onPress }: { label: string; onPress: () => void }) => createElement("button", { onClick: onPress }, label),
}));

const { CloudEndWarning } = await import("./cloud-session-menu");

beforeEach(() => { vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true); });
afterEach(() => { vi.unstubAllGlobals(); });

it.each(["archive", "delete"] as const)("%s names uncommitted changes, and ends the machine only on the second yes", async (action) => {
  const page = document.createElement("div");
  const root = createRoot(page);
  const onEnd = vi.fn();
  const onClose = vi.fn();
  const step = { kind: "warning" as const, action, machineId: "cm_1", worktrees: [] };
  await act(async () => root.render(createElement(CloudEndWarning, { step, onEnd, onClose })));
  expect(page.textContent).toContain("uncommitted changes");
  expect(page.textContent).toContain("commits that aren't on GitHub");
  const [keep, anyway] = page.querySelectorAll("button");
  await act(async () => keep!.click());
  expect(onEnd).not.toHaveBeenCalled();
  await act(async () => anyway!.click());
  expect(onEnd).toHaveBeenCalledWith(action, true);
  await act(async () => root.unmount());
});
