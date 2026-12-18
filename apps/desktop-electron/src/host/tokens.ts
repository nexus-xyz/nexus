import { readFileSync, writeFileSync, mkdirSync, chmodSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { configDir } from './paths'
import { log } from './log'

// The Gateway sign-in, shared with the GPUI app (crates/nexus-desktop-core/src/secrets.rs):
// - Linux: `vault.json` in the config folder, a map from Gateway URL to token (owner-only).
// - macOS: Keychain. GPUI keeps its items under `xyz.nexus.desktop-gpui`; older installs under `xyz.nexus.desktop`.
//   Electron reads GPUI's item once (one Keychain prompt), then keeps its own copy under `xyz.nexus.desktop-electron`
//   so later launches never prompt.
// - Windows: Credential Manager, service `xyz.nexus.desktop`.

const BASE = process.env.NEXUS_DESKTOP_KEYCHAIN_SERVICE || 'xyz.nexus.desktop'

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
function readVault(): Record<string, string> {
  try {
    return JSON.parse(readFileSync(vaultPath(), 'utf8')) as Record<string, string>
  } catch {
    return {}
  }
}
function writeVault(map: Record<string, string>) {
  mkdirSync(dirname(vaultPath()), { recursive: true, mode: 0o700 })
  writeFileSync(vaultPath(), JSON.stringify(map), { mode: 0o600 })
  chmodSync(vaultPath(), 0o600)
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

const useFile = () => process.env.NEXUS_DESKTOP_KEYCHAIN === 'file' || (process.platform === 'linux' && process.env.NEXUS_DESKTOP_KEYCHAIN !== 'os')

export async function getToken(gateway: string): Promise<string | null> {
  if (process.env.NEXUS_API_KEY) return process.env.NEXUS_API_KEY
  if (memory.has(gateway)) return memory.get(gateway) ?? null
  let token: string | null = null
  if (useFile()) token = readVault()[gateway] ?? null
  else if (process.platform === 'darwin') {
    token = (await osGet(`${BASE}-electron`, gateway)) ?? null
    if (!token) {
      token = (await osGet(`${BASE}-gpui`, gateway)) ?? (await osGet(BASE, gateway))
      if (token) await osSet(`${BASE}-electron`, gateway, token).catch(() => {})
    }
  } else token = await osGet(BASE, gateway)
  memory.set(gateway, token)
  return token
}

export async function setToken(gateway: string, token: string) {
  memory.set(gateway, token)
  if (useFile()) writeVault({ ...readVault(), [gateway]: token })
  else if (process.platform === 'darwin') {
    await osSet(`${BASE}-electron`, gateway, token)
    // Keep GPUI signed in to the same account too.
    await osSet(`${BASE}-gpui`, gateway, token).catch(() => {})
  } else await osSet(BASE, gateway, token)
}

export async function deleteToken(gateway: string) {
  memory.set(gateway, null)
  if (useFile()) {
    const map = readVault()
    delete map[gateway]
    writeVault(map)
  } else if (process.platform === 'darwin') {
    await osDelete(`${BASE}-electron`, gateway)
    await osDelete(`${BASE}-gpui`, gateway)
  } else await osDelete(BASE, gateway)
}
