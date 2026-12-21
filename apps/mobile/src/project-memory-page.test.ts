// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// A save in the note editor leaves no field of the Memory page focused, and the keyboard down (#2151).

const native = vi.hoisted(() => ({ dismissed: [] as string[] }));
const el = (tag: string) => (props: Record<string, unknown> & { children?: ReactNode }) => createElement(tag, null, props.children);
const row = ({ label, onPress }: { label: string; onPress?: () => void }) => createElement("button", { onClick: onPress }, label);

vi.mock("react-native", () => ({
  Alert: { alert: vi.fn() },
  // What the page sees when it asks for the keyboard to go: whether the editor was on screen then.
  Keyboard: { dismiss: () => native.dismissed.push(document.querySelector('[aria-label="Note"]') ? "with editor" : "no editor") },
  ScrollView: el("div"),
  StyleSheet: { create: <T,>(styles: T) => styles },
  Text: el("span"),
}));
vi.mock("expo-router", () => ({ Redirect: () => null, useLocalSearchParams: () => ({ id: "prj_e2e" }) }));
vi.mock("@/project-memory-flag", () => ({ PROJECT_MEMORY: true }));
vi.mock("@/theme", () => ({ useTheme: () => ({}), text: {}, font: {} }));
type Input = { accessibilityLabel: string; onChangeText: (value: string) => void };
const inputs = vi.hoisted(() => new Map<string, Input>());
vi.mock("@/controls", () => ({
  TextInput: (props: Input) => {
    inputs.set(props.accessibilityLabel, props);
    return createElement("textarea", { "aria-label": props.accessibilityLabel });
  },
}));
vi.mock("@/sheet", () => ({
  Sheet: ({ visible, children }: { visible: boolean; children: ReactNode }) => (visible ? createElement("div", null, children) : null),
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

const press = (label: string) => {
  const button = [...document.querySelectorAll("button")].find((each) => each.textContent === label);
  if (!button) throw new Error(`no ${label}`);
  return act(async () => button.click());
};

beforeEach(async () => {
  native.dismissed = [];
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

it("blurs the search field before the editor opens, and takes the keyboard down once a save closes it", async () => {
  await press("New note");
  // The editor's own field takes focus as it opens: the page's search field gave it up first.
  expect(native.dismissed).toEqual(["no editor"]);
  expect(document.querySelector('[aria-label="Note"]')).not.toBeNull();
  await act(async () => inputs.get("Note")!.onChangeText("[e2e] a note"));
  await press("Save");
  expect(memory.create).toHaveBeenCalledOnce();
  expect(document.querySelector('[aria-label="Note"]')).toBeNull();
  expect(native.dismissed).toEqual(["no editor", "no editor"]);
});
