// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";

const app = vi.hoisted(() => ({ change: (_state: string) => {} }));
vi.mock("react-native", () => ({
  AppState: { currentState: "active", addEventListener: (_: string, on: (state: string) => void) => { app.change = on; return { remove: () => undefined }; } },
}));

const { useSideChatRead } = await import("./use-side-chat");

afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

it("may wake the machine for the first read and Retry only, not for a poll or a return to the app", async () => {
  vi.useFakeTimers();
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const wakes: boolean[] = [];
  const read = async (_held: number | undefined, wake: boolean) => { wakes.push(wake); return wakes.length; };
  let retry = () => {};
  const Screen = () => { retry = useSideChatRead(read, 5_000).retry; return null; };
  const root = createRoot(document.createElement("div"));
  await act(async () => root.render(createElement(Screen)));
  await act(async () => { await vi.advanceTimersByTimeAsync(5_000); });
  await act(async () => app.change("active"));
  await act(async () => retry());
  expect(wakes).toEqual([true, false, false, true]);
  await act(async () => root.unmount());
});
