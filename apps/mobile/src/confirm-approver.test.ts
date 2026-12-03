// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { E2eDevice } from "@nexus/kit";
import { confirmDeviceApprover, memoryDeviceTrust, setDeviceTrustStore } from "@nexus/kit/device-trust";
import { approvalMessage, b64u, generateDeviceKey, sign } from "@nexus/kit/e2e";
import { deviceFingerprint } from "@nexus/kit/pairing";
import { confirmLabel } from "./code-sessions";

// The approver confirmation: a phone whose approver is confirmed already moves the flow on, instead of stalling on
// a line that says so.

vi.mock("react-native", () => {
  const view = ({ children }: { children?: ReactNode }) => createElement("div", null, children);
  return { ActivityIndicator: () => createElement("progress"), Text: view, View: view };
});
vi.mock("./connect-controls", () => ({ ConnectButton: ({ label }: { label: string }) => createElement("button", null, label) }));
vi.mock("./controls", () => ({ TextInput: () => createElement("input") }));
vi.mock("./haptics", () => ({ haptic: vi.fn() }));
vi.mock("./theme", () => ({ text: {}, useTheme: () => ({}) }));

const { ApproverConfirmation } = await import("./confirm-approver");

let host: HTMLDivElement;
let root: Root;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  setDeviceTrustStore(memoryDeviceTrust());
  host = document.createElement("div");
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

async function paired() {
  const [computer, phone] = await Promise.all([generateDeviceKey(), generateDeviceKey()]);
  const base = { kind: "device", state: "trusted", createdAt: "2026-11-01T00:00:00Z", approvedAt: "2026-11-01T00:01:00Z", revokedAt: null } satisfies Partial<E2eDevice>;
  const approver: E2eDevice = { ...base, id: "dev_mac", name: "Mac", encryptionKey: b64u(computer.encryptionKey), signingKey: b64u(computer.signingKey), approvedBy: null, approvalSignature: null };
  const self: E2eDevice = { ...base, id: "dev_phone", name: "Phone", encryptionKey: b64u(phone.encryptionKey), signingKey: b64u(phone.signingKey), approvedBy: "dev_mac",
    approvalSignature: b64u(await sign(computer, approvalMessage("dev_phone", phone.encryptionKey, phone.signingKey))) };
  const devices = [approver, self];
  return { approver, devices, phone, ready: { kind: "ready" as const, reader: { deviceId: "dev_phone", holder: phone }, devices } };
}

it("moves the flow on when the approver was confirmed already", async () => {
  const { approver, devices, phone, ready } = await paired();
  await confirmDeviceApprover(devices, { deviceId: "dev_phone", ...phone, holder: phone }, (await deviceFingerprint(approver)).code);
  const onConfirmed = vi.fn();
  await act(async () => root.render(createElement(ApproverConfirmation, { ready, onConfirmed })));
  await vi.waitFor(() => expect(onConfirmed).toHaveBeenCalledOnce());
});

it("asks for the fingerprint, and does not move on, while the approver is not confirmed", async () => {
  const { ready } = await paired();
  const onConfirmed = vi.fn();
  await act(async () => root.render(createElement(ApproverConfirmation, { ready, onConfirmed })));
  await vi.waitFor(() => expect(host.textContent).toContain("Confirm approver"));
  expect(onConfirmed).not.toHaveBeenCalled();
  expect(confirmLabel("Mac")).toBe("Confirm Mac");
  expect(confirmLabel(" ")).toBe("Confirm the approving device");
});
