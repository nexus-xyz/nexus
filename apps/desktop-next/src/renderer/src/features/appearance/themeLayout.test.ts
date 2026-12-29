import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Globe } from 'lucide-react'
import { defineMenuItem, defineSlot, defineTool, menuEntries, part, setArrangement, slotEntries, tools } from '@/models/registry'
import { useNotices } from '@/models/notices'
import type { Palette } from '@shared/rest/colours'
import { arrangementOf, askBeforeWearing, offerPage, wearLayout } from './themeLayout'
import { pageForm } from './themeRules'

// The page opens in the Browser of the open session, when there is one.
const here = vi.hoisted(() => ({ session: undefined as string | undefined, opens: true }))
vi.mock('@/models/sessions', async (actual) => ({ ...(await actual<object>()), sessionOf: () => here.session }))
vi.mock('@/models/pane', async (actual) => ({ ...(await actual<object>()), openTool: () => {} }))
vi.mock('@/features/browser', () => ({ openAddress: async () => here.opens }))
const { setPlatform } = await import('@/services/platform')
setPlatform({ os: 'linux', has: { desktop: true } } as never)

const body = part(() => Promise.resolve(() => null))
defineTool({ id: 'changes', label: 'Changes', icon: Globe, order: 10, component: body })
// Fixed: no layout hides or moves it, whatever it says.
defineTool({ id: 'files', label: 'Files', icon: Globe, order: 20, fixed: true, component: body })
defineTool({ id: 'browser', label: 'Browser', icon: Globe, order: 30, component: body })
defineTool({ id: 'artifacts', label: 'Artifacts', icon: Globe, order: 50, component: body })
defineTool({ id: 'agents', label: 'Agents', icon: Globe, order: 60, component: body })
defineSlot({ slot: 'session.header', id: 'terminal', component: () => null })
defineMenuItem({ id: 'session.terminal', menu: 'session', label: 'Open in terminal', run: () => {} })

const theme = (layout?: unknown, more: Partial<Palette> = {}): Palette => ({ version: 1, name: 'Reading', dark: { 'nx-bg': '#000000', 'nx-fg': '#ffffff' }, ...more, ...(layout === undefined ? {} : { layout }) })
/** Browser first; Files and the terminal left out. */
const focused = { sidePane: { tabs: ['browser', 'changes', 'artifacts', 'agents', 'side-chat'] } }
const shown = () => tools.all().map(({ id }) => id)

afterEach(() => {
  setArrangement(null)
  wearLayout(undefined)
})

describe("a theme's layout", () => {
  it('maps the tools and places it leaves out to the entries they hide, and keeps its order', () => {
    expect(arrangementOf({ tools: focused.sidePane.tabs, places: ['assistant', 'new-session', 'search', 'inbox', 'more'] })).toEqual({
      hide: ['tool:files', 'slot:terminal', 'menu:session.terminal', 'rail:artifacts'],
      order: ['tool:browser', 'tool:changes', 'tool:artifacts', 'tool:agents', 'rail:inbox'],
    })
    expect(arrangementOf({ tools: null, places: null })).toEqual({ hide: [], order: [] })
  })

  it('hides and reorders entries, never a fixed one', () => {
    wearLayout(theme(focused))
    expect(shown()).toEqual(['browser', 'files', 'changes', 'artifacts', 'agents'])
    expect(slotEntries.all().map(({ id }) => id)).not.toContain('terminal')
    expect(menuEntries.all().map(({ id }) => id)).not.toContain('session.terminal')
    // Hidden is not gone.
    expect(slotEntries.get('terminal')).toBeDefined()
  })

  it('gives back the person’s own arrangement when the theme goes', () => {
    setArrangement({ hide: ['tool:agents'] })
    wearLayout(theme(focused))
    expect(shown()).toEqual(['browser', 'files', 'changes', 'artifacts'])
    wearLayout(theme())
    expect(shown()).toEqual(['changes', 'files', 'browser', 'artifacts'])
    wearLayout(theme(focused))
    wearLayout(undefined)
    expect(shown()).toEqual(['changes', 'files', 'browser', 'artifacts'])
  })

  it('changes nothing when the rules refuse it', () => {
    // Artifacts may not be hidden.
    wearLayout(theme({ sidePane: { tabs: ['changes', 'files', 'browser', 'terminal', 'agents', 'side-chat'] } }))
    expect(shown()).toEqual(['changes', 'files', 'browser', 'artifacts', 'agents'])
  })
})

