import type { CoreClient, E2eDevice, RevokeDeviceRequest } from "@nexus/kit";
import { b64u, fromB64u, generateDeviceKey, revocationMessage, verify, type DeviceKey } from "@nexus/kit/e2e";
import { beforeEach, expect, it, vi } from "vitest";
import { removeText } from "./computer-status";

// Remove on Computers: the phone revokes the computer's device with its own key, and never itself.

const phone = vi.hoisted(() => ({ value: undefined as unknown }));
vi.mock("react-native", () => ({ AppState: { currentState: "active", addEventListener: () => ({ remove() {} }) } }));
vi.mock("expo-router", () => ({ useFocusEffect: () => undefined }));
vi.mock("./auth", () => ({ useAuth: () => ({}), useCore: () => undefined }));
vi.mock("./code-reader", () => ({ ensurePhoneDevice: async () => phone.value }));
vi.mock("./computer-journal", () => ({ computerJournal: vi.fn() }));
vi.mock("./computer-session", () => ({ computerSession: vi.fn() }));
vi.mock("./pending-approvals", () => ({ pendingApprovals: async () => [] }));

const { phoneApprover, removeComputer } = await import("./computers");

const row = (id: string, key: DeviceKey, state: E2eDevice["state"] = "trusted"): E2eDevice => ({
  id, name: id, kind: "device", state, encryptionKey: b64u(key.encryptionKey), signingKey: b64u(key.signingKey),
  approvedBy: null, approvalSignature: null, createdAt: "2026-11-01T00:00:00Z", approvedAt: "2026-11-01T00:00:00Z", revokedAt: null,
});

let holder: DeviceKey;
let devices: E2eDevice[];
let sent: { id: string; body: RevokeDeviceRequest }[];
let core: CoreClient;
beforeEach(async () => {
  holder = await generateDeviceKey();
  devices = [row("dev_phone", holder), row("dev_mac", await generateDeviceKey()), row("dev_old", await generateDeviceKey(), "revoked")];
  sent = [];
  phone.value = { list: { devices }, trust: "approvals", holder, self: devices[0] };
  core = {
    me: async () => ({ user: { id: "person" }, tenant: { id: "tenant" } }),
    revokeE2eDevice: async (id: string, body: RevokeDeviceRequest) => { sent.push({ id, body }); return { ...devices.find((d) => d.id === id)!, state: "revoked" }; },
  } as unknown as CoreClient;
});

it("revokes the computer's device, signed by this phone", async () => {
  await removeComputer(core, "https://gateway.test", "dev_mac");
  expect(sent).toHaveLength(1);
  expect(sent[0]!.id).toBe("dev_mac");
  expect(sent[0]!.body.revokerDeviceId).toBe("dev_phone");
  expect(await verify(holder.signingKey, revocationMessage("dev_mac"), fromB64u(sent[0]!.body.signature)!)).toBe(true);
});

it("never revokes this phone, an unknown device, or one revoked already", async () => {
  await expect(removeComputer(core, "https://gateway.test", "dev_phone")).rejects.toThrow("not one of your devices");
  await expect(removeComputer(core, "https://gateway.test", "dev_gone")).rejects.toThrow("not one of your devices");
  await removeComputer(core, "https://gateway.test", "dev_old");
  expect(sent).toHaveLength(0);
});

it("says what Remove does before it does it", () => {
  expect(removeText("MacBook")).toBe("This revokes MacBook's device. It stops syncing to this account, and this phone can't use it, until you set it up again on that computer.");
});

it("warns more when the computer is the one that approved this phone", () => {
  const approved = devices.map((device) => device.id === "dev_phone" ? { ...device, approvedBy: "dev_mac" } : device);
  expect(phoneApprover(approved, holder)).toBe("dev_mac");
  expect(phoneApprover(devices, holder)).toBeUndefined();
  const text = removeText("MacBook", true);
  expect(text).toContain("MacBook approved this phone.");
  expect(text).toContain("this phone can stop trusting devices MacBook approved later");
  expect(text).toContain("other computers may stop showing here until you set them up again too");
  expect(removeText("MacBook", false)).not.toContain("approved this phone");
});
