import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { OpenRequest } from '@shared/contract'

const made: { title: string; closed: boolean; silent: boolean; click(): void }[] = []
const front: OpenRequest[] = []
const ask = vi.fn()
let pausedUntil: number | null
let windows: { isVisible(): boolean; isMinimized(): boolean; isFocused(): boolean; webContents: { getURL(): string } }[] = []
let who: string | null = 'ana'
let hear: (news: unknown) => void = () => {}
const on: Record<string, () => void> = {}

vi.mock('electron', () => ({
  app: { setBadgeCount() {}, on: (event: string, run: () => void) => (on[event] = run) },
  nativeImage: {},
  Notification: class {
    static isSupported = () => true
    entry: (typeof made)[number]
    listeners: Record<string, () => void> = {}
    constructor({ title, silent }: { title: string; silent: boolean }) {
      this.entry = { title, closed: false, silent, click: () => this.listeners.click?.() }
    }
    on(name: string, run: () => void) {
      this.listeners[name] = run
    }
    show() {
      made.push(this.entry)
      this.listeners.show?.()
    }
    close() {
      this.entry.closed = true
      this.listeners.close?.()
    }
  },
}))
vi.mock('./news', () => ({ onNews: (heard: typeof hear) => (hear = heard), person: () => who, sessions: () => [ended] }))
vi.mock('./host', () => ({ tell() {} }))
vi.mock('./prefs', () => ({ prefs: () => ({ notify: { sessions: true, servers: true, needsYou: true, finished: true, failed: true, pull: 'untaken', pausedUntil, muted: [] } }), setPrefs() {} }))
vi.mock('./windows', () => ({ appWindows: () => windows, ask, lookingAt: () => false, tellFront: (said: OpenRequest) => front.push(said) }))

const ended = { id: 's9', title: 'Bread', server: 'local', project: null, busy: false, waiting: 0, prompts: [], settling: false, child: false, archived: false }
const { dropNotices, startNotify, tellMessage, tellOfAsk, tellPull } = await import('./notify')
startNotify()

/** A window at `route`. A hidden one can still say it has the focus. */
const window = (route: string, visible = true) => ({ isVisible: () => visible, isMinimized: () => false, isFocused: () => true, webContents: { getURL: () => `app://nexus/index.html#${route}` } })

beforeEach(() => {
  dropNotices()
  ask.mockClear()
  pausedUntil = null
  made.length = front.length = 0
  windows = []
  who = 'ana'
})

describe('notifications', () => {
  it('keeps the Browser’s question while the lists change', () => {
    tellOfAsk('s1', 'The agent wants to use the Browser.')
    hear({ loaded: { local: true, cloud: true, nexus: true }, sessions: [] })
    expect(made).toEqual([expect.objectContaining({ closed: false })])
  })

  it('says it in the window when the app is in front, and to the system when it is hidden', () => {
    windows = [window('/', false)]
    tellOfAsk('s2', 'Type the password.')
    expect([made.length, front.length]).toEqual([1, 0])
    windows = [window('/')]
    tellOfAsk('s2', 'Type the password.')
    tellPull({ session: 's2', title: 'A · #1', body: 'A check failed', path: '/session/s2/pull/1' })
    expect([made.length, front.length]).toEqual([1, 2])
  })

  it('pairs one silent native banner with one app sound, even when two windows hear the message', () => {
    const one = { id: 'm1', channel: 'dm/a-b', title: 'Ana', body: 'hi' }
    tellMessage(one)
    tellMessage(one)
    expect(made).toMatchObject([{ silent: true }])
    expect(front).toEqual([{ kind: 'message' }])
    made[0]!.click()
    expect(ask).toHaveBeenCalledWith({ kind: 'path', path: '/channel/dm%2Fa-b?message=m1' })
    windows = [window(`/channel/${encodeURIComponent('dm/a-b')}`)]
    tellMessage({ ...one, id: 'm2' })
    expect([made.length, front.length]).toEqual([1, 1])
  })

  it('shows a single in-app preview for a reply in another thread, unless paused', () => {
    windows = [window('/channel/general?thread=here'), window('/channel/general?thread=away', false)]
    const reply = { id: 'm1', channel: 'general', thread: 'away', title: 'Ana in #general', body: 'hi' }
    tellMessage(reply)
    tellMessage(reply)
    tellMessage({ ...reply, id: 'm2', thread: 'here' })
    pausedUntil = Date.now() + 60_000
    tellMessage({ ...reply, id: 'm3' })
    expect(front).toEqual([{ kind: 'message', popup: reply }])
    expect(made).toEqual([])
  })

  it('takes away what it told the person before, and tells nothing of theirs a moment later', () => {
    vi.useFakeTimers()
    const news = (busy: boolean) => hear({ loaded: { local: true, cloud: true, nexus: true }, sessions: [{ ...ended, busy }] })
    news(true)
    news(false)
    vi.advanceTimersByTime(2_000)
    expect(made).toEqual([expect.objectContaining({ closed: false })])
    dropNotices()
    expect(made).toEqual([expect.objectContaining({ closed: true })])
    // It ended just before the change.
    news(true)
    news(false)
    who = 'ben'
    vi.advanceTimersByTime(2_000)
    expect(made).toHaveLength(1)
    vi.useRealTimers()
  })

  it('takes its notifications away when the app quits, as a click would find no one', () => {
    tellMessage({ id: 'm3', channel: 'general', title: 'Ana', body: 'later' })
    on['will-quit']!()
    expect(made).toEqual([expect.objectContaining({ closed: true })])
  })
})
