import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'

// Restart to update with an agent at work, up to where the installer starts: what is left for the next start?

const home = mkdtempSync(join(tmpdir(), 'nexus-updates-'))
const left = join(home, 'restart.json')
const { platform } = process
const now = vi.hoisted(() => ({ keepAgents: false, answer: 0 }))

vi.mock('electron', async () => {
  const { EventEmitter } = await import('node:events')
  const app = Object.assign(new EventEmitter(), {
    isPackaged: false,
    getPath: () => home,
    getVersion: () => '0.1.0',
    quit: () => ['before-quit', 'will-quit'].forEach((step) => app.emit(step, { preventDefault: () => {} })),
  })
  return { app, autoUpdater: new EventEmitter(), dialog: { showMessageBox: () => Promise.resolve({ response: now.answer }) }, powerMonitor: { on: vi.fn() }, BrowserWindow: { getAllWindows: () => [] }, session: { fromPartition: () => ({ fetch: () => Promise.reject(new Error('offline')) }) } }
})
vi.mock('electron-updater', async () => {
  const { EventEmitter } = await import('node:events')
  const updater = Object.assign(new EventEmitter(), {
    setFeedURL: vi.fn(),
    addQuitHandler: vi.fn(),
    quitAndInstall: vi.fn(),
    checkForUpdates: () => {
      updater.emit('update-downloaded', { version: '0.2.0', files: [], downloadedFile: 'new' })
      return Promise.resolve(null)
    },
  })
  return { default: { autoUpdater: updater } }
})
vi.mock('./host', () => ({ stopHost: vi.fn() }))
vi.mock('./log', () => ({ log: vi.fn() }))
vi.mock('./security', () => ({ surfaceFor: vi.fn(), openOutside: vi.fn() }))
vi.mock('./signature', () => ({ notSigned: () => Promise.resolve(null), keyOf: () => true }))
vi.mock('./prefs', () => ({ onPrefs: vi.fn(), prefs: () => ({ keepAgents: now.keepAgents, updates: { automatic: false, channel: 'beta' } }) }))
vi.mock('./news', () => ({ countAtWork: () => Promise.resolve({ count: 1, sure: true }), localAtWork: () => [{ id: 's', title: 'Fix it', project: 'web' }], stopAgents: () => Promise.resolve() }))
vi.mock('./windows', () => ({ frontWindow: () => null, hideWindow: vi.fn(), holdMessages: () => Promise.resolve(), letWindowsClose: vi.fn(), savePages: () => Promise.resolve(0), unsavedNow: () => ({ count: 0, kept: 0 }), unsavedQuestion: vi.fn() }))

beforeEach(() => {
  rmSync(left, { force: true })
  vi.resetModules()
  vi.stubEnv('NEXUS_ELECTRON_UPDATE_URL', 'http://127.0.0.1:9')
  vi.stubEnv('APPIMAGE', '/nowhere')
  Object.defineProperty(process, 'platform', { value: 'linux' })
})
afterAll(() => {
  Object.defineProperty(process, 'platform', { value: platform })
  vi.unstubAllEnvs()
  rmSync(home, { recursive: true, force: true })
})

/** `answer`: which button of the question is pressed. */
async function restart(keepAgents: boolean, answer: number) {
  Object.assign(now, { keepAgents, answer })
  const updates = await import('./updates')
  ;(await import('./quit')).startQuit()
  updates.startUpdates(() => {})
  await updates.checkForUpdates()
  await vi.waitFor(() => expect(updates.updateState().phase).toBe('ready'))
  await updates.restartToUpdate()
  const { default: all } = await import('electron-updater')
  expect(all.autoUpdater.quitAndInstall).toHaveBeenCalled()
  return existsSync(left) ? (JSON.parse(readFileSync(left, 'utf8')) as unknown) : null
}

it('leaves no agent to continue that goes on through the update', async () => {
  expect(await restart(true, 1)).toBeNull()
})
it('leaves none that the person let finish', async () => {
  expect(await restart(false, 0)).toBeNull()
})
it('leaves the ones that the person stopped', async () => {
  expect(await restart(false, 1)).toEqual({ version: '0.1.0', sessions: [{ id: 's', title: 'Fix it', project: 'web' }] })
})
