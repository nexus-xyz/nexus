import { isShortcut } from '@shared/shortcut'
import { describe, expect, it, vi } from 'vitest'
import type { SessionNews } from '@shared/news'
import { holdsAwake } from './news'

vi.mock('electron', () => ({ app: { isPackaged: false, on: vi.fn(), getPath: () => '/nowhere' }, BrowserWindow: class {}, powerMonitor: { on: vi.fn() }, nativeTheme: { on: vi.fn() } }))

const { buttons, duration, momentsBetween, wanted, words } = await import('./notify-rules')
const { readPrefs, USUAL } = await import('./prefs')
const { fit } = await import('./window-state')
const { nextStep } = await import('./recover')
const { pause } = await import('./host')
const { mayQuit, quitQuestion, stopBehind } = await import('./quit')
const { trayRows } = await import('./tray')
const { placePanel } = await import('./panel')
const { execArg } = await import('./login')
const { webUrl } = await import('./security')
const { linksIn } = await import('./links')
const { notesOf } = await import('./updates')

const session = (change: Partial<SessionNews> = {}): SessionNews => ({ id: 's', title: 'Fix it', project: 'web', server: 'local', child: false, archived: false, busy: false, failed: false, error: null, stopped: false, prompts: [], waiting: 0, settling: false, actedAt: 1, ...change })
const kinds = (was: SessionNews | undefined, now: SessionNews) => momentsBetween(new Map(was ? [[was.id, was]] : []), [now], new Map([['s', 0]]), 90_000).map(({ kind }) => kind)

describe('notifications', () => {
  it('tell of an end, an error and a question, once each', () => {
    expect(kinds(session({ busy: true }), session())).toEqual(['finished'])
    expect(kinds(session({ busy: true }), session({ failed: true }))).toEqual(['failed'])
    const asks = session({ busy: true, prompts: [{ id: 'p', summary: 'Run `npm test`' }], waiting: 1 })
    expect(kinds(session({ busy: true }), asks)).toEqual(['needsYou'])
    expect(kinds(asks, asks)).toEqual([])
    expect(kinds(session(), session())).toEqual([])
    // The person stopped it, so they know.
    expect(kinds(session({ busy: true }), session({ stopped: true }))).toEqual([])
    // It stopped to ask, and what it asks is on its way.
    expect(kinds(session({ busy: true }), session({ settling: true }))).toEqual([])
  })
  it('tell of a helper only when it needs the person', () => {
    expect(kinds(session({ busy: true, child: true }), session({ child: true }))).toEqual([])
    expect(kinds(session({ child: true }), session({ child: true, prompts: [{ id: 'p', summary: '' }], waiting: 1 }))).toEqual(['needsYou'])
  })
  it('follow the settings: a muted session still asks', () => {
    const [end] = momentsBetween(new Map([['s', session({ busy: true })]]), [session()], new Map(), 0)
    const need = { kind: 'needsYou', session: session(), prompt: 'p', summary: '' } as const
    const muted = { ...USUAL.notify, muted: ['s'] }
    expect(wanted(end!, USUAL.notify, 0)).toBe(true)
    expect(wanted(end!, muted, 0)).toBe(false)
    expect(wanted(need, muted, 0)).toBe(true)
    expect(wanted(need, { ...USUAL.notify, pausedUntil: 10 }, 5)).toBe(false)
    expect(wanted(need, { ...USUAL.notify, pausedUntil: 10 }, 11)).toBe(true)
    expect(wanted(need, { ...USUAL.notify, needsYou: false }, 0)).toBe(false)
    expect(wanted(need, { ...USUAL.notify, sessions: false }, 0)).toBe(false)
    const away = { ...need, session: session({ server: 'cloud' }) }
    expect([wanted(away, USUAL.notify, 0), wanted(away, { ...USUAL.notify, servers: false }, 0), wanted(need, { ...USUAL.notify, servers: false }, 0)]).toEqual([true, false, true])
  })
  it('offer only what is safe from the notification', () => {
    const asking = (asks: 'approval' | 'question' | 'plan', allow = false) => buttons({ kind: 'needsYou', session: session(), prompt: 'p', summary: '', asks, allow })
    expect([asking('approval', true), asking('approval'), asking('question'), asking('plan')]).toEqual([['allow', 'open'], ['open'], ['answer'], ['review']])
    expect(buttons({ kind: 'finished', session: session(), took: null })).toEqual(['mute'])
  })
  it('say it in few words', () => {
    expect(words({ kind: 'finished', session: session(), took: 90_000 })).toEqual({ title: 'Fix it · web', body: 'Finished after 1 min' })
    expect(words({ kind: 'needsYou', session: session({ project: null }), prompt: 'p', summary: `Run\n${'x'.repeat(300)}` }).body).toHaveLength(200)
    expect(words({ kind: 'failed', session: session({ error: 'No answer.' }) }).body).toBe('Stopped: No answer.')
    expect([duration(4_000), duration(3_600_000), duration(3_900_000)]).toEqual(['4 s', '1 h', '1 h 5 min'])
  })
})

