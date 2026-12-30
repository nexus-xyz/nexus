import { readFileSync, renameSync } from 'node:fs'
import { join } from 'node:path'
import { APP_ID, configDir, sandboxOn, sealedFile } from './paths'
import { log } from './log'
import { SealedMap, SealOff, writeWhole } from './sealed'

// The Gateway sign-in of this app alone. The installed Nexus app has its own, under other names, and this file never
// reads, copies, changes or deletes that one: signing out here ends a token that only this app holds.
// - Linux: `vault.json` in this app's config folder, a map from Gateway URL to token (owner-only).
// - macOS: `vault.bin` in the config folder, sealed with the app's one key in the Keychain (./sealed.ts). An item of its
//   own would be a second question for whoever opens a build with another signature.
// - Windows: Credential Manager, under this app's id. With the agent sandbox on, `vault.bin` as on a Mac, in a folder
//   that is closed to agents. An item of Credential Manager moves on its first read.

const SERVICE = APP_ID

// The type only: the module itself loads on first use.
// eslint-disable-next-line @typescript-eslint/consistent-type-imports
type KeyringModule = typeof import('@napi-rs/keyring')
let keyring: KeyringModule | null = null
async function kr(): Promise<KeyringModule | null> {
  if (keyring) return keyring
  try {
    keyring = await import('@napi-rs/keyring')
    return keyring
  } catch (e) {
    log('warn', `keyring unavailable: ${String(e)}`)
    return null
  }
}

const vaultPath = () => join(configDir(), 'vault.json')
/** Only a file that is not there counts as empty. One that cannot be read holds sign-ins, so nothing writes over it. */
function readVault(): Record<string, string> {
  let text: string
  try {
    text = readFileSync(vaultPath(), 'utf8')
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return {}
    throw new Error(`The saved sign-in cannot be read (${(error as NodeJS.ErrnoException).code ?? 'unknown'}): ${vaultPath()}`, { cause: error })
  }
  try {
    const map: unknown = JSON.parse(text)
    if (typeof map === 'object' && map !== null && !Array.isArray(map)) return map as Record<string, string>
  } catch {}
  // Not readable as what it is: kept beside, so that the person can sign in again and nothing is lost.
  renameSync(vaultPath(), `${vaultPath()}.broken`)
  log('warn', 'the saved sign-in was damaged, and is kept beside as vault.json.broken')
  return {}
}
const writeVault = (map: Record<string, string>) => writeWhole(vaultPath(), JSON.stringify(map))
const sealed = new SealedMap(() => sealedFile('vault'), 'sign-in')
async function getSealed(gateway: string): Promise<string | null> {
  const kept = await sealed.get(gateway).catch((error: unknown) => {
    // The person said no: nobody is signed in in this run, and the file waits for the next one.
    if (error instanceof SealOff && process.platform === 'darwin') return undefined
    throw error
  })
  // A Mac would ask for a password before it gives an item of an earlier build away: those are never read.
  if (kept || process.platform !== 'win32') return kept ?? null
  const old = await osGet(SERVICE, gateway)
  if (!old) return null
  // In the file first. Until that worked, it stays where it was.
  await sealed.set(gateway, old).then(
    () => osDelete(SERVICE, gateway),
    (error: unknown) => log('warn', `the sign-in stays in Credential Manager for now: ${String(error)}`),
  )
  return old
}

const memory = new Map<string, string | null>()

async function osGet(service: string, account: string): Promise<string | null> {
  const k = await kr()
  if (!k) return null
  try {
    return new k.Entry(service, account).getPassword() ?? null
  } catch {
    return null
  }
}
async function osSet(service: string, account: string, value: string) {
  const k = await kr()
  if (!k) throw new Error('The credential store is not available.')
  new k.Entry(service, account).setPassword(value)
}
async function osDelete(service: string, account: string) {
  const k = await kr()
  try {
    k && new k.Entry(service, account).deletePassword()
  } catch {}
}

/** The engine follows it for its own secrets, in a place apart from this one (./local.ts, `engineEnv`). */
export const useFile = (env = process.env) => env.NEXUS_DESKTOP_KEYCHAIN === 'file' || (process.platform === 'linux' && env.NEXUS_DESKTOP_KEYCHAIN !== 'os')
const useSealed = () => process.platform === 'darwin' || (process.platform === 'win32' && sandboxOn())

