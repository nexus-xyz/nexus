/**
 * When each of a person's devices last said it is here. A phone sends a heartbeat signed by its own device key while
 * its app is open (`PUT /v1/devices/{id}/presence`), and the person's computers read the times
 * (`GET /v1/devices/presence`) to show which phones are online. Times are Gateway's clock, in milliseconds.
 */
import { frame, scopeParts } from "./computer-protocol";
import type { ComputerScope } from "./computer-types";
import { b64u, type DeviceKey, sign } from "./e2e";

/** How often a phone in the foreground says it is here. Gateway writes a device's time at most every 15 s. */
export const HEARTBEAT_MS = 25_000;
/** A device seen this recently reads as online: two heartbeats may be lost. */
export const ONLINE_MS = 60_000;

export interface DevicePresenceBeat {
  version: 1;
  scope: ComputerScope;
  deviceId: string;
  issuedAt: number;
  signature: string;
}

export interface DevicePresence {
  deviceId: string;
  lastSeenAt: number;
  serverTime: number;
}

export interface DeviceSeen {
  deviceId: string;
  lastSeenAt: number;
}

export interface DevicePresenceList {
  devices: DeviceSeen[];
  serverTime: number;
}

/** The bytes a heartbeat signs: the scope, the device and when, each framed by its UTF-8 length. */
export function devicePresenceMessage(beat: Omit<DevicePresenceBeat, "signature">): string {
  return frame("nexus-device-presence-v1", [...scopeParts(beat.scope), beat.deviceId, String(beat.issuedAt)]);
}

/** A heartbeat for `deviceId`, signed with this device's key. */
export async function signDevicePresence(holder: DeviceKey, scope: ComputerScope, deviceId: string, issuedAt: number): Promise<DevicePresenceBeat> {
  const beat = { version: 1 as const, scope, deviceId, issuedAt };
  return { ...beat, signature: b64u(await sign(holder, devicePresenceMessage(beat))) };
}

/** Whether a device last seen at `lastSeenAt` is online at `serverTime`, both Gateway's clock. */
export function isOnline(lastSeenAt: number, serverTime: number): boolean {
  return serverTime - lastSeenAt < ONLINE_MS;
}