describe('settings', () => {
  it('a session\'s own keep-awake choice goes before the setting', () => {
    const one = (more: Partial<SessionNews>) => [{ id: 'a', server: 'local', busy: true, child: false, waiting: 0, ...more } as SessionNews]
    expect(holdsAwake(one({}), true, {})).toBe(true)
    expect(holdsAwake(one({}), true, { a: 'never' })).toBe(false)
    expect(holdsAwake(one({}), false, {})).toBe(false)
    expect(holdsAwake(one({ busy: false, waiting: 1 }), false, { a: 'always' })).toBe(true)
    expect(holdsAwake(one({ server: 'cloud' }), true, { a: 'always' })).toBe(false)
  })
  it('keep what is right in a broken file', () => {
    expect(readPrefs('no')).toEqual(USUAL)
    const read = readPrefs({ keepAwake: 'yes', openAtLogin: true, shortcut: 'rm -rf', notify: { finished: false, muted: [1, 'a', 'a'] }, panel: { width: 1, height: 9e9 }, updates: { channel: 'evil' } })
    expect(read).toEqual({ ...USUAL, openAtLogin: true, notify: { ...USUAL.notify, finished: false, muted: ['a'] } })
  })
  it('go on at the first run’s step, and one that is no step anymore goes on with the next', () => {
    for (const onboarding of ['plan', 'github', 'work', 'done', null]) expect(readPrefs({ onboarding }).onboarding).toBe(onboarding)
    expect(readPrefs({ onboarding: 'look' }).onboarding).toBe('plan')
    for (const last of ['asks', 'project']) expect(readPrefs({ onboarding: last }).onboarding).toBe('done')
  })
  it('take a shortcut with a modifier only', () => {
    for (const good of ['Alt+Space', 'CommandOrControl+Shift+J', 'Super+F12']) expect(isShortcut(good), good).toBe(true)
    for (const bad of ['Space', 'A', 'Alt+', 'Alt+Space+Q', '', null]) expect(isShortcut(bad), String(bad)).toBe(false)
  })
})

describe('windows', () => {
  const area = { x: 0, y: 0, width: 1440, height: 900 }
  it('open again where they were, whole on a screen that is there', () => {
    expect(fit({ bounds: { x: 100, y: 50, width: 1000, height: 700 }, maximized: true }, [area])).toEqual({ bounds: { x: 100, y: 50, width: 1000, height: 700 }, maximized: true })
    expect(fit({ bounds: { x: 1300, y: 850, width: 1000, height: 700 } }, [area]).bounds).toEqual({ x: 440, y: 200, width: 1000, height: 700 })
    expect(fit({ bounds: { x: 5000, y: 0, width: 1000, height: 700 } }, [area]).bounds).toEqual({ width: 1000, height: 700 })
    expect(fit('broken', [area]).bounds).toEqual({ width: 1280, height: 820 })
    expect(fit({ bounds: { x: 0, y: 0, width: 4000, height: 3000 } }, [area]).bounds).toEqual(area)
  })
  it('load again after a crash, and ask after the second in a minute', () => {
    expect(nextStep([1_000], 1_000)).toBe('reload')
    expect(nextStep([1_000, 90_000], 90_000)).toBe('reload')
    expect(nextStep([1_000, 30_000], 30_000)).toBe('ask')
  })
  it('place the panel at its icon, or in the middle', () => {
    expect(placePanel({ width: 440, height: 600 }, area)).toMatchObject({ x: 500, y: 90 })
    expect(placePanel({ width: 440, height: 600 }, area, { x: 1400, y: 0, width: 24, height: 24 })).toMatchObject({ x: 992, y: 28 })
    expect(placePanel({ width: 440, height: 2_000 }, area).height).toBe(884)
  })
})

it('starts the host process again at once, then with longer pauses', () => {
  expect([1, 2, 3, 4, 20].map((n) => pause(Array(n).fill(1_000) as number[], 1_000))).toEqual([0, 500, 1_000, 2_000, 30_000])
  expect(pause([1_000, 2_000, 90_000], 90_000)).toBe(0)
})

it('hides every window before it stops the agents, and goes on to the end when the stop fails', async () => {
  const did: string[] = []
  const window = (name: string, { visible = true, full = false, destroyed = false } = {}) => {
    let left = () => {}
    return {
      isDestroyed: () => destroyed,
      isVisible: () => visible,
      isFullScreen: () => full,
      once: (_event: string, listener: () => void) => (left = listener),
      setFullScreen: () => (did.push(`${name} leaves full screen`), left()),
      hide: () => did.push(`${name} hides`),
    }
  }
  const windows = [window('app'), window('full', { full: true }), window('hidden', { visible: false }), window('gone', { destroyed: true })]
  await stopBehind(windows as never, () => (did.push('stop'), Promise.reject(new Error('no engine'))))
  expect(did).toEqual(['app hides', 'full leaves full screen', 'full hides', 'stop'])
})

