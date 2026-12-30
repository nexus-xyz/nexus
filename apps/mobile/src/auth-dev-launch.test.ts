// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// A debug build's device-code sign-in survives a cold launch (#2158). The CI debug APK names no dev Gateway host
// (`extra.hosts` is fixed when the APK is built), while Metro gives the bundle the dev Gateway's address.

const DEV = "https://gateway.dev.nexus.xyz";
const KEY = "nexus.auth.local-code";
const native = vi.hoisted(() => ({ kept: new Map<string, string>(), platform: { OS: "android", Version: 34, isPad: false } }));
vi.mock("./development", () => ({ DEVELOPMENT_GATEWAY: "https://gateway.dev.nexus.xyz", DEVELOPMENT_NAMESPACE: ".local-code" }));
vi.mock("expo-crypto", () => ({}));
vi.mock("expo-secure-store", () => ({
  AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY: "device-only",
  getItemAsync: async (key: string) => native.kept.get(key) ?? null,
  setItemAsync: async (key: string, value: string) => {
    native.kept.set(key, value);
  },
  deleteItemAsync: async (key: string) => {
    native.kept.delete(key);
  },
}));
// As the CI debug APK's embedded app config: no hosts.
vi.mock("expo-constants", () => ({ default: { expoConfig: { extra: {} } } }));
vi.mock("expo-web-browser", () => ({}));
vi.mock("react-native", () => ({ Platform: native.platform }));
vi.mock("./managed", () => ({ useManagedConfig: () => ({}) }));
vi.mock("./store", () => ({ forgetAll: vi.fn(), forgetCaches: vi.fn(), load: vi.fn(), remove: vi.fn(), save: vi.fn() }));
vi.mock("./chat-images", () => ({ forgetImages: vi.fn() }));
vi.mock("./device-key", () => ({ forgetDeviceKey: vi.fn(async () => undefined) }));
vi.mock("./share-inbox-native", () => ({ accountKey: async () => "account-key", shareInbox: { clear: vi.fn(async () => undefined), setAccount: vi.fn(async () => undefined) } }));

const { AuthProvider, useAuth } = await import("./auth");

let auth: ReturnType<typeof useAuth>;
let root: Root;

function Capture() {
  auth = useAuth();
  return null;
}

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  // What `connectDevelopment` kept before the app was stopped.
  native.kept.clear();
  native.kept.set(KEY, JSON.stringify({ gateway: DEV, token: "tok_dev", org: "personal_e2e", tenant: "personal_e2e", orgName: "Personal", name: "[e2e]", user: "user_e2e" }));
  // The dev Gateway knows the token; production's does not.
  vi.stubGlobal("fetch", vi.fn<typeof fetch>(async (input) => {
    const url = new URL(String(input));
    if (url.origin !== DEV) return Response.json({ error: { code: "unauthorized", message: "Unknown token" } }, { status: 401 });
    return Response.json({ tenant: { id: "personal_e2e", kind: "personal" }, user: { id: "user_e2e", name: "[e2e]" } });
  }));
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(createElement(AuthProvider, { children: createElement(Capture) })));
});
afterEach(() => {
  act(() => root.unmount());
  vi.unstubAllGlobals();
});

it("keeps a dev Gateway sign-in on that Gateway at launch, so its first call does not sign the person out", async () => {
  expect(auth.gateway).toBe(DEV);
  await act(async () => {
    await auth.core!.me();
  });
  expect(auth.core).not.toBeNull();
  expect(auth.notice).toBeNull();
  expect(JSON.parse(native.kept.get(KEY)!)).toMatchObject({ gateway: DEV, token: "tok_dev" });
});
