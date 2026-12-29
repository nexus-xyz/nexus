import { beforeAll, expect, it, vi } from 'vitest'
import { commands, setArrangement } from '@/models/registry'
import { setPlatform } from '@/services/platform'
import { chosenPalette, nexusColours } from './chosenPalette'

const background = vi.hoisted(() => vi.fn())
vi.mock('@/features/backgrounds', () => ({ restoreBackground: background }))

beforeAll(async () => {
  setPlatform({ os: 'linux', has: {} } as never)
  await import('./register')
})

const shown = () => commands.all().map(({ id }) => id)
const theme = { version: 1 as const, name: 'Dusk', light: { 'nx-bg': '#101010' }, dark: { 'nx-bg': '#202020' } }

it('stays in the palette when a layout hides everything', () => {
  setArrangement({ hide: commands.every().map(({ id }) => `command:${id}`) })
  try {
    expect(commands.get('interface.restore')?.fixed).toBe(true)
    expect(shown()).toContain('interface.restore')
    expect(shown()).not.toContain('theme.dark')
  } finally {
    setArrangement(null)
  }
})

it('takes the layout, the colors and the background back to the default, and again changes nothing more', () => {
  setArrangement({ hide: ['command:theme.dark'] })
  chosenPalette.put('current', theme)
  const restore = commands.get('interface.restore')!
  for (const time of [1, 2]) {
    restore.run()
    expect(shown(), `time ${time}`).toContain('theme.dark')
    expect(chosenPalette.getState().current).toBeUndefined()
    // The account keeps its theme: only this device stops wearing it.
    expect(nexusColours.getState().on).toBe(true)
    expect(background).toHaveBeenCalledTimes(time)
  }
})