it('asks before it quits only while agents work', async () => {
  const ask = vi.fn().mockResolvedValue('stop')
  const work = (count: number, sure = true) => () => Promise.resolve({ count, sure })
  expect(await mayQuit(work(0), false, ask)).toBe('keep')
  expect(await mayQuit(work(2), true, ask)).toBe('keep')
  expect(ask).not.toHaveBeenCalled()
  expect(await mayQuit(work(2), false, ask)).toBe('stop')
  // The engine did not answer: that is not "nobody works".
  expect(await mayQuit(work(0, false), false, ask)).toBe('stop')
  expect(ask.mock.calls).toEqual([[2], [0]])
  expect(quitQuestion(0, false)).toMatchObject({ message: 'Agents may still be working', buttons: ['Quit, let them finish', 'Stop them and quit', 'Cancel'] })
})

it('shows the newest sessions in the tray', () => {
  const open = vi.fn()
  const sessions = [1, 2, 3, 4, 5, 6].map((n) => session({ id: `s${n}`, title: `A & B ${n}`, actedAt: n, waiting: n === 6 ? 1 : 0 }))
  const act = { panel: open, open, newWindow: open, command: open, path: open, update: open, quit: open }
  const rows = trayRows({ signedIn: true, sessions: [...sessions, session({ id: 'child', child: true, actedAt: 99 })], shortcut: 'Alt+Space', updateReady: true }, act)
  const recent = rows.find(({ label }) => label === 'Recent (1 needs input)')!.submenu as { label: string; click(): void }[]
  expect(recent.map(({ label }) => label)).toEqual(['A && B 6  ·  Needs input', 'A && B 5', 'A && B 4', 'A && B 3', 'A && B 2'])
  recent[0]!.click()
  expect(open).toHaveBeenCalledWith('/session/s6')
  expect(rows.map(({ label }) => label)).toContain('Restart to Update')
  expect(trayRows({ signedIn: false, sessions: [], shortcut: null, updateReady: false }, act).map(({ label }) => label)).toContain('Sign In…')
  expect(trayRows({ signedIn: false, sessions, shortcut: null, updateReady: false }, act).map(({ label }) => label)).not.toContain('Recent')
})

it('lists the bots that wait on the person in the tray, and no others', () => {
  const open = vi.fn()
  const act = { panel: open, open, newWindow: open, command: open, path: open, update: open, quit: open }
  const bot = (id: string, waits: boolean) => ({ id, name: `Bot ${id}`, avatar: '', company: false, status: waits ? ('you' as const) : ('idle' as const), asks: waits ? [{ id: `run:${id}`, kind: 'decision' as const, summary: '' }] : [], error: null })
  const rows = trayRows({ signedIn: true, sessions: [], bots: { loaded: true, bots: [bot('a', true), bot('b', false)] }, shortcut: null, updateReady: false }, act)
  const bots = rows.find(({ label }) => label === 'Bots (1 needs input)')!.submenu as { label: string; click(): void }[]
  expect(bots.map(({ label }) => label)).toEqual(['Bot a  ·  Needs input'])
  bots[0]!.click()
  expect(open).toHaveBeenCalledWith('/bot/a')
  expect(trayRows({ signedIn: true, sessions: [], bots: { loaded: true, bots: [bot('b', false)] }, shortcut: null, updateReady: false }, act).some(({ label }) => label?.startsWith('Bots'))).toBe(false)
})

describe('what comes from outside', () => {
  it('opens web addresses only', () => {
    expect(webUrl('https://example.com')).toBe('https://example.com/')
    for (const bad of ['file:///etc/passwd', 'javascript:alert(1)', 'https://me:pw@example.com', 'smb://x/y', 'nexus://new', 4]) expect(webUrl(bad), String(bad)).toBeNull()
  })
  it('takes at most eight links of a launch', () => {
    expect(linksIn(['app', '--flag', 'https://x.dev', 'nexus://new?prompt=a'])).toEqual(['nexus://new?prompt=a'])
    expect(linksIn(Array(20).fill('nexus://new') as string[])).toHaveLength(8)
  })
  it('writes a program path that a desktop file reads back', () => {
    expect(execArg('/opt/My $App/100%')).toBe('"/opt/My \\$App/100%%"')
  })
  it('reads release notes in both forms', () => {
    expect(notesOf({ releaseNotes: ' Faster. ' })).toBe('Faster.')
    expect(notesOf({ releaseNotes: [{ version: '1.2', note: 'Faster.' }] })).toBe('## 1.2\n\nFaster.')
    expect(notesOf({ releaseNotes: null })).toBeNull()
  })
})
