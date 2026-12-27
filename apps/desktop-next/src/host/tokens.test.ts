import { mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

// The installed Nexus app's sign-in is on the same computer. Whatever happens to ours, that one stays as it was.

const GATEWAY = 'https://api.example.test'
const store = new Map<string, string>()
const touched = new Set<string>()
vi.mock('@napi-rs/keyring', () => ({
  Entry: class {
    readonly #key: string
    constructor(service: string, account: string) {
      touched.add(service)
      this.#key = `${service}|${account}`
    }
    getPassword = () => store.get(this.#key) ?? null
    setPassword = (value: string) => void store.set(this.#key, value)
    deletePassword = () => store.delete(this.#key)
  },
}))

const platform = Object.getOwnPropertyDescriptor(process, 'platform')!
let home = ''
beforeEach(() => {
  vi.resetModules()
  store.clear()
  touched.clear()
  home = mkdtempSync(join(tmpdir(), 'nexus-tokens-'))
  vi.stubEnv('HOME', home)
  vi.stubEnv('XDG_CONFIG_HOME', join(home, '.config'))
  for (const name of ['NEXUS_API_KEY', 'NEXUS_DESKTOP_KEYCHAIN']) vi.stubEnv(name, undefined)
})
afterEach(() => {
  Object.defineProperty(process, 'platform', platform)
  vi.unstubAllEnvs()
})

const SEAL = {
  seal: (text: string) => Promise.resolve(Buffer.from(text).toString('base64')),
  open: (sealed: string) => Promise.resolve(sealed.includes('!') ? null : Buffer.from(sealed, 'base64').toString()),
}
/** As at the next start of the app. */
const fresh = async (seal: Partial<typeof SEAL> = {}) => {
  vi.resetModules()
  const { sealWith } = await import('./sealed')
  sealWith({ ...SEAL, ...seal })
  return import('./tokens')
}
/** The key of the app is not to be had: on a Mac, the person pressed Deny. */
const denied = async () => {
  const no = async () => Promise.reject(new (await import('./sealed')).SealOff())
  return fresh({ seal: no, open: no })
}

const round = async () => {
  const { getToken, setToken, deleteToken } = await fresh()
  expect(await getToken(GATEWAY)).toBeNull()
  await setToken(GATEWAY, 'ours')
  const later = await fresh()
  expect(await later.getToken(GATEWAY)).toBe('ours')
  await deleteToken(GATEWAY)
}

it('leaves the installed app’s token file as it was', async () => {
  Object.defineProperty(process, 'platform', { value: 'linux' })
  const theirs = join(home, '.config', 'xyz.nexus.desktop', 'vault.json')
  mkdirSync(join(theirs, '..'), { recursive: true })
  const text = `{ "${GATEWAY}": "theirs", "later": "kept" }\n`
  writeFileSync(theirs, text)
  await round()
  expect(readFileSync(theirs, 'utf8')).toBe(text)
})

it.each(['darwin', 'win32'])('opens no item of the installed app on %s', async (value) => {
  Object.defineProperty(process, 'platform', { value })
  const theirs = ['xyz.nexus.desktop', 'xyz.nexus.desktop-gpui'].map((service) => `${service}|${GATEWAY}`)
  for (const key of theirs) store.set(key, 'theirs')
  // A name from the installed app's environment changes nothing.
  vi.stubEnv('NEXUS_DESKTOP_KEYCHAIN_SERVICE', 'xyz.nexus.desktop')
  await round()
  // A Mac asks for a password before it gives an item to another build of ours: there the app has none of its own.
  expect([...touched]).toEqual(value === 'darwin' ? [] : ['xyz.nexus.desktop-electron'])
  expect(theirs.map((key) => store.get(key))).toEqual(['theirs', 'theirs'])
})

it('gives an engine that runs from the installed app’s binary no way to that app’s token', async () => {
  const { engineEnv } = await import('./local')
  expect(engineEnv({ NEXUS_RUN: 'i1-2.x', NEXUS_API_KEY: 'k', npm_config_prefix: '/x', NEXUS_DESKTOP_KEYCHAIN: 'os', NEXUS_DESKTOP_KEYCHAIN_SERVICE: 'xyz.nexus.desktop' })).toEqual({ NEXUS_BYO_PROVIDERS: '1', NEXUS_DESKTOP_KEYCHAIN: 'memory', NEXUS_DESKTOP_KEYCHAIN_SERVICE: 'xyz.nexus.desktop-electron.engine' })
})

it.each([['linux', 'file'], ['darwin', 'os'], ['win32', 'os']])('lets our own engine keep secrets, under a name that has no sign-in of ours, on %s', async (platform, store) => {
  Object.defineProperty(process, 'platform', { value: platform })
  const { engineEnv } = await import('./local')
  expect(engineEnv({}, true)).toMatchObject({ NEXUS_DESKTOP_KEYCHAIN: store, NEXUS_DESKTOP_KEYCHAIN_SERVICE: 'xyz.nexus.desktop-electron.engine' })
  // A test that keeps its secrets in a file keeps the engine's there too.
  expect(engineEnv({ NEXUS_DESKTOP_KEYCHAIN: 'file' }, true).NEXUS_DESKTOP_KEYCHAIN).toBe('file')
})

it.each(['1', '0'])('tells the engine the choice of the agent sandbox: %s', async (choice) => {
  const { engineEnv } = await import('./local')
  expect(engineEnv({ NEXUS_DESKTOP_AGENT_SANDBOX: choice }).NEXUS_DESKTOP_AGENT_SANDBOX).toBe(choice)
  expect(engineEnv({})).not.toHaveProperty('NEXUS_DESKTOP_AGENT_SANDBOX')
})

it.each(['darwin', 'win32', 'linux'])('keeps the engine’s folder and where sessions work apart from the one with the sign-in and the settings on %s', async (value) => {
  Object.defineProperty(process, 'platform', { value })
  vi.stubEnv('NEXUS_DESKTOP_DATA_DIR', '')
  const { dataDir, configDir } = await import('./paths')
  const { foldersNow, settingsPath } = await import('./settings')
  const { worktrees, reviews } = foldersNow({})
  const config = `${configDir()}/`
  // Inside the folder that is closed to agents, and not beside the sign-in: the engine keeps secrets there.
  expect(dirname(dirname(settingsPath()))).toBe(configDir())
  for (const one of [dataDir(), worktrees, reviews]) expect(`${one}/`.startsWith(config) || config.startsWith(`${one}/`), one).toBe(false)
})

it.each(['darwin', 'win32', 'linux'])('closes the sign-in and the Browser to agents, and nothing they work in, on %s', async (value) => {
  Object.defineProperty(process, 'platform', { value })
  vi.stubEnv('NEXUS_DESKTOP_DATA_DIR', '')
  const { closedToAgents, configDir, dataDir, workFolders } = await import('./paths')
  const browser = join(configDir(), '..', 'Nexus Electron')
  expect(closedToAgents({ NEXUS_ELECTRON_USER_DATA: browser })).toEqual(['--close', configDir(), '--close', browser])
  // The engine does not start with a closed folder that holds one of these.
  for (const used of [dataDir(), ...Object.values(workFolders())]) for (const closed of [configDir(), browser]) expect(`${used}/`.startsWith(`${closed}/`)).toBe(false)
  expect(closedToAgents({ NEXUS_DESKTOP_KEYCHAIN: 'os' }).includes('--secret-service')).toBe(value === 'linux')
})

describe('Windows with the agent sandbox on', () => {
  const file = () => join(home, 'roaming', 'xyz.nexus.desktop-electron', 'vault.bin')
  const item = `xyz.nexus.desktop-electron|${GATEWAY}`
  beforeEach(() => {
    Object.defineProperty(process, 'platform', { value: 'win32' })
    vi.stubEnv('APPDATA', join(home, 'roaming'))
    vi.stubEnv('NEXUS_DESKTOP_AGENT_SANDBOX', 'on')
  })

  it('moves the sign-in out of Credential Manager', async () => {
    store.set(item, 'secret')
    expect(await (await fresh()).getToken(GATEWAY)).toBe('secret')
    expect(store.has(item)).toBe(false)
    expect(readFileSync(file(), 'utf8')).not.toContain('secret')
    expect(await (await fresh()).getToken(GATEWAY)).toBe('secret')
  })
  it('keeps the sign-in where it was when the file cannot be written', async () => {
    store.set(item, 'secret')
    const tokens = await fresh({ seal: () => Promise.reject(new Error('no')) })
    expect(await tokens.getToken(GATEWAY)).toBe('secret')
    expect(store.get(item)).toBe('secret')
  })
  it('signs in to the file only, keeps each of two at once, and signs out of both places', async () => {
    const tokens = await fresh()
    await Promise.all([tokens.setToken(GATEWAY, 'one'), tokens.setToken('https://two.test', 'two')])
    expect(store.size).toBe(0)
    store.set(item, 'old')
    await tokens.deleteToken(GATEWAY)
    const later = await fresh()
    expect([await later.getToken(GATEWAY), await later.getToken('https://two.test')]).toEqual([null, 'two'])
  })
  it('keeps a file beside that it cannot open, so that the person can sign in again', async () => {
    mkdirSync(join(file(), '..'), { recursive: true })
    writeFileSync(file(), '!')
    const tokens = await fresh()
    expect(await tokens.getToken(GATEWAY)).toBeNull()
    await tokens.setToken(GATEWAY, 'new')
    expect(readFileSync(`${file()}.broken`, 'utf8')).toBe('!')
  })
})

describe('a Mac', () => {
  const folder = () => join(home, 'Library', 'Application Support', 'xyz.nexus.desktop-electron')
  beforeEach(() => Object.defineProperty(process, 'platform', { value: 'darwin' }))

  it('keeps the sign-in sealed, and opens no item of the keychain for it', async () => {
    store.set(`xyz.nexus.desktop-electron|${GATEWAY}`, 'of an earlier build')
    const tokens = await fresh()
    expect(await tokens.getToken(GATEWAY)).toBeNull()
    await tokens.setToken(GATEWAY, 'secret')
    expect(readFileSync(join(folder(), 'vault.bin'), 'utf8')).not.toContain('secret')
    expect(await (await fresh()).getToken(GATEWAY)).toBe('secret')
    expect([...touched]).toEqual([])
  })
  it('keeps the sign-in of the app beside the installed one apart from that of the one in its place', async () => {
    await (await fresh()).setToken(GATEWAY, 'beside')
    // Another key: it cannot open what the other one sealed.
    const inPlace = await fresh({ open: async () => null })
    ;(await import('./paths')).tookPlace(true)
    expect(await inPlace.getToken(GATEWAY)).toBeNull()
    await inPlace.setToken(GATEWAY, 'in place')
    expect(await (await fresh()).getToken(GATEWAY)).toBe('beside')
  })
  it('after a Deny nobody is signed in, and the next start has the sign-in again', async () => {
    await (await fresh()).setToken(GATEWAY, 'secret')
    const tokens = await denied()
    expect(await tokens.getToken(GATEWAY)).toBeNull()
    expect(await (await fresh()).getToken(GATEWAY)).toBe('secret')
  })
  it('after a Deny a new sign-in is for this run, and brings no older one back', async () => {
    await (await fresh()).setToken(GATEWAY, 'older')
    const tokens = await denied()
    await tokens.setToken(GATEWAY, 'newer')
    expect(await tokens.getToken(GATEWAY)).toBe('newer')
    expect(await (await fresh()).getToken(GATEWAY)).toBeNull()
  })
  it('after a Deny a sign-out holds', async () => {
    await (await fresh()).setToken(GATEWAY, 'secret')
    await (await denied()).deleteToken(GATEWAY)
    expect(await (await fresh()).getToken(GATEWAY)).toBeNull()
  })
  it('keeps the plans sealed beside it, and says why it cannot', async () => {
    const { PlanToken } = await import('@shared/planToken')
    const token = PlanToken.of(`sk-ant-oat01-${'x'.repeat(40)}`)!
    await fresh()
    await (await import('./plans/keychain')).keychain().set('one', token)
    expect(readFileSync(join(folder(), 'plans.bin'), 'utf8')).not.toContain('sk-ant')
    await fresh()
    expect((await (await import('./plans/keychain')).keychain().get('one'))?.reveal()).toBe(token.reveal())
    await denied()
    const plans = (await import('./plans/keychain')).keychain()
    expect(await plans.get('one')).toBeUndefined()
    await expect(plans.set('one', token)).rejects.toThrow(/Always Allow/)
    expect([...touched]).toEqual([])
  })
})

const vault = () => join(home, '.config', 'xyz.nexus.desktop-electron', 'vault.json')

it('writes over no file that it could not read', async () => {
  Object.defineProperty(process, 'platform', { value: 'linux' })
  // A folder in its place: it is there, and reading it fails.
  mkdirSync(vault(), { recursive: true })
  const { getToken, setToken } = await import('./tokens')
  await expect(getToken(GATEWAY)).rejects.toThrow(/cannot be read/)
  await expect(setToken(GATEWAY, 'new')).rejects.toThrow(/cannot be read/)
  expect(statSync(vault()).isDirectory()).toBe(true)
})

it('keeps a damaged file beside, and changes the whole file at once', async () => {
  Object.defineProperty(process, 'platform', { value: 'linux' })
  mkdirSync(join(vault(), '..'), { recursive: true })
  writeFileSync(vault(), `{ "${GATEWAY}": "half`)
  const { setToken } = await import('./tokens')
  await setToken(GATEWAY, 'new')
  expect(readFileSync(`${vault()}.broken`, 'utf8')).toContain('half')
  const { ino } = statSync(vault())
  await setToken('https://other.example', 'more')
  expect(JSON.parse(readFileSync(vault(), 'utf8'))).toEqual({ [GATEWAY]: 'new', 'https://other.example': 'more' })
  // Another file took its place: the old one was never open for writing.
  expect(statSync(vault()).ino).not.toBe(ino)
  expect(statSync(vault()).mode & 0o777).toBe(0o600)
  expect(readdirSync(join(vault(), '..')).sort()).toEqual(['vault.json', 'vault.json.broken'])
})
