import { expect, it, vi } from 'vitest'
import { Globe } from 'lucide-react'

// A window opened with `?interface=default` wears none of the person's colors, layout or background, and deletes none.
// Nor a theme's layout or page.
vi.stubGlobal('location', { search: '?interface=default', href: 'app://nexus/index.html?interface=default#/' })
const apply = vi.hoisted(() => vi.fn())
vi.mock('./palette', () => ({ apply }))
vi.mock('@/features/backgrounds', () => ({ restoreBackground: () => {}, wearThemeBackground: () => {} }))

const { setPlatform } = await import('@/services/platform')
setPlatform({ os: 'linux', has: {} } as never)
const { commands, defineTool, part, setArrangement, tools } = await import('@/models/registry')
const { defaultInterface } = await import('@/models/interface')
const { useNotices } = await import('@/models/notices')
const { chosenPalette } = await import('./chosenPalette')
const { wearLayout } = await import('./themeLayout')
await import('./register')

const body = part(() => Promise.resolve(() => null))
defineTool({ id: 'changes', label: 'Changes', icon: Globe, order: 10, component: body })
defineTool({ id: 'files', label: 'Files', icon: Globe, order: 20, component: body })
const notices = () => useNotices.getState().map(({ title, action }) => [title, action?.label])

it('applies no layout, no colors, and says so', async () => {
  expect(defaultInterface).toBe(true)
  setArrangement({ hide: ['command:theme.dark'] })
  expect(commands.all().map(({ id }) => id)).toContain('theme.dark')
  chosenPalette.put('current', { version: 1, name: 'Dusk', light: { 'nx-bg': '#101010' } })
  await new Promise((resolve) => setTimeout(resolve, 10))
  expect(apply).not.toHaveBeenCalled()
  // What the person chose is still kept.
  expect(chosenPalette.getState().current?.name).toBe('Dusk')
  expect(notices()).toEqual([['Default interface', 'Reopen normally']])
})

it('wears no theme layout and offers no theme page', async () => {
  const theme = { version: 1 as const, name: 'Reading', dark: { 'nx-bg': '#000000', 'nx-fg': '#ffffff' }, layout: { focus: { tool: 'browser', url: 'https://example.org/' }, sidePane: { tabs: ['browser', 'changes', 'artifacts', 'agents', 'side-chat'] } } }
  chosenPalette.put('current', theme)
  await new Promise((resolve) => setTimeout(resolve, 50))
  wearLayout(theme)
  setArrangement({ hide: ['tool:changes'] })
  expect(tools.all().map(({ id }) => id)).toEqual(['changes', 'files'])
  expect(notices()).toEqual([['Default interface', 'Reopen normally']])
})
