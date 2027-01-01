import { beforeEach, expect, it, vi } from 'vitest'

// The Browser keeps the word of Nexus's gate (nexus-workbench/src/browser_routing/gate.rs): it reads and drives no
// page whose host has no yes. The tabs are stand-ins; dev/desktop/browser.ts does the same on real pages.

vi.mock('electron', () => ({ app: { isPackaged: true, on: vi.fn() } }))
vi.mock('../log', () => ({ log() {} }))
vi.mock('../notify', () => ({ tellOfAsk() {} }))
/** What the page script did, by what it was asked. */
let done: string[] = []
/** The words of the control under each click. */
let control = { text: 'Next', label: '', title: '', outer: '<button>Next</button>' }
vi.mock('./page', () => ({
  onPage: async (tab: { url: string }, call: string, ...rest: unknown[]) => {
    done.push([call, ...rest.slice(0, 1)].join(' '))
    if (call === 'control') return { ...control, page: { url: tab.url } }
    if (call === 'describe') return { type: 'text', name: 'q' }
    return call === 'read' ? { text: 'words', elements: [] } : 'ok'
  },
}))
const { Agent } = await import('./agent')
const { CHANGED, REPLY_FIELD, UNCHECKED, UNSAID } = await import('./rules')

interface FakeTab {
  id: number
  url: string
  used: boolean
  logs: unknown[]
  contents: object
}
/** Where an address leads. */
let leads: Record<string, string> = {}
beforeEach(() => void ((leads = {}), (done = []), (control = { text: 'Next', label: '', title: '', outer: '<button>Next</button>' })))

function setUp() {
  const tabs: FakeTab[] = []
  const browser = {
    session: 's',
    tabs,
    active: null as FakeTab | null,
    agent: { allowed: false, paused: false, doing: null, handOver: null },
    find: (id: unknown) => tabs.find((tab) => tab.id === id),
    newTab(url: string | null) {
      const contents = { setBackgroundThrottling() {}, isDestroyed: () => false, isLoadingMainFrame: () => false, getTitle: () => 'title', stop() {} }
      const tab = { id: tabs.length + 1, url: url ?? '', used: false, logs: [], contents }
      tabs.push(tab)
      return (browser.active = tab)
    },
    select: (tab: FakeTab) => void (browser.active = tab),
    wake: () => false,
    go: (tab: FakeTab, url: string) => void (tab.url = leads[url] ?? url),
    changed() {},
  }
  const agent = new Agent(browser as never, () => {}, () => {})
  const run = (tool: string, args: object = {}) => agent.run(tool, args, new AbortController().signal) as Promise<Record<string, unknown>>
  return { browser, tabs, run, agent }
}
const gate = (hosts: string[], purchase: unknown = null, all = false) => ({ _nexus: { all, hosts, purchase } })

it('does nothing that no gate checked', async () => {
  const { run, tabs } = setUp()
  await expect(run('browser_open', { url: 'https://docs.example/' })).rejects.toThrow(UNCHECKED)
  expect(tabs).toEqual([])
})

it('opens no page on a host without a yes, and opens it with one', async () => {
  const { run, tabs } = setUp()
  expect(await run('browser_open', { url: 'https://docs.example/', ...gate([]) })).toEqual({ [REPLY_FIELD]: 'site', url: 'https://docs.example/', done: false })
  expect(tabs).toEqual([])
  expect(await run('browser_open', { url: 'https://docs.example/', ...gate(['docs.example']) })).toMatchObject({ url: 'https://docs.example/', tab: 1 })
  expect(await run('browser_open', { url: 'https://bank.example/', ...gate([], null, true) })).toMatchObject({ url: 'https://bank.example/' })
})

