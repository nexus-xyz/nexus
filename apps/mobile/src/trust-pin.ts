import type { DeviceTrustMode } from "@nexus/kit/device-trust";
import { deviceTrustOwner, settleDeviceTrust, type SettledDeviceTrust, trustGatewayList } from "@nexus/kit/device-trust-pin";

/**
 * The device trust this phone follows (`@nexus/kit/device-trust-pin`): approvals, unless the person opted in here to
 * Gateway's own list. Every read of the devices list goes through {@link phoneTrustMode}, never through the list's
 * own `trust`. The pins live in the app's store (`device-trust.ts`). No React Native here, so vitest runs it.
 */
let owner: string | undefined;
let waits = false;

/** The person whose devices lists this phone reads: the sign-in sets it. With no person known, nothing is pinned. */
export function setDeviceTrustOwner(gateway: string | undefined, person: string | undefined): void {
  const next = gateway && person ? deviceTrustOwner(gateway, person) : undefined;
  if (next !== owner) waits = false;
  owner = next;
}

/** The trust this phone follows for a devices list it read, pinned for the next read. */
export function settlePhoneTrust(list: object | null | undefined): SettledDeviceTrust {
  const settled: SettledDeviceTrust = owner ? settleDeviceTrust(owner, list) : { mode: "approvals", gatewayWaits: false };
  waits = settled.gatewayWaits;
  return settled;
}

/** {@link settlePhoneTrust}'s mode. */
export function phoneTrustMode(list: object | null | undefined): DeviceTrustMode {
  return settlePhoneTrust(list).mode;
}

/** Whether the last list this phone read offers Gateway's trust, and this phone waits for the person's opt-in. */
export function gatewayListWaits(): boolean {
  return waits;
}

/** The person chose, on this phone, to trust Gateway's device list. The next read of the list follows it. */
export function trustGatewayHere(): void {
  if (!owner) return;
  trustGatewayList(owner);
  waits = false;
}

/** The pins went with the device key: no list waits until the next read. */
export function forgetGatewayWait(): void {
  waits = false;
}
