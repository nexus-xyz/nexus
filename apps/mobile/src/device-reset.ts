/**
 * What the phone says about an admin's reset of the person's devices (`GET /v1/devices/reset`), and how it cancels
 * one. A new device is an email from Nexus, not a notice here. No React Native, so vitest runs it.
 */
import type { DeviceReset, E2eDevice } from "@nexus/kit";
import { b64u, resetCancelMessage, sign, type DeviceKey } from "@nexus/kit/e2e";

/** The words when this phone cannot sign: the person acts from a device that can. */
export const CANCEL_ELSEWHERE = "Open Nexus on a trusted computer to cancel it.";

/** The open reset the phone tells the person about: a waiting one only. */
export function shownReset(reset: DeviceReset | null | undefined): DeviceReset | undefined {
  return reset?.state === "waiting" ? reset : undefined;
}

export function resetText(reset: DeviceReset): string {
  const ready = new Date(reset.readyAt).toLocaleString("en-US", { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });
  return `An admin started a reset of your devices. It is ready at ${ready}. Not you? Cancel it.`;
}

/**
 * This phone as a signer: its trusted device and key, or `undefined` when it holds no key or Gateway does not list
 * its device as trusted.
 */
export type PhoneSigner = { device: E2eDevice; holder: DeviceKey };

export function phoneSigner(self: E2eDevice | undefined, holder: DeviceKey | undefined): PhoneSigner | undefined {
  return self && holder && self.state === "trusted" ? { device: self, holder } : undefined;
}

/** The body of "Cancel reset", signed by this phone. */
export async function cancelResetBody(signer: PhoneSigner, resetId: string) {
  return { resetId, deviceId: signer.device.id, signature: b64u(await sign(signer.holder, resetCancelMessage(resetId))) };
}
