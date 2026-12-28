import { beforeEach, expect, it, vi } from 'vitest'

// One yes is for one site. The tabs are stand-ins; dev/desktop/browser.ts does the same on real pages.

vi.mock('electron', () => ({ app: { isPackaged: true, on: vi.fn() } }))
vi.mock('../log', () => ({ log() {} }))
vi.mock('../notify', () => ({ tellOfAsk() {} }))
vi.mock('./page', () => ({ onPage: async () => ({ text: 'words', elements: [] }) }))
const { Agent } = await import('./agent')
const { yesSite } = await import('./rules')

interface FakeTab {
  id: number
  url: string
  yes: Set<string>
  logs: unknown[]
  contents: object
}
/** Where an address leads. */
let leads: Record<string, string> = {}
let asked: string[] = []
let answers: string[] = []
beforeEach(() => void ((leads = {}), (asked = []), (answers = [])))

function setUp() {
  const tabs: FakeTab[] = []
  const yes = new Set<string>()
  let last = ''
  const browser = {
    session: 's',
    tabs,
    yes,
    active: null as FakeTab | null,
    agent: { allowed: false, paused: false, doing: null, ask: null as { id: string; site: string } | null, handOver: null },
    covers: (tab: FakeTab) => yesSite(tab.url) !== '' && (yes.has(yesSite(tab.url)) || tab.yes.has(yesSite(tab.url))),
    find: (id: unknown) => tabs.find((tab) => tab.id === id),
    newTab(url: string | null) {
      const contents = { setBackgroundThrottling() {}, isDestroyed: () => false, isLoadingMainFrame: () => false, getTitle: () => 'title' }
      const tab = { id: tabs.length + 1, url: url ?? '', yes: new Set<string>(), logs: [], contents }
      tabs.push(tab)
      return (browser.active = tab)
    },
    select: (tab: FakeTab) => void (browser.active = tab),
    wake: () => false,
    go: (tab: FakeTab, url: string) => void (tab.url = leads[url] ?? url),
    changed() {
      const { ask } = browser.agent
      if (!ask || ask.id === last) return
      last = ask.id
      asked.push(ask.site)
      queueMicrotask(() => agent.say((answers.shift() ?? 'allow-tab') as 'deny', ask.id))
    },
  }
  const agent = new Agent(browser as never, () => {}, () => {})
  const run = (tool: string, args: object = {}) => agent.run(tool, args, new AbortController().signal) as Promise<Record<string, unknown>>
  return { browser, tabs, run, agent }
}

it('asks again for another site, in the same tab and in a new one', async () => {
  const { run, tabs } = setUp()
  await run('browser_open', { url: 'https://docs.example/' })
  await run('browser_open', { url: 'https://www.docs.example/more' })
  await run('browser_new_tab', { url: 'https://docs.example/' })
  expect(asked).toEqual(['docs.example'])
  await run('browser_open', { url: 'https://mail.example/' })
  answers = ['deny']
  await expect(run('browser_new_tab', { url: 'https://bank.example/' })).rejects.toThrow(/declined/)
  expect(asked).toEqual(['docs.example', 'mail.example', 'bank.example'])
  expect(tabs.map(({ url }) => url)).toEqual(['https://www.docs.example/more', 'https://mail.example/'])
})

it('asks after a redirect, before it tells what is there', async () => {
  const { run } = setUp()
  leads = { 'https://docs.example/go': 'https://bank.example/account' }
  answers = ['allow-session', 'deny']
  await expect(run('browser_open', { url: 'https://docs.example/go' })).rejects.toThrow(/declined/)
  expect(asked).toEqual(['docs.example', 'bank.example'])
  const { tabs } = (await run('browser_tabs')) as { tabs: { url?: string }[] }
  expect(tabs[0]).not.toHaveProperty('url')
  answers = ['deny']
  await expect(run('browser_read')).rejects.toThrow(/declined/)
})

it('counts for the site that was asked for, when the page moves on while the person thinks', async () => {
  const { run, browser } = setUp()
  const tab = browser.newTab('https://docs.example/')
  const { changed } = browser
  browser.changed = () => {
    if (browser.agent.ask?.site === 'docs.example') tab.url = 'https://bank.example/'
    changed()
  }
  answers = ['allow-tab', 'deny']
  await expect(run('browser_read')).rejects.toThrow(/declined/)
  expect(asked).toEqual(['docs.example', 'bank.example'])
})

it('for the session, covers every tab on that site and no other site', async () => {
  const { run, browser } = setUp()
  answers = ['allow-session']
  await run('browser_open', { url: 'https://docs.example/' })
  const other = browser.newTab('https://docs.example/other')
  await run('browser_read', { tab: other.id })
  expect(asked).toEqual(['docs.example'])
  const bank = browser.newTab('https://bank.example/')
  await run('browser_read', { tab: bank.id })
  expect(asked).toEqual(['docs.example', 'bank.example'])
})
