import { expect, it, vi } from 'vitest'
const disk = new Map<string, string>()
const heard = new Map<string, (p: never) => void>()
const connected: (() => void)[] = []
vi.stubGlobal('window', { addEventListener() {} })
// Never idle: what waits for that is not tested here.
vi.stubGlobal('requestIdleCallback', () => 0)
vi.stubGlobal('document', { addEventListener() {}, hidden: true })
vi.stubGlobal('localStorage', { get length() { return disk.size }, key: (n: number) => [...disk.keys()][n] ?? null, getItem: (k: string) => disk.get(k) ?? null, setItem: (k: string, v: string) => void disk.set(k, v), removeItem: (k: string) => void disk.delete(k) })
const watches: Record<string, (item: never) => void> = {}
vi.mock('@/services/core', () => ({ onCloudRefused() {}, reconnectCore() {}, newKey: () => 'k', core: (server: string) => ({ watchProjects: () => ({ end() {} }), watchSessions: (_: unknown, on: never) => ((watches[server] = on), { end() {} }), watchAccount: () => ({ end() {} }), call: async (name: string) => {
      if (name !== 'getSession') return { projects: [] }
      throw Object.assign(new Error('no'), { code: says[server] })
    }, request: async (name: string) => {
      if (name === 'deleteSession' && says.delete) throw Object.assign(new Error('no'), { code: says.delete, error: { nexus: { reason: says.why } } })
      return {}
    }, statusChanges: () => () => {}, status: () => ({ kind: 'up' }) }) }))
const off = { value: false }
/** What a server answers about a session it is asked for. */
const says: Record<string, string> = {}
const auth = { status: 'signed-in', account: { gateway: 'https://gw', user: 'ana', org: 'acme', orgName: null, userName: null, email: null } }
vi.mock('@/services/platform', () => ({ call: async (m: string) => (m === 'host.state' ? { auth, local: { state: 'ready', error: null }, gateway: 'https://gw', cloudOff: off.value } : { localSaving: true }), on: (e: string, f: never) => heard.set(e, f), platform: () => ({ os: 'linux', has: { localEngine: true }, onConnected: (f: () => void) => connected.push(f) }) }))
vi.mock('./settings', () => ({ applySettings() {}, foldSidebar() {} }))
vi.mock('./glass', () => ({ applyGlass() {} }))
vi.mock('./desktop', () => ({ startDesktop() {} }))
vi.mock('./botAttention', () => ({ startBotAttention() {} }))
vi.mock('./web', () => ({ startWeb() {} }))
vi.mock('./navigation', () => ({ startNavigation() {}, useNavigation: { getState: () => ({ route: {} }), subscribe() {} } }))
vi.mock('./sessions/arrangement', () => ({ markSeen() {}, startArrangement() {} }))
vi.mock('./sessions/saved', () => ({ startSaved() {} }))
vi.mock('./sessions/sidebar', () => ({ sessionOf: () => undefined, startSidebar() {}, wakeSidebar() {} }))
const words = () => [...disk.values()].filter((v) => v.includes('an hour')).length
async function run(value: boolean) {
  vi.resetModules(); connected.length = 0; off.value = value
  const drafts = await import('./drafts'); const { flushKept } = await import('./kept'); const { startModels } = await import('./start')
  startModels(); connected.forEach((f) => f())
  await new Promise((d) => setTimeout(d, 50))
  return { drafts, flushKept }
}

/** An hour of words for a cloud session, then a start in which no list has that session. */
async function restart(cloudOff: boolean, cloud: string) {
  disk.clear()
  Object.assign(says, { local: 'session_not_found', cloud })
  const one = await run(false)
  one.drafts.keepDraft('cloud_session_1', 'an hour of words')
  one.flushKept()
  expect(words()).toBe(1)
  const two = await run(cloudOff)
  for (const server of ['local', 'cloud']) if (server === 'local' || !cloudOff) watches[server]!({ kind: 'push', push: { rows: [], reset: true, more: false } } as never)
  await new Promise((d) => setTimeout(d, 400))
  two.flushKept()
  return two.drafts.readDraft('cloud_session_1')
}

vi.setConfig({ testTimeout: 30_000 })
it('each window restores the default interface when main says so, whichever window asked', async () => {
  await run(false)
  expect(heard.get('app.restoreDefaultInterface')).toBe((await import('./interface')).restoreHere)
})
it('a start with the cloud switched off keeps the words for cloud sessions', async () => {
  expect(await restart(true, 'session_not_found')).toBe('an hour of words')
})
it('so does one where the cloud does not say that the session is gone', async () => {
  expect(await restart(false, 'internal')).toBe('an hour of words')
})
it('so does one where every server says that it has no such session, as each does for one it does not show now', async () => {
  expect(await restart(false, 'session_not_found')).toBe('an hour of words')
})

it('the words go when the person deletes the session, and stay when the server does not say that it did', async () => {
  await restart(false, 'session_not_found')
  watches.local!({ kind: 'push', push: { rows: [{ id: 'cloud_session_1', title: 'Bake', state: 'idle', where: { kind: 'local' }, createdAt: '2026-01-01T00:00:00Z' }] } } as never)
  await new Promise((d) => setTimeout(d, 100))
  const [{ deleteSession }, { readDraft }] = [await import('./sessions/actions'), await import('./drafts')]
  says.delete = 'session_not_found'
  expect([await deleteSession('cloud_session_1'), readDraft('cloud_session_1'), words()]).toEqual(['failed', 'an hour of words', 1])
  delete says.delete
  expect([await deleteSession('cloud_session_1'), readDraft('cloud_session_1'), words()]).toEqual(['deleted', '', 0])
  // The server asks first, and why it asks is kept: the words for each differ.
  says.delete = 'confirmation_required'
  for (const why of ['unpushed', 'uncommitted', 'unchecked']) {
    says.why = why
    expect(await deleteSession('cloud_session_1')).toEqual({ asked: why })
  }
  delete says.why
  expect(await deleteSession('cloud_session_1')).toEqual({ asked: 'asked' })
})