describe("a theme's page", () => {
  const withPage = (url: string, openOnStart?: boolean, more: Partial<Palette> = {}) => theme({ focus: { tool: 'browser', url, ...(openOnStart === undefined ? {} : { openOnStart }) } }, more)
  const notices = () => useNotices.getState().map(({ title, action, other }) => [title, action?.label, other?.label])
  const open = async () => {
    useNotices.getState().find(({ action }) => action?.label === 'Open')!.action!.run()
    await new Promise((resolve) => setTimeout(resolve, 0))
    useNotices.setState([], true)
  }
  beforeEach(() => {
    useNotices.setState([], true)
    here.session = undefined
    here.opens = true
  })

  it('asks nothing for a theme without one', () => {
    expect(askBeforeWearing(theme(focused))).toBeNull()
    offerPage(theme(focused))
    expect(notices()).toEqual([])
  })

  it('asks first when it is picked here, with the host and never the path, and keeps Apply only once the theme is saved', async () => {
    const picked = withPage('https://arxiv.org/list/cs.AI/recent')
    const ask = askBeforeWearing(picked)
    // Nothing opens the page by itself yet: the question says what Open does, with or without `openOnStart`.
    expect(ask?.question).toBe('This theme suggests arxiv.org. You can open it in the Browser.')
    expect(askBeforeWearing(withPage('https://arxiv.org/x', false))?.question).toBe('This theme suggests arxiv.org. You can open it in the Browser.')
    // The save failed: nothing is kept, and it asks again.
    expect(await ask!.apply(async () => false)).toBe(false)
    expect(askBeforeWearing(picked)).not.toBeNull()
    // While it saves, the theme arriving worn offers nothing; once it is saved, Apply is kept.
    await ask!.apply(async () => {
      offerPage(picked)
      return true
    })
    expect(notices()).toEqual([])
    expect(askBeforeWearing(picked)).toBeNull()
    offerPage(picked)
    expect(notices()).toEqual([])
  })

  it('asks about one form of the theme: the one picked and the one the server sends back are one version', async () => {
    // Picked from a file: a description, and colours as written.
    const picked = withPage('https://example.com/feed', undefined, { description: 'Papers', dark: { 'nx-bg': '#000000', 'nx-fg': '#FFFFFF' } })
    // Read back from the account: as the rules keep it.
    const back = pageForm(picked)
    expect(back).not.toBeNull()
    await askBeforeWearing(picked)!.apply(async () => true)
    offerPage(back)
    expect(notices()).toEqual([])
  })

  it('offers it when it arrives already worn, and again for a new version', async () => {
    here.session = 's1'
    offerPage(withPage('https://example.org/a'))
    expect(notices()).toEqual([['Reading suggests example.org.', 'Open', 'Not now']])
    await open()
    offerPage(withPage('https://example.org/a'))
    expect(notices()).toEqual([])
    offerPage(withPage('https://example.org/b'))
    expect(notices()).toEqual([['Reading suggests example.org.', 'Open', 'Not now']])
    // Gone with the theme.
    offerPage(undefined)
    expect(notices()).toEqual([])
  })

  it('keeps no answer when the page did not open', async () => {
    // The home screen: no session, no Browser.
    offerPage(withPage('https://example.net/home'))
    await open()
    offerPage(withPage('https://example.net/home'))
    expect(notices()).toHaveLength(1)
    // The Browser refused it.
    useNotices.setState([], true)
    here.session = 's1'
    here.opens = false
    offerPage(withPage('https://example.net/home'))
    await open()
    offerPage(withPage('https://example.net/home'))
    expect(notices()).toHaveLength(1)
  })

  it('shows only the latest theme’s notice after two quick changes', () => {
    offerPage(withPage('https://old.example/'))
    offerPage(theme(focused))
    expect(notices()).toEqual([])
    offerPage(withPage('https://old.example/'))
    offerPage(withPage('https://new.example/'))
    expect(notices()).toEqual([['Reading suggests new.example.', 'Open', 'Not now']])
  })

  it('remembers Not now for this version on this device; a new version, or a pick in Settings, asks again', () => {
    const one = withPage('https://later.example/a')
    offerPage(one)
    useNotices.getState()[0]!.other!.run()
    useNotices.setState([], true)
    offerPage(one)
    expect(notices()).toEqual([])
    // The same theme with a new page is a new version.
    offerPage(withPage('https://later.example/b'))
    expect(notices()).toEqual([['Reading suggests later.example.', 'Open', 'Not now']])
    // Picked by hand after Not now: asked again, as the rules say.
    expect(askBeforeWearing(one)).not.toBeNull()
  })

  it('answers nothing when the notice is only closed', () => {
    const one = withPage('https://closed.example/')
    offerPage(one)
    useNotices.setState([], true)
    offerPage(one)
    expect(notices()).toHaveLength(1)
  })

  it('offers nothing for a page that waits for the Browser', () => {
    offerPage(withPage('https://example.net/', false))
    expect(notices()).toEqual([])
  })
})
