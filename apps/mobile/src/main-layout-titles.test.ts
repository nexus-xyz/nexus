// @vitest-environment happy-dom
import { act, createElement, Fragment, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import MainLayout from "./app/(app)/(main)/_layout";

type ScreenProps = { name: string; options?: { title?: string; headerTitle?: string } };
const screens = vi.hoisted(() => [] as ScreenProps[]);
vi.mock("expo-router", () => {
  const Stack = ({ children }: { children?: ReactNode }) => createElement(Fragment, null, children);
  Stack.Screen = (props: ScreenProps) => { screens.push(props); return null; };
  return { Stack, router: { back: vi.fn() }, useRoute: () => ({ key: "main" }) };
});
vi.mock("react-native", () => ({
  Platform: { OS: "android" },
  Pressable: () => null,
  StyleSheet: { create: (styles: unknown) => styles },
  useColorScheme: () => "light",
}));
vi.mock("react-native-reanimated", () => ({ useReducedMotion: () => false }));
vi.mock("@/toast", () => ({ ToastProvider: ({ children }: { children?: ReactNode }) => createElement(Fragment, null, children) }));
vi.mock("@/haptics", () => ({ haptic: vi.fn() }));
vi.mock("@/icon", () => ({ Icon: () => null }));
vi.mock("@/settings-sheet", () => ({ isSettingsSheet: () => false }));
vi.mock("@/theme", () => ({ font: {}, useTheme: () => ({}) }));

let root: Root;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  root = createRoot(document.createElement("div"));
});
afterEach(() => {
  act(() => root.unmount());
  vi.unstubAllGlobals();
});

it("titles the Projects and Memory screens instead of showing their routes", () => {
  act(() => root.render(createElement(MainLayout)));
  for (const [name, title] of [["projects", "Projects"], ["project/[id]/memory", "Memory"]]) {
    const screen = screens.find((entry) => entry.name === name);
    // Without an entry the bar shows the route's file name; the page draws its own large title, so the bar keeps none.
    expect(screen?.options).toMatchObject({ title, headerTitle: "" });
  }
});
