/**
 * What remote control reads from Gateway once and keeps, per signed-in client: the devices list (refreshed on an
 * unknown device, a trust change, or after {@link DEVICES_TTL_MS}, never per pass), the computers this phone verified
 * last, and Gateway's clock. Memory only.
 *
 * No React Native here, so vitest runs it.
 */
import type { CoreClient, DeviceList } from "@nexus/kit";
import type { ComputerPresence } from "@nexus/kit/computer-types";

export const DEVICES_TTL_MS = 10 * 60_000;

type Devices = Pick<CoreClient, "e2eDevices" | "registerE2eDevice">;
type Entry = { at: number; list: DeviceList } | undefined;

const devices = new WeakMap<object, { entry: Entry; reading?: Promise<DeviceList>; generation: number }>();
const verified = new WeakMap<object, Map<string, ComputerPresence>>();
const clocks = new WeakMap<object, number>();

function state(core: object) {
  let held = devices.get(core);
  if (!held) {
    held = { entry: undefined, generation: 0 };
    devices.set(core, held);
  }
  return held;
}

/**
 * The devices list: the kept one while it is younger than {@link DEVICES_TTL_MS}, else one read (one at a time).
 * `fresh` reads now: an unknown device, or a trust change this phone made or saw.
 */
export function readDevices(core: Pick<CoreClient, "e2eDevices">, options: { fresh?: boolean; signal?: AbortSignal; now?: number } = {}): Promise<DeviceList> {
  const held = state(core);
  const now = options.now ?? Date.now();
  if (!options.fresh && held.entry && now - held.entry.at < DEVICES_TTL_MS) return Promise.resolve(held.entry.list);
  if (held.reading && !options.fresh) return held.reading;
  const generation = ++held.generation;
  const reading = core.e2eDevices(options.signal).then((list) => {
    if (generation === held.generation) held.entry = { at: Date.now(), list };
    return list;
  }).finally(() => {
    if (held.reading === reading) held.reading = undefined;
  });
  held.reading = reading;
  return reading;
}

/** A list read elsewhere (the reader's own read on focus) is the newest: keep it. */
export function keepDevices(core: object, list: DeviceList, at = Date.now()) {
  const held = state(core);
  held.generation++;
  held.entry = { at, list };
}

/**
 * A trust change (a registration, an approval, a removal): the next read goes to Gateway, the computers verified with
 * the old list are forgotten, and whoever listens (the device links) hears it.
 */
export function forgetDevices(core: object) {
  const held = state(core);
  held.generation++;
  held.entry = undefined;
  verified.delete(core);
  for (const listener of [...trustListeners.get(core) ?? []]) listener();
}

const trustListeners = new WeakMap<object, Set<() => void>>();

/** Hears each trust change on this client (`forgetDevices`). Returns the unsubscribe. */
export function onTrustChange(core: object, listener: () => void): () => void {
  let listeners = trustListeners.get(core);
  if (!listeners) {
    listeners = new Set();
    trustListeners.set(core, listeners);
  }
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/**
 * `core` with the devices list read through this cache, for code that takes a client (`ensureGatewayDevice`). A
 * registration forgets the list. One wrapper per client, so code that keys on the client sees one.
 */
const wrappers = new WeakMap<object, Devices>();
export function cachedDevicesClient(core: Devices): Devices {
  let wrapped = wrappers.get(core);
  if (!wrapped) {
    wrapped = {
      e2eDevices: (signal?: AbortSignal) => readDevices(core, { signal }),
      registerE2eDevice: async (...args: Parameters<Devices["registerE2eDevice"]>) => {
        try {
          return await core.registerE2eDevice(...args);
        } finally {
          forgetDevices(core);
        }
      },
    } as Devices;
    wrappers.set(core, wrapped);
  }
  return wrapped;
}

/** The computers this phone verified on its last read of `GET /v1/computers`, and Gateway's clock then. */
export function keepComputers(core: object, computers: readonly ComputerPresence[], serverTime: number, receivedAt = Date.now()) {
  verified.set(core, new Map(computers.map((computer) => [computer.computerId, computer])));
  if (Number.isSafeInteger(serverTime) && serverTime > 0) clocks.set(core, serverTime - receivedAt);
}

export function verifiedComputer(core: object, computerId: string): ComputerPresence | undefined {
  return verified.get(core)?.get(computerId);
}

/** Gateway's clock now, from its last `serverTime`; this phone's clock before one. */
export function gatewayNow(core: object, local = Date.now()): number {
  return local + (clocks.get(core) ?? 0);
}
