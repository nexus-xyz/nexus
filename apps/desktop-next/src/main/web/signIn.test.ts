import { EventEmitter } from 'node:events'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { Loopback } from './partition'

// A sign-in of a cloud machine's command: its page opens in a tab of the person, and the callback to the cloud machine
// is caught in that tab and never loaded. The tabs and the websites' store are stand-ins.

vi.mock('../log', () => ({ log() {} }))
vi.mock('../security', () => ({
  webUrl: (text: unknown) => (typeof text === 'string' && URL.canParse(text) && /^https?:$/.test(new URL(text).protocol) ? new URL(text).href : null),
}))
/** The one listener of the websites' store, while a sign-in waits. */
let hooked: Loopback | null = null
vi.mock('./partition', () => ({ onLoopback: (listener: Loopback | null) => void (hooked = listener) }))
const { CLOSED, MOST_BODY, endSignIn, isCallback, openSignIn } = await import('./signIn')

class FakeContents extends EventEmitter {
  destroyed = false
  constructor(readonly id: number) {
    super()
  }
  isDestroyed = () => this.destroyed
  destroy() {
    this.destroyed = true
    this.emit('destroyed')
  }
}
interface FakeTab {
  id: string
  url: string
  person: boolean
  contents: FakeContents
}
let ids = 0
function setUp() {
  const tabs: FakeTab[] = []
  const browser = {
    tabs,
    newTab: () => {
      const tab = { id: `t${++ids}`, url: '', person: false, contents: new FakeContents(ids) }
      tabs.push(tab)
      return tab
    },
    go: (tab: FakeTab, url: string) => void (tab.url = url),
  }
  const replies: unknown[] = []
  const shown = vi.fn()
  const open = (id: string, args: unknown) => openSignIn(id, browser as never, args, (reply) => replies.push(reply), shown)
  return { browser, tabs, replies, shown, open }
}
/** What the listener answers for a request of the tab with `contents`. */
function request(contents: number, url: string, more: Partial<Electron.OnBeforeRequestListenerDetails> = {}) {
  const answer = vi.fn()
  hooked?.({ id: 1, url, method: 'GET', webContentsId: contents, resourceType: 'mainFrame', referrer: '', timestamp: 0, ...more } as Electron.OnBeforeRequestListenerDetails, answer)
  return answer.mock.calls[0]?.[0] as Electron.CallbackResponse | undefined
}
const callback = { port: 8123, path: '/callback' }

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  for (const id of ['a', 'b', 'c']) endSignIn(id)
  vi.useRealTimers()
})

it('matches the callback on each name of this computer, its port, and its path or under it', () => {
  for (const url of ['http://localhost:8123/callback?code=x', 'http://127.0.0.1:8123/callback', 'http://[::1]:8123/callback/done', 'http://LOCALHOST:8123/callback']) expect(isCallback(url, callback), url).toBe(true)
  for (const url of ['http://localhost:8124/callback', 'https://localhost:8123/callback', 'http://localhost:8123/callbackx', 'http://localhost:8123/', 'http://example.com:8123/callback', 'http://127.0.0.2:8123/callback', 'not a url'])
    expect(isCallback(url, callback), url).toBe(false)
  expect(isCallback('http://localhost/x', { port: 80, path: '/' })).toBe(true)
})

it('without a callback: opens a tab of the person, shows the Browser, and answers at once', () => {
  const { tabs, replies, shown, open } = setUp()
  open('a', { url: 'https://github.com/login/device', site: 'github.com' })
  expect(tabs).toEqual([expect.objectContaining({ url: 'https://github.com/login/device', person: true })])
  expect(shown).toHaveBeenCalledOnce()
  expect(replies).toEqual([{ answer: {} }])
  expect(hooked).toBeNull()
})

it('refuses an address that is not a website, or that is on the cloud machine, and a bad callback', () => {
  const { tabs, replies, open } = setUp()
  open('a', { url: 'file:///etc/passwd' })
  open('b', { url: 'http://localhost:3000/' })
  open('c', { url: 'https://example.com/', callback: { port: 0, path: '/cb' } })
  expect(tabs).toEqual([])
  expect(replies).toHaveLength(3)
  for (const reply of replies) expect(reply).toEqual({ error: expect.any(String) })
})

it('catches the callback of its own tab only, stops it, and answers with it', () => {
  const { tabs, replies, open, browser } = setUp()
  open('a', { url: 'https://github.com/login/oauth/authorize?state=s', callback })
  const other = browser.newTab()
  const [tab] = tabs
  expect(replies).toEqual([])
  // Another tab, another port or path: not a sign-in's business.
  expect(request(other.contents.id, 'http://localhost:8123/callback?code=no')).toEqual({})
  expect(request(tab!.contents.id, 'http://localhost:9999/callback?code=no')).toEqual({})
  expect(replies).toEqual([])
  expect(request(tab!.contents.id, 'http://127.0.0.1:8123/callback?code=yes')).toEqual({ cancel: true })
  expect(replies).toEqual([{ answer: { caught: { method: 'GET', url: 'http://127.0.0.1:8123/callback?code=yes' } } }])
  // It is over: the listener is gone, and the tab says where the sign-in went once the stopped request failed there.
  expect(hooked).toBeNull()
  tab!.contents.emit('did-fail-load', {}, -20, 'blocked', 'http://127.0.0.1:8123/callback?code=yes', true)
  vi.runAllTimers()
  expect(tab!.url).toMatch(/^data:text\/html/)
  expect(decodeURIComponent(tab!.url)).toContain('cloud machine')
})

it('gives the form that a page posts as text, and refuses one that is too large', () => {
  const { tabs, replies, open } = setUp()
  open('a', { url: 'https://id.example/authorize', callback })
  open('b', { url: 'https://id.example/authorize', callback })
  const [first, second] = tabs
  const form = Buffer.from('code=abc&state=xyz')
  request(first!.contents.id, 'http://localhost:8123/callback', { method: 'POST', uploadData: [{ bytes: form.subarray(0, 5) }, { bytes: form.subarray(5) }] as Electron.UploadData[] })
  expect(replies[0]).toEqual({ answer: { caught: { method: 'POST', url: 'http://localhost:8123/callback', body: 'code=abc&state=xyz' } } })
  request(second!.contents.id, 'http://localhost:8123/callback', { method: 'POST', uploadData: [{ bytes: Buffer.alloc(MOST_BODY + 1) }] as Electron.UploadData[] })
  expect(replies[1]).toEqual({ error: expect.stringContaining('KiB') })
})

it('answers with an error when the person closes the tab first', () => {
  const { tabs, replies, open } = setUp()
  open('a', { url: 'https://id.example/authorize', callback })
  tabs[0]!.contents.destroy()
  expect(replies).toEqual([{ error: CLOSED }])
  expect(hooked).toBeNull()
})

it('when the host stops waiting: forgets the request, leaves the tab, and answers nothing', () => {
  const { tabs, replies, open } = setUp()
  open('a', { url: 'https://id.example/authorize', callback })
  endSignIn('a')
  expect(hooked).toBeNull()
  tabs[0]!.contents.destroy()
  expect(tabs).toHaveLength(1)
  expect(replies).toEqual([])
})

it('opens one tab for a request that comes again after a reconnect', () => {
  const { tabs, open } = setUp()
  open('a', { url: 'https://id.example/authorize', callback })
  open('a', { url: 'https://id.example/authorize', callback })
  expect(tabs).toHaveLength(1)
})
