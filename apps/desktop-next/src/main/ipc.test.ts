import type { IpcMainInvokeEvent } from 'electron'
import { beforeEach, expect, it, vi } from 'vitest'
import type * as policyModule from './policy'
import type * as securityModule from './security'

const { routes, policy } = vi.hoisted(() => ({
  routes: new Map<string, (event: IpcMainInvokeEvent, params: unknown) => unknown>(),
  policy: vi.fn<() => Promise<{ localSaving: boolean }>>(),
}))

vi.mock('electron', () => ({
  app: { isPackaged: false, on: vi.fn(), getPath: () => '/nowhere' },
  BrowserWindow: class {},
  ipcMain: { handle: (method: string, handler: (event: IpcMainInvokeEvent, params: unknown) => unknown) => routes.set(method, handler) },
  powerMonitor: { on: vi.fn() },
  nativeTheme: { on: vi.fn() },
}))
vi.mock('./policy', async (original) => ({ ...await original<typeof policyModule>(), policy }))
vi.mock('./security', async (original) => ({ ...await original<typeof securityModule>(), surfaceOf: () => 'app' }))

beforeEach(async () => {
  vi.resetModules()
  policy.mockReset().mockResolvedValue({ localSaving: false })
  routes.clear()
  const { registerAppHandlers } = await import('./ipc')
  registerAppHandlers()
})

const invoke = async (method: string, params: unknown) => {
  const route = routes.get(method)
  if (!route) throw new Error(`Missing handler for ${method}`)
  const event = {} as IpcMainInvokeEvent
  return route(event, params)
}

it('shares the PDF store between concurrent first calls', async () => {
  const file = '/book.pdf'
  const reading = { page: 2 }
  const first = invoke('app.pdf.keepReading', { file, reading })
  const second = invoke('app.pdf.reading', { file })
  await Promise.all([first, second])
  expect(await invoke('app.pdf.reading', { file })).toEqual(reading)
  expect(policy).toHaveBeenCalledTimes(1)
})

it('retries opening the PDF store after a failure', async () => {
  policy.mockRejectedValueOnce(new Error('Policy unavailable'))
  await expect(invoke('app.pdf.reading', { file: '/book.pdf' })).rejects.toThrow('Policy unavailable')
  await expect(invoke('app.pdf.reading', { file: '/book.pdf' })).resolves.toBeNull()
  expect(policy).toHaveBeenCalledTimes(2)
})

it('registers app calls with Electron and leaves film calls unavailable', () => {
  const channels = [...routes.keys()]
  expect(channels).toContain('app.info')
  expect(channels.filter((channel) => channel.startsWith('app.film.'))).toEqual([])
})
