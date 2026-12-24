// @vitest-environment happy-dom
import type { NotificationSetting } from "@nexus/kit";
import { act, createContext, createElement, useContext, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const artifacts = { notificationSettings: vi.fn(), setNotificationSettings: vi.fn() };
let cached: NotificationSetting[] | undefined;
const cache = { load: () => cached, save: (next: NotificationSetting[]) => { cached = next; } };
const Focused = createContext(true);
vi.mock("@/auth", () => ({ useArtifacts: () => artifacts, useStored: () => cache }));
vi.mock("expo-router", () => ({
  useFocusEffect: (effect: () => void | (() => void)) => {
    const focused = useContext(Focused);
    useEffect(() => (focused ? effect() : undefined), [effect, focused]);
  },
}));

const { useNotificationSettings } = await import("./use-notification-settings");
const email = (setting: "on" | "off"): NotificationSetting => ({
  group: "my_sessions", channel: "email", setting, default: "on", locked: false, required: false, available: true,
});
const on = [email("on")];
const off = [email("off")];

let root: Root;
let shown: ReturnType<typeof useNotificationSettings>;
function Screen() {
  shown = useNotificationSettings();
  return null;
}
const render = (focused = true) => act(async () => root.render(createElement(Focused.Provider, { value: focused }, createElement(Screen))));
const turnOff = () => act(async () => shown.set("my_sessions", "email", false));

function deferred() {
  let resolve!: (value: NotificationSetting[]) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<NotificationSetting[]>((yes, no) => { resolve = yes; reject = no; });
  return {
    promise,
    answer: (value: NotificationSetting[]) => act(async () => resolve(value)),
    refuse: (message: string) => act(async () => reject(new Error(message))),
  };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.resetAllMocks();
  cached = on;
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("keeps the saved settings on screen and in the cache when an older read arrives late", async () => {
  const old = deferred();
  const put = deferred();
  artifacts.notificationSettings.mockReturnValueOnce(old.promise);
  artifacts.setNotificationSettings.mockReturnValueOnce(put.promise);
  await render();
  expect(artifacts.notificationSettings).toHaveBeenCalledOnce();
  expect(shown.settings).toEqual(on);
  await turnOff();
  expect(shown).toMatchObject({ settings: off, saving: "my_sessions:email", error: null });
  expect(artifacts.setNotificationSettings).toHaveBeenCalledWith([{ group: "my_sessions", channel: "email", setting: "off" }]);

  const confirmed = [{ ...email("off"), required: true }];
  await put.answer(confirmed);
  expect(shown).toMatchObject({ settings: confirmed, saving: null, error: null });
  await old.answer(on);
  expect(shown).toMatchObject({ settings: confirmed, saving: null, error: null });
  expect(cached).toEqual(confirmed);
});

it("ignores answers and errors from previous visits but accepts a fresh read", async () => {
  const old = deferred();
  const failed = deferred();
  artifacts.notificationSettings.mockReturnValueOnce(old.promise).mockReturnValueOnce(failed.promise).mockResolvedValueOnce(off);
  await render();
  await render(false);
  await old.answer(off);
  expect(shown.settings).toEqual(on);
  expect(cached).toEqual(on);
  await render();
  await render(false);
  await render();
  await failed.refuse("Offline");
  expect(shown).toMatchObject({ settings: off, error: null });
  expect(cached).toEqual(off);
});

it("defers a new visit's read until the pending write settles", async () => {
  const put = deferred();
  const fresh = deferred();
  artifacts.notificationSettings.mockResolvedValueOnce(on).mockReturnValueOnce(fresh.promise);
  artifacts.setNotificationSettings.mockReturnValueOnce(put.promise);
  await render();
  await turnOff();
  await render(false);
  await render();
  expect(shown).toMatchObject({ settings: off, saving: "my_sessions:email", error: null });
  expect(cached).toEqual(on);
  expect(artifacts.notificationSettings).toHaveBeenCalledOnce();
  await put.refuse("Offline");
  expect(shown).toMatchObject({ settings: on, saving: null, error: "Offline" });
  expect(cached).toEqual(on);
  expect(artifacts.notificationSettings).toHaveBeenCalledTimes(2);
  await fresh.answer(off);
  expect(shown.settings).toEqual(off);
  expect(cached).toEqual(off);
});
