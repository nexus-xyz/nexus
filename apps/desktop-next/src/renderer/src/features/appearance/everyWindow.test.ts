import { expect, it, vi } from 'vitest'

// Restore from one window's Settings row reaches every open window: main pushes `app.restoreDefaultInterface` to each
// (src/main/ipc.ts), and each window, as models/start.ts does, runs `restoreHere` on it.
vi.mock('@/features/backgrounds', () => ({ restoreBackground: () => {}, wearThemeBackground: () => {} }))

/** Main: the listeners of `app.restoreDefaultInterface` of each open window. */
const windows: (() => void)[][] = []

/** A window: its own modules, as a page of its own has. */
async function open() {
  vi.resetModules()
  const heard: (() => void)[] = []
  windows.push(heard)
  const { setPlatform, on } = await import('@/services/platform')
  setPlatform({
    os: 'linux',
    has: {},
    call: async (method: string) => {
      if (method === 'app.restoreDefaultInterface') for (const listeners of windows) for (const listener of listeners) listener()
    },
    on: (event: string, listener: () => void) => {
      if (event === 'app.restoreDefaultInterface') heard.push(listener)
      return () => {}
    },
  } as never)
  const { commands, setArrangement } = await import('@/models/registry')
  const { onRestore, restoreDefaultInterface, restoreHere } = await import('@/models/interface')
  await import('./register')
  on('app.restoreDefaultInterface', restoreHere)
  const kept = { colours: true }
  onRestore(() => (kept.colours = false))
  const shown = () => commands.all().map(({ id }) => id)
  return { commands, setArrangement, restoreDefaultInterface, shown, kept }
}

it('Restore in Settings puts back the layout, and what features keep, in a second window too', async () => {
  const first = await open()
  const second = await open()
  for (const window of [first, second]) {
    window.setArrangement({ hide: ['command:theme.dark'] })
    expect(window.shown()).not.toContain('theme.dark')
  }
  // What the Settings row's Restore button calls (Appearance.tsx), in the first window only.
  first.restoreDefaultInterface()
  await Promise.resolve()
  for (const [name, window] of Object.entries({ first, second })) {
    expect(window.shown(), name).toContain('theme.dark')
    expect(window.kept.colours, name).toBe(false)
  }
})

it('the palette command takes the same way', async () => {
  windows.length = 0
  const first = await open()
  const second = await open()
  second.setArrangement({ hide: ['command:theme.dark'] })
  first.commands.get('interface.restore')!.run()
  await Promise.resolve()
  expect(second.shown()).toContain('theme.dark')
  expect(second.kept.colours).toBe(false)
})
