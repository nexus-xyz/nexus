// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FOCUS_AFTER, useFocusOnOpen } from "./focus-on-open";

const drawer = vi.hoisted(() => ({ status: "closed" as "open" | "closed" }));
const device = vi.hoisted(() => ({
  reader: false,
  state: "active" as string,
  listeners: new Set<(next: string) => void>(),
}));

vi.mock("expo-router/drawer", () => ({ useDrawerStatus: () => drawer.status }));
vi.mock("react-native", () => ({
  AccessibilityInfo: { isScreenReaderEnabled: () => Promise.resolve(device.reader) },
  AppState: {
    get currentState() {
      return device.state;
    },
    addEventListener: (_event: "change", listener: (next: string) => void) => {
      device.listeners.add(listener);
      return { remove: () => device.listeners.delete(listener) };
    },
  },
}));

let root: Root;
const field = { focus: vi.fn() };
const input = { current: field };

function Probe({ ready }: { ready: boolean }) {
  useFocusOnOpen(input, ready);
  return null;
}

function Later() {
  useFocusOnOpen(input, true, 1600);
  return null;
}

const render = (ready: boolean) => act(() => root.render(createElement(Probe, { ready })));
const wait = (ms: number) => act(async () => {
  await vi.advanceTimersByTimeAsync(ms);
});
const moveApp = (next: string) => act(() => {
  device.state = next;
  device.listeners.forEach((listener) => listener(next));
});

beforeEach(() => {
  vi.useFakeTimers();
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  drawer.status = "closed";
  device.reader = false;
  device.state = "active";
  field.focus.mockClear();
  root = createRoot(document.createElement("div"));
});

afterEach(() => {
  act(() => root.unmount());
  vi.useRealTimers();
});

describe("a new chat's message field on open", () => {
  it("takes focus once the screen has shown", async () => {
    render(true);
    await wait(FOCUS_AFTER - 1);
    expect(field.focus).not.toHaveBeenCalled();
    await wait(1);
    expect(field.focus).toHaveBeenCalledTimes(1);
  });

  it("waits longer when asked, for the app's opening to end", async () => {
    act(() => root.render(createElement(Later)));
    await wait(FOCUS_AFTER);
    expect(field.focus).not.toHaveBeenCalled();
    await wait(1600 - FOCUS_AFTER);
    expect(field.focus).toHaveBeenCalledTimes(1);
  });

  it("only once, not each time it is ready again", async () => {
    render(true);
    await wait(FOCUS_AFTER);
    render(false);
    render(true);
    await wait(FOCUS_AFTER);
    expect(field.focus).toHaveBeenCalledTimes(1);
  });

  it("keeps still while it is not ready, and when it stops being ready before the delay", async () => {
    render(false);
    await wait(FOCUS_AFTER);
    expect(field.focus).not.toHaveBeenCalled();
    render(true);
    render(false);
    await wait(FOCUS_AFTER);
    expect(field.focus).not.toHaveBeenCalled();
  });

  it("leaves focus to VoiceOver", async () => {
    device.reader = true;
    render(true);
    await wait(FOCUS_AFTER);
    expect(field.focus).not.toHaveBeenCalled();
  });

  it("does not focus a field whose screen went while the screen reader was asked", async () => {
    let answer: (reader: boolean) => void = () => undefined;
    const { AccessibilityInfo } = await import("react-native");
    const ask = vi.spyOn(AccessibilityInfo, "isScreenReaderEnabled").mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    render(true);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(FOCUS_AFTER);
    });
    act(() => root.unmount());
    root = createRoot(document.createElement("div"));
    await act(async () => answer(false));
    expect(field.focus).not.toHaveBeenCalled();
    ask.mockRestore();
  });

  it("does not raise the keyboard under an open sidebar", async () => {
    drawer.status = "open";
    render(true);
    await wait(FOCUS_AFTER);
    expect(field.focus).not.toHaveBeenCalled();
  });
});

describe("a new chat's message field when the app comes back", () => {
  it("takes focus again after the app was in the background", async () => {
    render(true);
    await wait(FOCUS_AFTER);
    moveApp("inactive");
    moveApp("background");
    moveApp("active");
    await wait(FOCUS_AFTER);
    expect(field.focus).toHaveBeenCalledTimes(2);
  });

  it("not after a moment inactive, such as Control Center", async () => {
    render(true);
    await wait(FOCUS_AFTER);
    moveApp("inactive");
    moveApp("active");
    await wait(FOCUS_AFTER);
    expect(field.focus).toHaveBeenCalledTimes(1);
  });

  it("not when the chat has begun", async () => {
    render(true);
    await wait(FOCUS_AFTER);
    render(false);
    moveApp("background");
    moveApp("active");
    await wait(FOCUS_AFTER);
    expect(field.focus).toHaveBeenCalledTimes(1);
  });
});
