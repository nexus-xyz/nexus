// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { SearchPanel } from "./search-panel";

const core = { search: vi.fn() };
vi.mock("@/auth", () => ({ useCore: () => core }));
vi.mock("@/session-history", () => ({ useSessionHistory: () => ({}) }));
vi.mock("@/controls", () => ({
  TextInput: ({ onChangeText }: { onChangeText: (value: string) => void }) =>
    createElement("input", { onInput: (event) => onChangeText(event.currentTarget.value) }),
}));
vi.mock("@/nav-row", () => ({}));
vi.mock("@/theme", () => ({ font: {}, text: {}, useTheme: () => ({}) }));
vi.mock("@/icon", () => ({ Icon: () => null }));
vi.mock("@/haptics", () => ({}));
vi.mock("react-native-safe-area-context", () => ({ useSafeAreaInsets: () => ({ top: 0, bottom: 0 }) }));
vi.mock("react-native", () => ({
  Platform: { OS: "android" },
  StyleSheet: { create: (styles: unknown) => styles },
  ActivityIndicator: () => createElement("progress"),
  KeyboardAvoidingView: "div",
  Pressable: () => null,
  Text: "span",
  View: "div",
  SectionList: (props: { sections: unknown[]; ListHeaderComponent?: ReactNode; ListEmptyComponent?: ReactNode }) =>
    createElement("div", null, props.ListHeaderComponent, props.sections.length ? null : props.ListEmptyComponent),
}));

it("shows no matches only after a successful empty session search", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  core.search.mockRejectedValueOnce(new Error("Search unavailable")).mockResolvedValueOnce({ groups: [] });
  const host = document.createElement("div");
  const root = createRoot(host);
  const settle = () => act(async () => { await vi.runOnlyPendingTimersAsync(); });
  try {
    await act(async () => root.render(createElement(SearchPanel, {
      initialQuery: "missing", recentSessions: [], cloudRows: [], onClose: vi.fn(), onNavigate: vi.fn(),
    })));
    await settle();
    expect(host.textContent).toContain("Search unavailable");
    expect(host.textContent).not.toContain("No sessions match");

    const input = host.querySelector("input")!;
    input.value = "empty";
    await act(async () => { input.dispatchEvent(new Event("input", { bubbles: true })); });
    await settle();
    expect(host.textContent).not.toContain("Search unavailable");
    expect(host.textContent).toContain("No sessions match “empty”.");
  } finally {
    await act(async () => root.unmount());
    vi.useRealTimers();
    vi.unstubAllGlobals();
  }
});
