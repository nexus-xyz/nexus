import type { BrowserWindow } from 'electron'
import { expect, it, vi } from 'vitest'
import { runPark } from './park'

const fake = vi.hoisted(() => ({
  metrics: vi.fn(),
  view: vi.fn(),
  sleep: vi.fn(),
}))
vi.mock('electron', () => ({
  app: { getAppMetrics: fake.metrics }, WebContentsView: fake.view,
  nativeImage: { createFromBuffer: () => ({ isEmpty: () => false, toPNG: () => Buffer.from('image'), toBitmap: () => Buffer.of(1, 2, 3, 4) }) },
}))
vi.mock('node:child_process', () => ({ execFileSync: () => 'Footprint: 10 MB' }))
vi.mock('node:timers/promises', () => ({ setTimeout: fake.sleep }))

it.each(['iframe', 'view'] as const)('parks and restores the %s at the saved offset', async host => {
  const spot = { page: 30, down: 0.125 }
  const pane = { x: 0, y: 0, width: 728, height: 900 }
  const processes = [{ type: 'Tab', pid: 1 }, { type: 'GPU', pid: 2 }]
  fake.metrics.mockReturnValue(processes).mockReturnValueOnce(processes).mockReturnValueOnce([...processes, { type: 'Tab', pid: 3 }])
  fake.sleep.mockClear()
  const urls: URL[] = []
  const close = vi.fn()
  const snapshot = vi.fn()
  const frame = {
    osProcessId: 3,
    executeJavaScript: async (code: string) => code === 'snapshot()' ? snapshot() : spot,
  }
  const sendCommand = vi.fn(async () => ({ data: 'aW1hZ2U=' }))
  const devtools = { isAttached: () => true, sendCommand }
  fake.view.mockImplementation(function () {
    return {
      setBounds: vi.fn(), setVisible: vi.fn(),
      webContents: {
        mainFrame: frame, loadURL: (url: string) => urls.push(new URL(url)),
        close, isDestroyed: () => false, debugger: devtools,
      },
    }
  })
  const win = {
    loadURL: vi.fn(), once: vi.fn(), isDestroyed: () => false,
    contentView: { addChildView: vi.fn(), removeChildView: vi.fn() },
    webContents: {
      mainFrame: { frames: [frame] }, getOSProcessId: () => 1, debugger: devtools,
      executeJavaScript: async (code: string) => {
        const src = /frame.src = "([^"]+)"/.exec(code)
        if (src) urls.push(new URL(src[1]!))
        if (code.includes('pointerenter')) return 20
        if (code.includes('resolve(performance.now())')) return 120
        return 2
      },
    },
  }
  const result = await runPark(win as unknown as BrowserWindow, 'http://127.0.0.1:1234/run/', { kind: 'park', path: 'test', host }, pane)
  expect(urls).toHaveLength(2)
  expect(urls[0]!.hostname).toBe(host === 'iframe' ? 'localhost' : '127.0.0.1')
  expect(JSON.parse(urls[1]!.searchParams.get('job')!).resume).toEqual(spot)
  expect(fake.sleep).toHaveBeenLastCalledWith(8000)
  expect(close).toHaveBeenCalledTimes(host === 'view' ? 2 : 0)
  expect(snapshot).toHaveBeenCalledTimes(host === 'iframe' ? 1 : 0)
  expect(sendCommand).toHaveBeenCalledWith('Page.captureScreenshot', { format: 'png', clip: { ...pane, scale: 1 } })
  expect(result).toMatchObject({ liveMB: 10, parkedMB: 0, wakeMs: 100, changed: 0, go: true })
})
