import type { BrowserWindow } from 'electron'
import { expect, it, vi } from 'vitest'
import { runPark } from './park'

const fake = vi.hoisted(() => ({ metrics: vi.fn() }))
vi.mock('electron', () => ({ app: { getAppMetrics: fake.metrics } }))
vi.mock('node:child_process', () => ({ execFileSync: () => 'Footprint: 10 MB' }))
vi.mock('node:timers/promises', () => ({ setTimeout: async () => {} }))

it('parks, waits for the process to end, and comes back at the saved offset', async () => {
  const spot = { page: 30, down: 0.125 }
  const rest = [{ type: 'Tab', pid: 1 }, { type: 'GPU', pid: 2 }]
  const live = [...rest, { type: 'Tab', pid: 3 }]
  // Blank, live, two looks at a process that is still there, and then none.
  fake.metrics.mockReturnValue(rest).mockReturnValueOnce(rest).mockReturnValueOnce(live).mockReturnValueOnce(live).mockReturnValueOnce(live)
  const urls: URL[] = []
  const snapshot = vi.fn()
  const frame = { osProcessId: 3, executeJavaScript: async (code: string) => (code === 'snapshot()' ? snapshot() : spot) }
  const win = {
    loadURL: vi.fn(),
    webContents: {
      mainFrame: { frames: [frame] },
      getOSProcessId: () => 1,
      executeJavaScript: async (code: string) => {
        const src = /frame.src = "([^"]+)"/.exec(code)
        if (src) urls.push(new URL(src[1]!))
        if (code.includes('No views to compare')) return 0
        if (code.includes('pointerenter')) return 20
        return code.includes('resolve(performance.now())') ? 120 : 2
      },
    },
  }
  const result = await runPark(win as unknown as BrowserWindow, 'http://127.0.0.1:1234/run/', { kind: 'park', path: 'test' })
  expect(urls.map(({ hostname }) => hostname)).toEqual(['localhost', 'localhost'])
  expect(JSON.parse(urls[1]!.searchParams.get('job')!).resume).toEqual(spot)
  expect(snapshot).toHaveBeenCalledTimes(2)
  expect(result).toMatchObject({ liveMB: 10, parkedMB: 0, wakeMs: 100, changed: 0, exited: true, go: true })
})
