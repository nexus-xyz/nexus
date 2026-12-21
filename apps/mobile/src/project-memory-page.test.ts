// @vitest-environment happy-dom
import { act, createElement, useEffect, useRef, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// A save in the note editor leaves no field of the Memory page focused, and the keyboard down (#2151).
//
// The mocks model what Android does. A field that takes focus raises the keyboard, and `Keyboard.dismiss()` blurs the
// focused field and lowers it. A sheet has its own window: the page keeps its focused field while the sheet is up, and
// that field takes focus and the keyboard back when the sheet's window goes.

/** `underSheet`: the page's field that held focus as the last sheet opened. */
const native = vi.hoisted(() => ({ keyboard: false, underSheet: null as string | null }));
const el = (tag: string) => (props: Record<string, unknown> & { children?: ReactNode }) => createElement(tag, null, props.children);
const row = ({ label, onPress }: { label: string; onPress?: () => void }) => createElement("button", { onClick: onPress }, label);
const focused = () => document.activeElement?.getAttribute("aria-label") ?? null;

vi.mock("react-native", () => ({
  Alert: { alert: vi.fn() },
  Keyboard: {
    dismiss: () => {
      (document.activeElement as HTMLElement | null)?.blur();
      native.keyboard = false;
    },
  },
  ScrollView: el("div"),
  StyleSheet: { create: <T,>(styles: T) => styles },
  Text: el("span"),
}));
vi.mock("expo-router", () => ({ Redirect: () => null, useLocalSearchParams: () => ({ id: "prj_e2e" }) }));
vi.mock("@/project-memory-flag", () => ({ PROJECT_MEMORY: true }));
vi.mock("@/theme", () => ({ useTheme: () => ({}), text: {}, font: {} }));
type Input = { accessibilityLabel: string; autoFocus?: boolean; onChangeText: (value: string) => void };
const inputs = vi.hoisted(() => new Map<string, Input>());
vi.mock("@/controls", () => ({
  TextInput: (props: Input) => {
    inputs.set(props.accessibilityLabel, props);
    return createElement("textarea", { "aria-label": props.accessibilityLabel, autoFocus: props.autoFocus });
  },
}));
vi.mock("@/sheet", () => ({
  Sheet: function Sheet({ visible, children }: { visible: boolean; children: ReactNode }) {
    // The page's field that held focus as the sheet opened, which Android focuses again when the sheet's window goes.
    const kept = useRef<HTMLElement | null>(null);
    if (visible && kept.current === null) {
      kept.current = document.activeElement instanceof HTMLInputElement ? document.activeElement : document.body;
      native.underSheet = kept.current.getAttribute("aria-label");
    }
    useEffect(() => {
      if (visible || !kept.current) return;
      if (kept.current !== document.body && native.keyboard) kept.current.focus();
      kept.current = null;
    }, [visible]);
    return visible ? createElement("div", null, children) : null;
  },
  SheetRow: row,
  SheetTitle: el("h2"),
}));
vi.mock("@/list", () => ({
  Blank: () => null,
  Empty: el("p"),
  Field: ({ accessibilityLabel }: { accessibilityLabel: string }) => createElement("input", { "aria-label": accessibilityLabel }),
  Footnote: el("p"),
  LargeTitle: el("h1"),
  Page: el("main"),
  Row: row,
  Section: el("section"),
}));
const memory = vi.hoisted(() => ({
  state: { held: false, generation: 1, conflicts: [], outbox: [] },
  rows: [],
  status: "ready",
  scope: "scope",
  canWrite: true,
  ticket: () => ({ key: "scope", live: () => true }),
  create: vi.fn(() => "queued"),
  refresh: vi.fn(),
}));
vi.mock("@/project-memory-state", () => ({ useProjectMemory: () => memory }));

const { default: ProjectMemory } = await import("./app/(app)/(main)/project/[id]/memory");
let root: Root;
// A field that takes focus raises the keyboard.
document.addEventListener("focusin", () => {
  native.keyboard = true;
});

const press = (label: string) => {
  const button = [...document.querySelectorAll("button")].find((each) => each.textContent === label);
  if (!button) throw new Error(`no ${label}`);
  return act(async () => button.click());
};

beforeEach(async () => {
  native.keyboard = false;
  native.underSheet = null;
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root.render(createElement(ProjectMemory)));
});
afterEach(() => {
  act(() => root.unmount());
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

it("leaves no field focused and the keyboard down after a save, even when the person searched first", async () => {
  // The person searched, then tapped New note: the page keeps taps from blurring the search field.
  (document.querySelector('[aria-label="Search notes"]') as HTMLInputElement).focus();
  expect(focused()).toBe("Search notes");
  await press("New note");
  // The search field gave up focus before the sheet opened, so nothing under the sheet can take it back.
  expect(native.underSheet).toBeNull();
  expect(focused()).toBe("Note");
  await act(async () => inputs.get("Note")!.onChangeText("[e2e] a note"));
  await press("Save");
  expect(memory.create).toHaveBeenCalledOnce();
  expect(document.querySelector('[aria-label="Note"]')).toBeNull();
  expect(focused()).toBeNull();
  expect(native.keyboard).toBe(false);
});
