import { beforeEach, describe, expect, it, vi } from 'vitest'

const made: { title: string; closed: boolean }[] = []
const front: string[] = []
let windows: { isVisible(): boolean; isMinimized(): boolean; isFocused(): boolean; webContents: { getURL(): string } }[] = []
let who: string | null = 'ana'
let hear: (news: unknown) => void = () => {}
const on: Record<string, () => void> = {}

vi.mock('electron', () => ({
  app: { setBadgeCount() {}, on: (event: string, run: () => void) => (on[event] = run) },
  nativeImage: {},
  Notification: class {
    static isSupported = () => true
    entry: { title: string; closed: boolean }
    constructor({ title }: { title: string }) {
      this.entry = { title, closed: false }
    }
    on() {}
    show() {
      made.push(this.entry)
    }
    close() {
      this.entry.closed = true
    }
  },
}))
vi.mock('./news', () => ({ onNews: (heard: typeof hear) => (hear = heard), person: () => who, sessions: () => [ended] }))
vi.mock('./host', () => ({ tell() {} }))
vi.mock('./prefs', () => ({ prefs: () => ({ notify: { sessions: true, servers: true, bots: true, needsYou: true, finished: true, failed: true, pull: 'untaken', pausedUntil: null, muted: [] } }), setPrefs() {} }))
vi.mock('./windows', () => ({ appWindows: () => windows, ask() {}, lookingAt: () => false, tellFront: (said: { title: string }) => front.push(said.title) }))

const ended = { id: 's9', title: 'Bread', server: 'local', project: null, busy: false, waiting: 0, prompts: [], settling: false, child: false, archived: false }
const { dropNotices, startNotify, tellMessage, tellOfAsk, tellPull } = await import('./notify')
const { takeBots } = await import('./botNews')
startNotify()

/** A window at `route`. A hidden one can still say it has the focus. */
const window = (route: string, visible = true) => ({ isVisible: () => visible, isMinimized: () => false, isFocused: () => true, webContents: { getURL: () => `app://nexus/index.html#${route}` } })

beforeEach(() => {
  made.length = front.length = 0
  windows = []
  who = 'ana'
})

describe('notifications', () => {
  it('tells of a bot that newly waits, and takes it back once it is answered', () => {
    const bot = (asks: { id: string; kind: 'decision'; summary: string }[]) => ({ loaded: true, bots: [{ id: 'b1', name: 'Triage', avatar: '', company: false, status: asks.length ? ('you' as const) : ('idle' as const), asks, error: null }] })
    takeBots(bot([]))
    takeBots(bot([{ id: 'run:r1', kind: 'decision', summary: 'Close issue 12?' }]))
    expect(made).toEqual([{ title: 'Triage', closed: false }])
    takeBots(bot([]))
    expect(made).toEqual([{ title: 'Triage', closed: true }])
  })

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

  it('tells a message once, and not while a window shows its channel', () => {
    const one = { id: 'm1', channel: 'dm/a-b', title: 'Ana', body: 'hi' }
    tellMessage(one)
    tellMessage(one)
    expect(made.length).toBe(1)
    windows = [window(`/channel/${encodeURIComponent('dm/a-b')}`)]
    tellMessage({ ...one, id: 'm2' })
    expect([made.length, front.length]).toEqual([1, 0])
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
