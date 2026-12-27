import { closeSync, fsyncSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { APP_ID, configDir, sandboxOn } from './paths'
import { log } from './log'

// The Gateway sign-in of this app alone. The installed Nexus app has its own, under other names, and this file never
// reads, copies, changes or deletes that one: signing out here ends a token that only this app holds.
// - Linux: `vault.json` in this app's config folder, a map from Gateway URL to token (owner-only).
// - macOS: Keychain. Windows: Credential Manager. Both under this app's id.
// - Windows with the agent sandbox on: `vault.bin` in the config folder. Every program of the person can read Credential
//   Manager, an agent in the sandbox too, and that folder is closed to it. Main seals the text for the person
//   (safeStorage). An item of Credential Manager moves on its first read.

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
/** A second file, then a rename: a stop in the middle leaves the old one whole. */
function writeWhole(path: string, text: string) {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 })
  const next = `${path}.${process.pid}.new`
  rmSync(next, { force: true })
  const file = openSync(next, 'wx', 0o600)
  try {
    writeFileSync(file, text)
    fsyncSync(file)
  } finally {
    closeSync(file)
  }
  renameSync(next, path)
}

/** Main's half of the sealed file. `open` answers null for bytes that are not ours to open. */
export interface Seal {
  seal(text: string): Promise<string>
  open(sealed: string): Promise<string | null>
}
let sealer: Seal | undefined
export const sealWith = (seal: Seal) => void (sealer = seal)

const sealedPath = () => join(configDir(), 'vault.bin')
async function readSealed(): Promise<Record<string, string>> {
  let sealed: string
  try {
    sealed = readFileSync(sealedPath(), 'utf8')
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return {}
    throw new Error(`The saved sign-in cannot be read (${(error as NodeJS.ErrnoException).code ?? 'unknown'}): ${sealedPath()}`, { cause: error })
  }
  const text = await sealer!.open(sealed)
  try {
    const map: unknown = JSON.parse(text ?? '')
    if (typeof map === 'object' && map !== null && !Array.isArray(map)) return map as Record<string, string>
  } catch {}
  renameSync(sealedPath(), `${sealedPath()}.broken`)
  log('warn', 'the saved sign-in could not be opened, and is kept beside as vault.bin.broken')
  return {}
}

/** One change after the other: each reads the file, and writes all of it. */
let turn: Promise<unknown> = Promise.resolve()
function editSealed(change: (map: Record<string, string>) => void): Promise<void> {
  const next = turn.then(async () => {
    const map = await readSealed()
    change(map)
    writeWhole(sealedPath(), await sealer!.seal(JSON.stringify(map)))
  })
  turn = next.catch(() => {})
  return next
}

async function getSealed(gateway: string): Promise<string | null> {
  await turn
  const kept = (await readSealed())[gateway]
  if (kept) return kept
  const old = await osGet(SERVICE, gateway)
  if (!old) return null
  // In the file first. Until that worked, it stays where it was.
  await editSealed((map) => (map[gateway] = old)).then(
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
const useSealed = () => process.platform === 'win32' && sandboxOn()

export async function getToken(gateway: string): Promise<string | null> {
  if (process.env.NEXUS_API_KEY) return process.env.NEXUS_API_KEY
  if (memory.has(gateway)) return memory.get(gateway) ?? null
  const token = useFile() ? (readVault()[gateway] ?? null) : useSealed() ? await getSealed(gateway) : await osGet(SERVICE, gateway)
  memory.set(gateway, token)
  return token
}

export async function setToken(gateway: string, token: string) {
  if (useFile()) writeVault({ ...readVault(), [gateway]: token })
  else if (useSealed()) {
    await editSealed((map) => (map[gateway] = token))
    await osDelete(SERVICE, gateway)
  } else await osSet(SERVICE, gateway, token)
  memory.set(gateway, token)
}

export async function deleteToken(gateway: string) {
  memory.set(gateway, null)
  if (useFile()) {
    const map = readVault()
    delete map[gateway]
    writeVault(map)
  } else {
    // Both places, so that no copy comes back with the next read.
    await osDelete(SERVICE, gateway)
    if (useSealed() && (await readSealed())[gateway]) await editSealed((map) => delete map[gateway])
  }
}
