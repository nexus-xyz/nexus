/**
 * The device trust this device follows, pinned per person on a Gateway: the runner's pin
 * (`nexus-workbench/src/session_sync/keystore/trust_pin.rs`, `settle_trust`). Gateway's `trust: "gateway"` makes every
 * device it lists a key holder. This device follows it only after the person opts in here ({@link trustGatewayList}).
 * Gateway's answer alone never moves it, on a new device too. Going back to approvals needs no opt-in, and a later
 * Gateway trust needs a new one.
 *
 * The pins hold no secret. {@link deviceTrustPins} keeps them: the app's store on the phone
 * ({@link setDeviceTrustPins}), `localStorage` in the browser.
 */
import type { DeviceTrustMode } from "./device-trust";

/** Keeps each owner's pin. Synchronous, so a read and its write never interleave with another check. */
export interface DeviceTrustPins {
  get(owner: string): DeviceTrustMode | undefined;
  set(owner: string, mode: DeviceTrustMode): void;
}

/** What this device follows now. `gatewayWaits`: Gateway offers its list, and this device waits for the opt-in. */
export interface SettledDeviceTrust {
  mode: DeviceTrustMode;
  gatewayWaits: boolean;
}

/** The owner of a pin: one person on one Gateway. */
export function deviceTrustOwner(gateway: string, personId: string): string {
  let end = gateway.length;
  while (end > 0 && gateway[end - 1] === "/") end--;
  return JSON.stringify([gateway.slice(0, end), personId]);
}

/** The mode Gateway offers in a devices list (`DeviceList`). An absent `trust`, or any other value, is `approvals`. */
export function offeredDeviceTrust(list: object | null | undefined): DeviceTrustMode {
  return !!list && "trust" in list && list.trust === "gateway" ? "gateway" : "approvals";
}

/**
 * The mode this device follows for `owner` when Gateway sends `list`, pinned for the next read. Approvals is always
 * followed. Gateway is followed only when the pin is Gateway: the person opted in here.
 */
export function settleDeviceTrust(owner: string, list: object | null | undefined, pins: DeviceTrustPins = deviceTrustPins()): SettledDeviceTrust {
  const offered = offeredDeviceTrust(list);
  const pinned = pins.get(owner);
  const mode: DeviceTrustMode = offered === "gateway" && pinned === "gateway" ? "gateway" : "approvals";
  if (pinned !== mode) pins.set(owner, mode);
  return { mode, gatewayWaits: offered === "gateway" && mode === "approvals" };
}

/** The person chose, on this device, to trust Gateway's device list for `owner`. */
export function trustGatewayList(owner: string, pins: DeviceTrustPins = deviceTrustPins()): void {
  pins.set(owner, "gateway");
}

/** Pins in memory, for tests and for a process that keeps them only while it runs. */
export function memoryDeviceTrustPins(): DeviceTrustPins {
  const held = new Map<string, DeviceTrustMode>();
  return { get: (owner) => held.get(owner), set: (owner, mode) => void held.set(owner, mode) };
}

const PREFIX = "nexus-device-trust-pin:";

/** Pins in `storage` (the browser's `localStorage`), one key per owner. An unreadable value is no pin. */
export function storageDeviceTrustPins(storage: Pick<Storage, "getItem" | "setItem">): DeviceTrustPins {
  return {
    get(owner) {
      const value = storage.getItem(PREFIX + owner);
      return value === "gateway" || value === "approvals" ? value : undefined;
    },
    set: (owner, mode) => storage.setItem(PREFIX + owner, mode),
  };
}

let configured: DeviceTrustPins | undefined;
let fallback: DeviceTrustPins | undefined;

/** Sets the pins for a platform with no `localStorage`: the phone calls it once at start. */
export function setDeviceTrustPins(pins: DeviceTrustPins): void {
  configured = pins;
}

/**
 * The pins {@link settleDeviceTrust} uses by default: the ones set with {@link setDeviceTrustPins}, else
 * `localStorage`. With neither (Node, tests), the pins live in memory: no opt-in outlives the process.
 */
export function deviceTrustPins(): DeviceTrustPins {
  if (configured) return configured;
  const storage = (globalThis as { localStorage?: Storage }).localStorage;
  if (typeof storage?.getItem === "function") return storageDeviceTrustPins(storage);
  return (fallback ??= memoryDeviceTrustPins());
}
