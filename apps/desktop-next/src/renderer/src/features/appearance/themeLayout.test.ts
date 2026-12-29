import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { Globe } from 'lucide-react'
import { defineMenuItem, defineSlot, defineTool, menuEntries, part, setArrangement, slotEntries, tools } from '@/models/registry'
import { useNotices } from '@/models/notices'
import type { Palette } from '@shared/rest/colours'
import { arrangementOf, askBeforeWearing, offerPage, wearLayout, wornForm } from './themeLayout'

const body = part(() => Promise.resolve(() => null))
defineTool({ id: 'changes', label: 'Changes', icon: Globe, order: 10, component: body })
// Fixed: no layout hides or moves it, whatever it says.
defineTool({ id: 'files', label: 'Files', icon: Globe, order: 20, fixed: true, component: body })
defineTool({ id: 'browser', label: 'Browser', icon: Globe, order: 30, component: body })
defineTool({ id: 'artifacts', label: 'Artifacts', icon: Globe, order: 50, component: body })
defineTool({ id: 'agents', label: 'Agents', icon: Globe, order: 60, component: body })
defineSlot({ slot: 'session.header', id: 'terminal', component: () => null })
defineMenuItem({ id: 'session.terminal', menu: 'session', label: 'Open in terminal', run: () => {} })

const theme = (layout?: unknown): Palette => ({ version: 1, name: 'Research', dark: { 'nx-bg': '#000000' }, ...(layout === undefined ? {} : { layout }) })
/** Browser first; Files and the terminal left out. */
const focused = { sidePane: { tabs: ['browser', 'changes', 'artifacts', 'agents', 'side-chat'] } }
const shown = () => tools.all().map(({ id }) => id)

afterEach(async () => {
  setArrangement(null)
  await wearLayout(undefined)
})

describe("a theme's layout", () => {
  it('maps the tools and places it leaves out to the entries they hide, and keeps its order', () => {
    expect(arrangementOf({ tools: focused.sidePane.tabs, places: ['assistant', 'new-session', 'search', 'inbox', 'more'] })).toEqual({
      hide: ['tool:files', 'slot:terminal', 'menu:session.terminal', 'rail:artifacts'],
      order: ['tool:browser', 'tool:changes', 'tool:artifacts', 'tool:agents', 'rail:inbox'],
    })
    expect(arrangementOf({ tools: null, places: null })).toEqual({ hide: [], order: [] })
  })

  it('hides and reorders entries, never a fixed one', async () => {
    await wearLayout(theme(focused))
    expect(shown()).toEqual(['browser', 'files', 'changes', 'artifacts', 'agents'])
    expect(slotEntries.all().map(({ id }) => id)).not.toContain('terminal')
    expect(menuEntries.all().map(({ id }) => id)).not.toContain('session.terminal')
    // Hidden is not gone.
    expect(slotEntries.get('terminal')).toBeDefined()
  })

  it('gives back the person’s own arrangement when the theme goes', async () => {
    setArrangement({ hide: ['tool:agents'] })
    await wearLayout(theme(focused))
    expect(shown()).toEqual(['browser', 'files', 'changes', 'artifacts'])
    await wearLayout(theme())
    expect(shown()).toEqual(['changes', 'files', 'browser', 'artifacts'])
    await wearLayout(theme(focused))
    await wearLayout(undefined)
    expect(shown()).toEqual(['changes', 'files', 'browser', 'artifacts'])
  })

  it('changes nothing when the rules refuse it', async () => {
    // Artifacts may not be hidden.
    await wearLayout(theme({ sidePane: { tabs: ['changes', 'files', 'browser', 'terminal', 'agents', 'side-chat'] } }))
    expect(shown()).toEqual(['changes', 'files', 'browser', 'artifacts', 'agents'])
  })
})

describe("a theme's page", () => {
  const withPage = (url: string, openOnStart?: boolean) => wornForm(theme({ focus: { tool: 'browser', url, ...(openOnStart === undefined ? {} : { openOnStart }) } }))
  const notices = () => useNotices.getState().map(({ title, action }) => [title, action?.label])
  beforeEach(() => useNotices.setState([], true))

  it('asks nothing for a theme without one', async () => {
    expect(await askBeforeWearing(theme(focused))).toBeNull()
    await offerPage(wornForm(theme(focused)))
    expect(notices()).toEqual([])
  })

  it('asks first when it is picked here, with the host and never the path', async () => {
    const picked = withPage('https://arxiv.org/list/cs.AI/recent')
    const ask = await askBeforeWearing(picked)
    expect(ask?.question).toBe('This theme opens arxiv.org when Nexus starts.')
    expect((await askBeforeWearing(withPage('https://arxiv.org/x', false)))?.question).toBe('This theme opens arxiv.org in the Browser.')
    ask!.agree()
    // Agreed: no more question, and no notice once it is worn.
    expect(await askBeforeWearing(picked)).toBeNull()
    await offerPage(picked)
    expect(notices()).toEqual([])
  })

  it('offers it when it arrives already worn, and again for a new version', async () => {
    await offerPage(withPage('https://example.org/a'))
    expect(notices()).toEqual([['Research wants to open example.org.', 'Open']])
    useNotices.getState()[0]!.action!.run()
    useNotices.setState([], true)
    await offerPage(withPage('https://example.org/a'))
    expect(notices()).toEqual([])
    await offerPage(withPage('https://example.org/b'))
    expect(notices()).toEqual([['Research wants to open example.org.', 'Open']])
    // Gone with the theme.
    await offerPage(undefined)
    expect(notices()).toEqual([])
  })

  it('offers nothing for a page that waits for the Browser', async () => {
    await offerPage(withPage('https://example.net/', false))
    expect(notices()).toEqual([])
  })
})
