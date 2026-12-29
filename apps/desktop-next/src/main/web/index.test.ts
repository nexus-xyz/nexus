import type { News } from '@shared/news'
import { beforeEach, expect, it, vi } from 'vitest'

// The Browsers of the sessions, with stand-ins for the windows and the pages. dev/desktop/life.ts does it in the real app.

const win = { isDestroyed: () => false, once() {}, webContents: { on() {} } }
const sent: { channel: string; state: { session: string; tabs: unknown[] } }[] = []
/** Each Browser made, and the pages it opened. */
const made: { session: string; who: string; tabs: string[] }[] = []
/** Who is signed in (`person()`), and what main hears of the sessions. */
const now = vi.hoisted(() => ({ person: 'the person before', hear: (_news: News) => {} }))
vi.mock('electron', () => ({ app: { on() {} }, BrowserWindow: { fromWebContents: () => win } }))
vi.mock('../host', () => ({ tell() {} }))
vi.mock('../log', () => ({ log() {} }))
vi.mock('../news', () => ({ onNews: (hear: (news: News) => void) => void (now.hear = hear), person: () => now.person }))
vi.mock('../windows', () => ({ ask() {}, pageWindow() {}, send: (_win: unknown, channel: string, state: never) => sent.push({ channel, state }) }))
vi.mock('./partition', () => ({ startWebsites() {}, onDownload() {}, clearWebsites() {} }))
vi.mock('./pill', () => ({ startPill() {}, redrawPill() {} }))
// The pages the person before kept for the session.
vi.mock('./saved', () => ({ savedPages: () => ({ urls: ['https://shop.example/'], active: 0 }), savePages() {}, forgetPages() {} }))
vi.mock('./agent', () => ({ Agent: class { revoke() {} } }))
vi.mock('./browser', () => ({
  Browser: class {
    tabs: string[] = []
    readonly who = now.person
    constructor(readonly session: string) {
      made.push(this)
    }
    restore(urls: string[]) {
      this.tabs = urls
    }
    state() {
      return { session: this.session, tabs: this.tabs }
    }
    end() {
      this.tabs = []
    }
  },
}))
const { endBrowsers, startBrowsers, webHandlers } = await import('./index')
startBrowsers()

const watch = webHandlers['app.web.watch'] as (params: unknown, event: unknown) => Promise<{ tabs: unknown[] }>
/** The engine's whole list. */
const listed = (...ids: string[]): News => ({ loaded: { local: true, cloud: true, nexus: true }, sessions: ids.map((id) => ({ id, server: 'local' }) as News['sessions'][number]) })
const ended = (session: string) => sent.some(({ channel, state }) => channel === 'app.web.changed' && state.session === session && state.tabs.length === 0)

beforeEach(() => {
  endBrowsers()
  sent.length = 0
  made.length = 0
  now.person = 'gw|org_acme|sam'
  now.hear(listed())
})

it('another person: the Browser of the one before ends, the window is told it has nothing, and its kept pages do not open it again', async () => {
  now.person = 'the person before'
  const before = await watch({ session: 'cs_a', on: true }, { sender: {} })
  expect(before.tabs).toEqual(['https://shop.example/'])
  endBrowsers()
  expect(sent).toEqual([{ channel: 'app.web.changed', state: expect.objectContaining({ session: 'cs_a', tabs: [] }) }])
  expect(made).toHaveLength(1)
})

it('a session deleted in its own organization ends its Browser', async () => {
  now.hear(listed('cs_w'))
  await watch({ session: 'cs_w', on: true }, { sender: {} })
  now.hear(listed())
  expect(ended('cs_w')).toBe(true)
})

it("a switch to another organization of the person's: a list of the one before that comes after it does not end the Browser of a session there", async () => {
  now.hear(listed('cs_w'))
  await watch({ session: 'cs_w', on: true }, { sender: {} })
  now.person = 'gw|org_beta|sam'
  // The engine's list is still that of Acme for a moment, and whole: then it signs in to Beta, which does not have it.
  now.hear(listed('cs_w'))
  now.hear(listed('cs_b'))
  expect(ended('cs_w')).toBe(false)
  // And back: Beta's list for a moment, then Acme's.
  now.person = 'gw|org_acme|sam'
  now.hear(listed('cs_b'))
  now.hear(listed('cs_w'))
  expect(ended('cs_w')).toBe(false)
  expect(made.map(({ session, tabs }) => [session, tabs])).toEqual([['cs_w', ['https://shop.example/']]])
})