it('tells nothing of a page that moved to a host without a yes, and reads it only after one', async () => {
  const { run } = setUp()
  leads = { 'https://docs.example/go': 'https://bank.example/account' }
  expect(await run('browser_open', { url: 'https://docs.example/go', ...gate(['docs.example']) })).toEqual({ [REPLY_FIELD]: 'site', url: 'https://bank.example/account', done: true, result: { tab: 1 } })
  const { tabs } = (await run('browser_tabs', gate(['docs.example']))) as { tabs: { url: string; title?: string; agentAllowed: boolean }[] }
  expect(tabs[0]).toMatchObject({ url: 'bank.example', agentAllowed: false })
  expect(tabs[0]).not.toHaveProperty('title')
  expect(await run('browser_read', gate(['docs.example']))).toMatchObject({ [REPLY_FIELD]: 'site', done: false })
  expect(done).toEqual([])
  expect(await run('browser_read', gate(['bank.example']))).toMatchObject({ text: 'words', tab: 1 })
})

it('refuses a click whose control says buy when the agent said nothing about a purchase', async () => {
  const { run, browser } = setUp()
  browser.newTab('https://shop.example/item')
  control = { text: 'Buy now', label: '', title: '', outer: '<button>Buy now</button>' }
  await expect(run('browser_click', { selector: '#b', ...gate(['shop.example'], 'unsaid') })).rejects.toThrow(UNSAID)
  expect(done).toEqual(['control #b'])
  expect(await run('browser_click', { selector: '#b', ...gate(['shop.example'], 'no') })).toMatchObject({ result: 'ok' })
  expect(done).toContain('click #b')
})

it('asks the gate to confirm a purchase, and clicks only the control the person said yes to', async () => {
  const { run, browser } = setUp()
  browser.newTab('https://shop.example/item')
  const asked = await run('browser_click', { selector: '#b', ...gate(['shop.example'], 'check') })
  expect(asked).toMatchObject({ [REPLY_FIELD]: 'purchase', url: 'https://shop.example/item' })
  expect(done).toEqual(['control #b'])
  control = { ...control, text: 'Pay $500' }
  await expect(run('browser_click', { selector: '#b', ...gate(['shop.example'], { confirmed: asked.control }) })).rejects.toThrow(CHANGED)
  control = { ...control, text: 'Next' }
  expect(await run('browser_click', { selector: '#b', ...gate(['shop.example'], { confirmed: asked.control }) })).toMatchObject({ result: 'ok' })
})

it('neither lists, reads, drives nor reuses a tab of the person alone, such as a sign-in', async () => {
  const { run, browser, tabs, agent } = setUp()
  const signIn = Object.assign(browser.newTab('https://github.com/login/oauth/authorize'), { person: true })
  const all = gate([], null, true)
  expect(await run('browser_tabs', all)).toEqual({ active: null, tabs: [] })
  await expect(run('browser_read', { ...all, tab: signIn.id })).rejects.toThrow(/no such tab/)
  // The active tab is the person's: the agent has none to act in, and opens its own.
  await expect(run('browser_read', all)).rejects.toThrow(/browser_open/)
  expect(await run('browser_open', { url: 'https://docs.example/', ...all })).toMatchObject({ tab: 2 })
  expect(signIn.url).toBe('https://github.com/login/oauth/authorize')
  expect(tabs).toHaveLength(2)
  expect(done).toEqual([])
  // Stopping the session leaves the sign-in loading.
  const stop = vi.fn()
  Object.assign(signIn.contents, { isLoadingMainFrame: () => true, stop })
  agent.revoke()
  expect(stop).not.toHaveBeenCalled()
})

it('keeps the tabs of the agent when the person takes over, and goes on after Resume', async () => {
  const { run, agent, browser } = setUp()
  await run('browser_open', { url: 'https://docs.example/', ...gate(['docs.example']) })
  // A call that waits at Pause ends at Take over, not at the next Resume.
  agent.say('pause')
  const held = run('browser_read', gate(['docs.example']))
  await new Promise((resolve) => setTimeout(resolve))
  agent.say('take-over')
  await expect(held).rejects.toThrow(/took over/)
  expect(browser.agent.paused).toBe(true)
  const read = run('browser_read', gate(['docs.example']))
  agent.say('resume')
  expect(await read).toMatchObject({ text: 'words' })
  expect(browser.tabs[0]!.used).toBe(true)
})
