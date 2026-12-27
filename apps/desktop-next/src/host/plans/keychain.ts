import { join } from 'node:path'
import { APP_ID, configDir } from '../paths'
import { SealedMap, SealOff } from '../sealed'
import { PlanToken } from '@shared/planToken'

// The one place that a plan's token is kept: the system's keychain, under this app's id. On a Mac, `plans.bin`, sealed
// with the app's one key in the keychain (../sealed.ts), so that the system asks about one item and not about each plan.
// Never a file that others can read, also not on a Linux without a keychain, where the sign-in to Nexus has one
// (../tokens.ts): a year of somebody's Claude plan is worth more than that. Such a computer says that it cannot.
//
// In the fakes (`NEXUS_DESKTOP_KEYCHAIN=file`) it is this process's memory, so no test reaches the real one.

export interface Keychain {
  get(id: string): Promise<PlanToken | undefined>
  /** Throws `NoKeychain` where nothing keeps it. */
  set(id: string, token: PlanToken): Promise<void>
  delete(id: string): Promise<void>
}
export class NoKeychain extends Error {
  constructor(why?: string) {
    super(why ?? "Nexus found no keychain on this computer, so it can't store your plan sign-in for the cloud. On Linux, install and unlock GNOME Keyring or KWallet, then try again.")
  }
}

/** On Linux only the desktop's own keychain counts. The library else falls back to the kernel's, which a restart empties. */
async function entryOf(id: string) {
  const { Entry } = await import('@napi-rs/keyring')
  return new Entry(APP_ID, `cloud-claude:${id}`, { linux: { store: 'secret-service' } })
}

/** No error of the keychain goes on: its words could hold what was given to it. */
const system: Keychain = {
  async get(id) {
    try {
      return PlanToken.of((await entryOf(id)).getPassword() ?? '')
    } catch {
      return undefined
    }
  },
  async set(id, token) {
    try {
      (await entryOf(id)).setPassword(token.reveal())
    } catch {
      throw new NoKeychain()
    }
    // One that takes it and does not give it back is none.
    if (!token.same(await system.get(id))) throw new NoKeychain()
  },
  async delete(id) {
    try {
      (await entryOf(id)).deletePassword()
    } catch {
      // Not there, or no keychain.
    }
  },
}

const file = new SealedMap(() => join(configDir(), 'plans.bin'), 'plans')
const sealed: Keychain = {
  get: async (id) => PlanToken.of((await file.get(id).catch(() => undefined)) ?? ''),
  set: (id, token) =>
    file.set(id, token.reveal()).catch((error: unknown) => {
      throw error instanceof SealOff ? new NoKeychain(error.message) : new NoKeychain()
    }),
  // With no key none can be taken out alone.
  delete: (id) => file.delete(id).catch((error: unknown) => (error instanceof SealOff ? file.drop() : undefined)),
}

export function memoryKeychain(): Keychain {
  const kept = new Map<string, PlanToken>()
  return {
    get: async (id) => kept.get(id),
    set: async (id, token) => void kept.set(id, token),
    delete: async (id) => void kept.delete(id),
  }
}
const none: Keychain = { get: async () => undefined, set: () => Promise.reject(new NoKeychain()), delete: async () => {} }

export const keychain = (kind = process.env.NEXUS_DESKTOP_KEYCHAIN): Keychain => (kind === 'none' ? none : kind === 'file' || kind === 'memory' ? memoryKeychain() : process.platform === 'darwin' ? sealed : system)
