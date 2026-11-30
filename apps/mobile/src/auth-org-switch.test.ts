// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// An organization switch revokes the token it leaves. Nothing still holding that token may sign the person out.

const native = vi.hoisted(() => ({
  stored: "",
  platform: { OS: "ios", Version: "27.0", isPad: false },
  inbox: { clear: vi.fn(async () => undefined), setAccount: vi.fn(async () => undefined) },
}));
vi.mock("expo-crypto", () => ({}));
vi.mock("expo-secure-store", () => ({
  AFTER_FIRST_UNLOCK_THIS_DEVICE_ONLY: "device-only",
  getItemAsync: async () => native.stored,
  setItemAsync: async (_key: string, value: string) => {
    native.stored = value;
  },
  deleteItemAsync: async () => {
    native.stored = "";
  },
}));
vi.mock("expo-constants", () => ({ default: { expoConfig: { extra: {} } } }));
vi.mock("expo-web-browser", () => ({}));
vi.mock("react-native", () => ({ Platform: native.platform }));
vi.mock("./managed", () => ({ useManagedConfig: () => ({}) }));
vi.mock("./store", () => ({ forgetAll: vi.fn(), forgetCaches: vi.fn(), load: vi.fn(), remove: vi.fn(), save: vi.fn() }));
vi.mock("./chat-images", () => ({ forgetImages: vi.fn() }));
vi.mock("./device-key", () => ({ forgetDeviceKey: vi.fn(async () => undefined) }));
vi.mock("./share-inbox-native", () => ({ accountKey: async () => "account-key", shareInbox: native.inbox }));

const { AuthProvider, useAuth } = await import("./auth");

const GATEWAY = "https://api.nexus.inc";
const TENANTS = {
  acme: { id: "org_acme", slug: "acme", kind: "organization", name: "Acme" },
  personal: { id: "personal_ana", kind: "personal", name: "Ana" },
} as const;

let auth: ReturnType<typeof useAuth>;
let root: Root;
let revoked: Set<string>;
let issued: number;
/** A request the test answers itself, after the switch. */
let held: ((response: Response) => void) | undefined;

function Capture() {
  auth = useAuth();
  return null;
}

const bearer = (init?: RequestInit) => new Headers(init?.headers).get("authorization")?.replace("Bearer ", "") ?? "";
const unauthorized = () => Response.json({ error: { code: "unauthorized", message: "Token revoked" } }, { status: 401 });

beforeEach(async () => {
  revoked = new Set();
  issued = 0;
  held = undefined;
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  native.stored = JSON.stringify({ gateway: GATEWAY, token: "tok_0", org: "personal_ana", orgName: "Personal", name: "Ana", user: "user_ana" });
  vi.stubGlobal("fetch", vi.fn<typeof fetch>(async (input, init) => {
    const path = new URL(String(input)).pathname;
    const token = bearer(init);
    if (path === "/v1/modules") return new Promise<Response>((resolve) => { held = resolve; });
    if (revoked.has(token)) return unauthorized();
    if (path === "/v1/auth/logout") {
      revoked.add(token);
      return Response.json({ revoked: true });
    }
    if (path === "/v1/orgs/switch") {
      const { org } = JSON.parse(String(init?.body)) as { org: keyof typeof TENANTS };
      return Response.json({ token: `tok_${++issued}`, tokenKind: "cli", tenant: TENANTS[org], user: { id: "user_ana", name: "Ana" } });
    }
    throw new Error(`unexpected ${path}`);
  }));
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(createElement(AuthProvider, { children: createElement(Capture) })));
  expect(auth.org).toBe("personal_ana");
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("undoes a switch with the new organization's token, from the action the switch's toast kept", async () => {
  // The toast's Undo holds the `switchOrg` of the render before the switch.
  const before = auth;
  await act(() => before.switchOrg("acme"));
  expect(auth.org).toBe("acme");
  expect(revoked).toEqual(new Set(["tok_0"]));

  await act(() => before.switchOrg("personal"));
  expect(auth.org).toBe("personal_ana");
  expect(auth.core).toBeTruthy();
  expect(auth.notice).toBeNull();
  expect(revoked).toEqual(new Set(["tok_0", "tok_1"]));
});

it("stays signed in when a request in flight on the old token gets a 401 after the switch", async () => {
  const inFlight = auth.core!.modules().catch(() => "refused");
  await act(() => auth.switchOrg("acme"));
  await act(async () => {
    held!(unauthorized());
    expect(await inFlight).toBe("refused");
  });
  expect(auth.org).toBe("acme");
  expect(auth.core).toBeTruthy();
  expect(auth.notice).toBeNull();
});

it("signs out with a notice when the current token is refused", async () => {
  const inFlight = auth.core!.modules().catch(() => "refused");
  await act(async () => {
    held!(unauthorized());
    await inFlight;
  });
  expect(auth.core).toBeNull();
  expect(auth.notice).toMatch(/expired or was revoked/);
});
