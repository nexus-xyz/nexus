import { type DeviceTrustMemory, type DeviceTrustStore, rememberDeviceTrust, setDeviceTrustStore } from "@nexus/kit/device-trust";
import { type DeviceTrustPins, setDeviceTrustPins } from "@nexus/kit/device-trust-pin";
import { Storage } from "./store";
import { forgetGatewayWait } from "./trust-pin";

/**
 * What this phone remembers of its trusted devices (`@nexus/kit/device-trust`): every revoked id it saw,
 * and every device it verified, with its public keys. One key per device key, `device-trust:<scope>`, in the app's
 * store. It holds no secret. It outlives an expired sign-in, as the device key does (`forgetAll` keeps the prefix),
 * and goes with the device key (`forgetDeviceKey`).
 */
const PREFIX = "device-trust:";

export const phoneDeviceTrust: DeviceTrustStore = {
  // Synchronous read and write: no other check can run between them, so none loses a revocation.
  async remember(scope, seen) {
    const key = PREFIX + scope;
    const raw = Storage.getItemSync(key);
    const next = rememberDeviceTrust(raw ? (JSON.parse(raw) as DeviceTrustMemory) : undefined, seen);
    Storage.setItemSync(key, JSON.stringify(next));
    return next;
  },
};

/**
 * Whether this phone follows Gateway's own device trust, per person on a Gateway (`trust-pin.ts`): one key per owner,
 * `device-trust-pin:<owner>`. It goes with the device key too.
 */
const PIN_PREFIX = "device-trust-pin:";

export const phoneDeviceTrustPins: DeviceTrustPins = {
  get(owner) {
    const value = Storage.getItemSync(PIN_PREFIX + owner);
    return value === "gateway" || value === "approvals" ? value : undefined;
  },
  set: (owner, mode) => Storage.setItemSync(PIN_PREFIX + owner, mode),
};

/** Makes the kit's trust checks use this phone's store and pins. The root layout calls it once, before any screen. */
export function installDeviceTrust(): void {
  setDeviceTrustStore(phoneDeviceTrust);
  setDeviceTrustPins(phoneDeviceTrustPins);
}

/** Removes what this phone remembers, with its device key: a new key starts with no memory and no pin. */
export function forgetDeviceTrust(): void {
  forgetGatewayWait();
  try {
    for (const key of Storage.getAllKeysSync()) if (key.startsWith(PREFIX) || key.startsWith(PIN_PREFIX)) Storage.removeItemSync(key);
  } catch {
    // A memory that stays is the old key's: a new key's scope never reads it.
  }
}
