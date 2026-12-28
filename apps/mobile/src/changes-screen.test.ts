// @vitest-environment happy-dom
import { act, createElement, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// A failed read of the session keeps the commit or pull request form that is open on Changes.

const shown = vi.hoisted(() => ({ row: undefined as unknown, error: "" }));
vi.mock("expo-router", () => ({ Stack: { Screen: () => null }, useLocalSearchParams: () => ({ id: "cs_1" }) }));
vi.mock("@/auth", () => ({ useCore: () => ({}) }));
vi.mock("@/connection-intent", () => ({ clientIdentity: () => "client" }));
vi.mock("@/list", () => ({ Blank: ({ title }: { title: string }) => createElement("p", null, title) }));
vi.mock("@/use-cloud-session", () => ({ useCloudSession: () => ({ ...shown, refresh: () => undefined }) }));
vi.mock("@/cloud-changes-screen", () => ({
  CloudChangesScreen: () => {
    const [text, setText] = useState("");
    return createElement("button", { onClick: () => setText("Typed title") }, text || "Empty form");
  },
}));

const { default: Changes } = await import("@/app/(app)/(main)/cloud-sessions/[id]/changes");
const row = { sessionId: "cs_1", machineId: "cm_1", threadId: "t_1", live: true };
let root: Root;
let page: HTMLElement;
const show = async (next: Partial<typeof shown>) => {
  Object.assign(shown, { error: "" }, next);
  await act(async () => root.render(createElement(Changes)));
};

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  page = document.createElement("div");
  root = createRoot(page);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("keeps the typed form through a failed read", async () => {
  await show({ row });
  await act(async () => page.querySelector("button")!.click());
  await show({ row: { ...row }, error: "Gateway did not answer." });
  expect(page.textContent).toBe("Typed title");
  await show({ row });
  expect(page.textContent).toBe("Typed title");
});

it("says why the session does not open when none is shown", async () => {
  await show({ row: undefined, error: "Gateway did not answer." });
  expect(page.textContent).toBe("Couldn’t open this session");
});
