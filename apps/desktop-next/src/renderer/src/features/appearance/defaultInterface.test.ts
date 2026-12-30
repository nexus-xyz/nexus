import { expect, it, vi } from 'vitest'

// A window opened with `?interface=default` wears none of the person's colors, layout or background, and deletes none.
vi.stubGlobal('location', { search: '?interface=default', href: 'app://nexus/index.html?interface=default#/' })
const apply = vi.hoisted(() => vi.fn())
vi.mock('./palette', () => ({ apply }))
vi.mock('@/features/backgrounds', () => ({ restoreBackground: () => {} }))

const { setPlatform } = await import('@/services/platform')
setPlatform({ os: 'linux', has: {} } as never)
const { commands, setArrangement } = await import('@/models/registry')
const { defaultInterface } = await import('@/models/interface')
const { useNotices } = await import('@/models/notices')
const { chosenPalette } = await import('./chosenPalette')
await import('./register')

it('applies no layout, no colors, and says so', async () => {
  expect(defaultInterface).toBe(true)
  setArrangement({ hide: ['command:theme.dark'] })
  expect(commands.all().map(({ id }) => id)).toContain('theme.dark')
  chosenPalette.put('current', { version: 1, name: 'Dusk', light: { 'nx-bg': '#101010' } })
  await new Promise((resolve) => setTimeout(resolve, 10))
  expect(apply).not.toHaveBeenCalled()
  // What the person chose is still kept.
  expect(chosenPalette.getState().current?.name).toBe('Dusk')
  expect(useNotices.getState().map(({ title, action }) => [title, action?.label])).toEqual([['Default interface', 'Reopen normally']])
})