async function read(account: string): Promise<string | null> {
  if (memory.has(account)) return memory.get(account) ?? null
  const text = useFile() ? (readVault()[account] ?? null) : useSealed() ? await getSealed(account) : await osGet(SERVICE, account)
  memory.set(account, text)
  return text
}

async function write(account: string, text: string) {
  if (useFile()) writeVault({ ...readVault(), [account]: text })
  else if (useSealed()) {
    await sealed.set(account, text).catch(async (error: unknown) => {
      if (!(error instanceof SealOff) || process.platform !== 'darwin') throw error
      // They said no to the keychain, and signed in all the same: for this run. The next one must not bring an older
      // sign-in back in its place.
      log('warn', 'the keychain is closed to the app, so the sign-in ends with this run')
      await sealed.drop()
    })
    if (process.platform === 'win32') await osDelete(SERVICE, account)
  } else await osSet(SERVICE, account, text)
  memory.set(account, text)
}

export async function getToken(gateway: string): Promise<string | null> {
  if (process.env.NEXUS_API_KEY) return process.env.NEXUS_API_KEY
  return read(gateway)
}

export const setToken = (gateway: string, token: string) => write(gateway, token)

/**
 * This computer's device key for `gateway` (./deviceKey.ts), beside its sign-in and under the desktop app's name for it.
 * A sign-out keeps it: the computer stays the same device for Gateway, and needs no new approval.
 */
const deviceAccount = (gateway: string) => `${gateway}#e2e-device`
export const getDeviceSecret = (gateway: string) => read(deviceAccount(gateway))
export const setDeviceSecret = (gateway: string, secret: string) => write(deviceAccount(gateway), secret)

export const deleteToken = (gateway: string) => remove(gateway)

async function remove(account: string) {
  memory.set(account, null)
  if (useFile()) {
    const map = readVault()
    delete map[account]
    writeVault(map)
  } else {
    // Both places, so that no copy comes back with the next read.
    if (process.platform !== 'darwin') await osDelete(SERVICE, account)
    // With no key nobody can take one out of it, and a sign-out holds in any case.
    if (useSealed()) await sealed.delete(account).catch((error: unknown) => (error instanceof SealOff ? sealed.drop() : Promise.reject(error)))
  }
}

/**
 * The person's sign-in in each of their organizations, beside the one of now. A switch back takes the same token again,
 * so the agents that began there keep their tools (Gateway's switch makes a new token each time, and the old stays good).
 * The list of them is kept too, so that a sign-out ends each one.
 */
const orgAccount = (gateway: string, org: string) => `${gateway}#org:${org}`
const orgsAccount = (gateway: string) => `${gateway}#orgs`
async function orgList(gateway: string): Promise<string[]> {
  try {
    const list: unknown = JSON.parse((await read(orgsAccount(gateway))) ?? '[]')
    return Array.isArray(list) ? list.filter((one): one is string => typeof one === 'string') : []
  } catch {
    return []
  }
}
export const getOrgToken = (gateway: string, org: string) => read(orgAccount(gateway, org))
export async function setOrgToken(gateway: string, org: string, token: string) {
  const list = await orgList(gateway)
  if (!list.includes(org)) await write(orgsAccount(gateway), JSON.stringify([...list, org]))
  await write(orgAccount(gateway, org), token)
}
export async function deleteOrgToken(gateway: string, org: string) {
  await remove(orgAccount(gateway, org))
  const list = await orgList(gateway)
  if (list.includes(org)) await write(orgsAccount(gateway), JSON.stringify(list.filter((one) => one !== org)))
}
/** Every organization's token, taken out of the store: the caller ends them at Gateway. */
export async function takeOrgTokens(gateway: string): Promise<string[]> {
  const tokens: string[] = []
  for (const org of await orgList(gateway)) {
    const token = await read(orgAccount(gateway, org))
    if (token) tokens.push(token)
    await remove(orgAccount(gateway, org))
  }
  await remove(orgsAccount(gateway))
  return tokens
}
