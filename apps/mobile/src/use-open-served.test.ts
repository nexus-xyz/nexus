// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const server = vi.hoisted(() => ({ serves: false, replace: vi.fn() }));
vi.mock("expo-router", () => ({ router: { replace: server.replace } }));
vi.mock("./session-history", () => ({ sessionHref: ({ id }: { id: string }) => `/session/${id}` }));
vi.mock("./use-session-server", () => ({ useServedCloudSession: (id: string | undefined) => !!id && server.serves }));

const { useOpenServed } = await import("./use-open-served");
let root: Root;
let served: boolean;
function Probe({ id, inUse }: { id?: string; inUse: boolean }) {
  served = useOpenServed(id, inUse);
  return null;
}
const show = (props: { id?: string; inUse: boolean }) => act(async () => root.render(createElement(Probe, props)));

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  server.serves = false;
  server.replace.mockClear();
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("opens the served screen when nothing is in progress", async () => {
  await show({ id: "cs_1", inUse: false });
  server.serves = true;
  await show({ id: "cs_1", inUse: false });
  expect([served, server.replace.mock.calls]).toEqual([true, [["/session/cs_1"]]]);
});

it("stays while a message is in progress, and after it is sent", async () => {
  await show({ id: "cs_1", inUse: true });
  server.serves = true;
  await show({ id: "cs_1", inUse: true });
  await show({ id: "cs_1", inUse: false });
  expect([served, server.replace.mock.calls]).toEqual([false, []]);
});

it("stays when the session's id arrives after the text", async () => {
  server.serves = true;
  await show({ inUse: true });
  await show({ id: "cs_1", inUse: true });
  await show({ id: "cs_1", inUse: false });
  expect(served).toBe(false);
});

it("opens another session's served screen", async () => {
  server.serves = true;
  await show({ id: "cs_1", inUse: true });
  await show({ id: "cs_2", inUse: false });
  expect(server.replace.mock.calls).toEqual([["/session/cs_2"]]);
});
