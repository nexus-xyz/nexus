// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { forgetConnectionIntent, keepConnectionIntent } from "./connection-intent";
import { noteSignIn, signedInNow, takeSignIn } from "./first-run-connect";
import { useFirstRunConnect } from "./use-first-run-connect";

const fixture = vi.hoisted(() => ({
  push: vi.fn(),
  phone: { trust: "approvals" as "approvals" | "gateway", self: undefined as { state: string } | undefined },
  computers: [] as unknown[],
}));
vi.mock("expo-router", () => ({ router: { push: fixture.push } }));
vi.mock("./code-reader", () => ({ ensurePhoneDevice: vi.fn(async () => fixture.phone) }));
vi.mock("./reconnect", () => ({ connectionSignal: () => undefined }));

const core = {
  e2eDevices: vi.fn(),
  registerE2eDevice: vi.fn(),
  computers: vi.fn(async () => ({ computers: fixture.computers, serverTime: 0 })),
} as unknown as Parameters<typeof useFirstRunConnect>[0];

function Probe() {
  useFirstRunConnect(core);
  return null;
}

let host: HTMLDivElement;
let root: Root;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  vi.clearAllMocks();
  takeSignIn();
  forgetConnectionIntent();
  fixture.phone = { trust: "approvals", self: undefined };
  fixture.computers = [];
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => { await act(async () => root.unmount()); host.remove(); forgetConnectionIntent(); vi.unstubAllGlobals(); });

async function render() {
  await act(async () => { root.render(createElement(Probe)); });
  await act(async () => {});
}

it("opens Connect a computer right after a sign-in when no computer is connected", async () => {
  noteSignIn();
  await render();
  expect(fixture.push).toHaveBeenCalledWith("/connect");
  expect(signedInNow()).toBe(false);
});

it("stays put after a sign-in when a computer is connected", async () => {
  fixture.phone = { trust: "approvals", self: { state: "trusted" } };
  fixture.computers = [{ computerId: "computer_one" }];
  noteSignIn();
  await render();
  expect(fixture.push).not.toHaveBeenCalled();
  expect(signedInNow()).toBe(false);
});

it("stays put when Gateway vouches for the person's devices", async () => {
  fixture.phone = { trust: "gateway", self: { state: "trusted" } };
  noteSignIn();
  await render();
  expect(fixture.push).not.toHaveBeenCalled();
});

it("stays put on an app start with a kept sign-in", async () => {
  await render();
  expect(fixture.push).not.toHaveBeenCalled();
});

it("leaves a pairing link to open Connect a computer itself", async () => {
  keepConnectionIntent("nexus://connect#invite=one");
  noteSignIn();
  await render();
  expect(fixture.push).not.toHaveBeenCalled();
  expect(signedInNow()).toBe(false);
});
