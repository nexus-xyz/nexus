import { expect, it, vi } from 'vitest'

// The Browsers of the sessions, with stand-ins for the windows and the pages. dev/desktop/life.ts does it in the real app.

const win = { isDestroyed: () => false, once() {}, webContents: { on() {} } }
const sent: { channel: string; state: { session: string; tabs: unknown[] } }[] = []
/** Each Browser made, and the pages it opened. */
const made: { session: string; tabs: string[] }[] = []
vi.mock('electron', () => ({ app: { on() {} }, BrowserWindow: { fromWebContents: () => win } }))
vi.mock('../host', () => ({ tell() {} }))
vi.mock('../log', () => ({ log() {} }))
vi.mock('../news', () => ({ onNews() {}, person: () => 'the person before' }))
vi.mock('../windows', () => ({ ask() {}, pageWindow() {}, send: (_win: unknown, channel: string, state: never) => sent.push({ channel, state }) }))
// The pages the person before kept for the session.
vi.mock('./saved', () => ({ savedPages: () => ({ urls: ['https://shop.example/'], active: 0 }), savePages() {}, forgetPages() {} }))
vi.mock('./agent', () => ({ Agent: class { revoke() {} } }))
vi.mock('./browser', () => ({
  Browser: class {
    tabs: string[] = []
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
const { endBrowsers, webHandlers } = await import('./index')

it('another person: the Browser of the one before ends, the window is told it has nothing, and its kept pages do not open it again', async () => {
  const watch = webHandlers['app.web.watch'] as (params: unknown, event: unknown) => Promise<{ tabs: unknown[] }>
  const before = await watch({ session: 'cs_a', on: true }, { sender: {} })
  expect(before.tabs).toEqual(['https://shop.example/'])
  endBrowsers()
  expect(sent).toEqual([{ channel: 'app.web.changed', state: expect.objectContaining({ session: 'cs_a', tabs: [] }) }])
  expect(made).toHaveLength(1)
})
