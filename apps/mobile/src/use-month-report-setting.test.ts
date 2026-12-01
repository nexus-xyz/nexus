// @vitest-environment happy-dom
import { act, createElement, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// The monthly usage report's switch: shown only to the people it reaches, changed at once and put back when the
// Gateway refuses, and not shown at all when the Gateway cannot read it.

type Setting = { on: boolean; applies: boolean };
const fixture = vi.hoisted(() => ({ artifacts: undefined as unknown }));
vi.mock("@/auth", () => ({ useArtifacts: () => fixture.artifacts }));
vi.mock("expo-router", () => ({ useFocusEffect: (effect: () => void) => useEffect(effect, [effect]) }));

const { useMonthReportSetting } = await import("./use-month-report-setting");

let root: Root;
let shown: ReturnType<typeof useMonthReportSetting>;
function Screen({ wanted }: { wanted: boolean }) {
  shown = useMonthReportSetting(wanted);
  return null;
}
const render = (wanted = true) => act(async () => root.render(createElement(Screen, { wanted })));

/** A Gateway client whose answers the test gives. */
function gateway(read: () => Promise<Setting>) {
  let settle!: { resolve: (value: Setting) => void; reject: (error: Error) => void };
  const put = vi.fn((_on: boolean) => new Promise<Setting>((resolve, reject) => { settle = { resolve, reject }; }));
  fixture.artifacts = { monthReportSetting: vi.fn(read), setMonthReportSetting: put };
  return { put, answer: (value: Setting) => act(async () => settle.resolve(value)), refuse: (message: string) => act(async () => settle.reject(new Error(message))) };
}

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("shows the change at once and keeps the Gateway's answer", async () => {
  const { put, answer } = gateway(async () => ({ on: true, applies: true }));
  await render();
  expect(shown.setting).toEqual({ on: true, applies: true });
  await act(async () => shown.set(false));
  expect(shown.setting?.on).toBe(false);
  expect(shown.saving).toBe(true);
  expect(put).toHaveBeenCalledWith(false);
  await answer({ on: false, applies: true });
  expect(shown).toMatchObject({ setting: { on: false, applies: true }, saving: false, error: null });
});

it("puts the switch back and says why when the Gateway refuses", async () => {
  const { refuse } = gateway(async () => ({ on: true, applies: true }));
  await render();
  await act(async () => shown.set(false));
  await refuse("Offline");
  expect(shown).toMatchObject({ setting: { on: true, applies: true }, saving: false, error: "Offline" });
});

it("shows no switch to a person the report does not reach, or when the read fails", async () => {
  gateway(async () => ({ on: true, applies: false }));
  await render();
  expect(shown.setting).toBeNull();
  await act(async () => root.unmount());

  root = createRoot(document.createElement("div"));
  gateway(async () => Promise.reject(Object.assign(new Error("Not found"), { status: 404 })));
  await render();
  expect(shown.setting).toBeNull();
  expect(shown.error).toBeNull();
});

it("reads nothing on a screen that does not show the switch", async () => {
  gateway(async () => ({ on: true, applies: true }));
  await render(false);
  expect((fixture.artifacts as { monthReportSetting: () => unknown }).monthReportSetting).not.toHaveBeenCalled();
  expect(shown.setting).toBeNull();
});
