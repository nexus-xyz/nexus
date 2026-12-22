// @vitest-environment happy-dom
import { act, createElement, useEffect, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import Inbox from "./app/(app)/(main)/inbox";

const artifacts = { notifications: vi.fn() };
const cache = { load: () => undefined, save: vi.fn(), remove: vi.fn() };
vi.mock("@/auth", () => ({ useArtifacts: () => artifacts, useAuth: () => ({}), useStored: () => cache }));
vi.mock("expo-router", () => ({
  Stack: { Screen: () => null },
  useFocusEffect: (effect: () => void) => useEffect(effect, [effect]),
}));
vi.mock("react-native-reanimated", () => ({ useReducedMotion: () => true }));
vi.mock("react-native", () => ({
  Platform: { OS: "android" },
  StyleSheet: { create: (styles: unknown) => styles },
  ActivityIndicator: () => createElement("progress"),
  Text: "span",
  View: "div",
  FlatList: (props: { data: unknown[]; ListHeaderComponent?: ReactNode; ListEmptyComponent?: ReactNode; onRefresh: () => void }) =>
    createElement(
      "div", null, props.ListHeaderComponent, props.data.length ? null : props.ListEmptyComponent,
      createElement("button", { onClick: props.onRefresh }, "Refresh"),
    ),
}));
vi.mock("@/icon", () => ({ Icon: () => null }));
vi.mock("@/motion", () => ({}));
vi.mock("@/row-menu", () => ({}));
vi.mock("@/swipe-actions", () => ({}));
vi.mock("@/theme", () => ({ font: {}, text: {}, useTheme: () => ({}) }));
vi.mock("@/web-links", () => ({}));

it("shows the caught-up message only after a successful empty Inbox response", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  artifacts.notifications
    .mockRejectedValueOnce(new Error("Inbox unavailable"))
    .mockResolvedValueOnce({ items: [] })
    .mockRejectedValueOnce(new Error(""));
  const host = document.createElement("div");
  const root = createRoot(host);
  try {
    await act(async () => root.render(createElement(Inbox)));
    expect(host.textContent).toContain("Inbox unavailable");
    expect(host.textContent).not.toContain("You’re all caught up");
    expect(host.querySelector("progress")).toBeNull();

    const refresh = () => act(async () => host.querySelector("button")!.click());
    await refresh();
    expect(host.textContent).not.toContain("Inbox unavailable");
    expect(host.textContent).toContain("You’re all caught up");

    await refresh();
    expect(host.textContent).toContain("Couldn't load Inbox");
    expect(host.textContent).not.toContain("You’re all caught up");
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
