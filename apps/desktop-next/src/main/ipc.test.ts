import { expect, test, vi } from 'vitest'
import { ipcMain } from 'electron'
import { registerAppHandlers } from './ipc'

vi.mock('electron', () => ({
  app: { isPackaged: false, on: vi.fn(), getPath: () => '/nowhere' },
  BrowserWindow: class {},
  ipcMain: { handle: vi.fn() },
  nativeTheme: { on: vi.fn() },
  powerMonitor: { on: vi.fn() },
}))

test('main registers app calls with Electron and leaves film calls unavailable', () => {
  registerAppHandlers()

  const channels = vi.mocked(ipcMain.handle).mock.calls.map(([channel]) => channel)
  expect(channels).toContain('app.info')
  expect(channels.filter((channel) => channel.startsWith('app.film.'))).toEqual([])
})
