import { expect, it, vi } from 'vitest'
import { Globe } from 'lucide-react'

// A window that shows the default interface wears no theme layout, not even the person's own arrangement, and
// offers no theme page.
vi.mock('./palette', () => ({ apply: () => true }))
const { setDefaultInterface } = await import('@/models/defaultInterface')
setDefaultInterface(true)
const { defineTool, part, setArrangement, tools } = await import('@/models/registry')
const { useNotices } = await import('@/models/notices')
const { chosenPalette } = await import('./chosenPalette')
const { wearLayout } = await import('./themeLayout')
await import('./register')

const body = part(() => Promise.resolve(() => null))
defineTool({ id: 'changes', label: 'Changes', icon: Globe, order: 10, component: body })
defineTool({ id: 'files', label: 'Files', icon: Globe, order: 20, component: body })

it('wears no layout and offers no page in a default-interface window', async () => {
  const theme = { version: 1 as const, name: 'Research', dark: { 'nx-bg': '#000000', 'nx-fg': '#ffffff' }, layout: { focus: { tool: 'browser', url: 'https://example.org/' }, sidePane: { tabs: ['browser', 'changes', 'artifacts', 'agents', 'side-chat'] } } }
  chosenPalette.put('current', theme)
  await new Promise((resolve) => setTimeout(resolve, 50))
  wearLayout(theme)
  setArrangement({ hide: ['tool:changes'] })
  expect(tools.all().map(({ id }) => id)).toEqual(['changes', 'files'])
  expect(useNotices.getState()).toEqual([])
})
