import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type * as Quit from './quit'
import type * as Windows from './windows'

// A page saves what waits before it goes: at a quit, at a restart for an update, and when its window closes.

type Listen = (...args: unknown[]) => void
type Win = {
  gone: boolean
  hidden: boolean
  holds: boolean
  sent: { name: string; payload: { id: number } }[]
  webContents: Electron.WebContents
  close(): void
}

const world = vi.hoisted(() => ({
  log: [] as string[],
  asked: [] as string[],
  answers: [] as number[],
  agents: 0,
  agentsAnswer: Promise.resolve(0),
  windows: [] as Win[],
  app: new Map<string, (event: { preventDefault(): void }) => void>(),
  power: new Map<string, () => void>(),
}))

vi.mock('electron', () => {
  const listeners = () => {
    const all = new Map<string, Listen[]>()
    return {
      on: (name: string, listen: Listen) => void all.set(name, [...(all.get(name) ?? []), listen]),
      emit: (name: string, ...args: unknown[]) => all.get(name)?.forEach((listen) => listen(...args)),
    }
  }
  let ids = 0
  class BrowserWindow {
    static getAllWindows = () => world.windows.filter((one) => !one.gone)
    gone = false
    hidden = false
    /** The page's `beforeunload` tries to hold the close. */
    holds = false
    sent: { name: string; payload: unknown }[] = []
    id = ++ids
    private events = listeners()
    on = this.events.on
    once = this.events.on
    webContents = { ...listeners(), ipc: { on: () => {} }, send: (_channel: string, name: string, payload: unknown) => void (this.sent.push({ name, payload }), world.log.push(name)), setBackgroundThrottling: () => {}, executeJavaScript: async () => {} }
    constructor() { world.windows.push(this as unknown as Win) }
    loadURL = async () => {}
    isDestroyed = () => this.gone
    isFullScreen = () => false
    isMinimized = () => false
    isVisible = () => !this.hidden
    hide = () => void (this.hidden = true)
    close = () => {
      let stays = false
      this.events.emit('close', { preventDefault: () => (stays = true) })
      if (stays) return
      if (this.holds) {
        let goes = false
        this.webContents.emit('will-prevent-unload', { preventDefault: () => (goes = true) })
        if (!goes) return
      }
      this.gone = true
      this.events.emit('closed')
    }
  }
  return {
    BrowserWindow,
    app: { isPackaged: false, on: (name: string, listen: (event: { preventDefault(): void }) => void) => world.app.set(name, listen), quit: () => world.log.push('app.quit'), getPath: () => '/nowhere' },
    dialog: { showMessageBox: async (...args: { message: string }[]) => (world.asked.push(args.at(-1)!.message), { response: world.answers.shift() ?? 1 }), showMessageBoxSync: () => 1 },
    powerMonitor: { on: (name: string, listen: () => void) => world.power.set(name, listen) },
    nativeTheme: { on: () => {}, shouldUseDarkColors: false },
  }
})
vi.mock('./host', () => ({ stopHost: () => {} }))
vi.mock('./log', () => ({ log: (_level: string, line: string) => void world.log.push(line) }))
vi.mock('./news', () => ({ countAtWork: async () => ({ count: await world.agentsAnswer, sure: true }), stopAgents: async () => void world.log.push('stop agents') }))
vi.mock('./prefs', () => ({ prefs: () => ({ keepAgents: false }) }))
vi.mock('./security', () => ({ isTrusted: () => true, pageUrl: () => 'app://page', surfaceFor: () => 'app', trust: () => {} }))
vi.mock('./context-menu', () => ({ contextMenu: () => {} }))
vi.mock('./recover', () => ({ recoverPage: () => {} }))
vi.mock('./defaultInterface', () => ({ addressFor: (url: string) => url, enterDefaultInterface: () => {} }))
vi.mock('./stoodStill', () => ({ whileAsking: (ask: () => unknown) => ask() }))
vi.mock('./window-state', () => ({ SMALLEST: { width: 1, height: 1 }, windowState: { load: () => ({ bounds: {}, maximized: false }), track: () => {} } }))

let windows: typeof Windows
let quit: typeof Quit
beforeEach(async () => {
  vi.resetModules()
  vi.useFakeTimers()
  Object.assign(world, { log: [], asked: [], answers: [], agentsAnswer: Promise.resolve(0), windows: [] })
  windows = await import('./windows')
  quit = await import('./quit')
  windows.startWindows({ staysOpen: () => true, connect: () => {}, gone: () => {} })
  quit.startQuit()
})
afterEach(() => vi.useRealTimers())

const tick = () => vi.advanceTimersByTimeAsync(0)
function open() {
  const win = windows.newWindow() as unknown as Win
  windows.pageReady(win.webContents)
  return win
}
const requests = (win: Win) => win.sent.filter((one) => one.name === 'app.desktop.saving').map((one) => one.payload.id)
const reply = (win: Win, failed = 0, id = requests(win).at(-1)!) => windows.saved(win.webContents, id, failed)
const quits = () => world.log.filter((line) => line === 'app.quit').length

it('quits only after every page has saved', async () => {
  const one = open(), two = open()
  void quit.quit()
  await tick()
  expect([requests(one).length, requests(two).length, quits()]).toEqual([1, 1, 0])
  reply(one)
  await tick()
  expect(quits()).toBe(0)
  reply(two)
  await tick()
  expect(quits()).toBe(1)
})

it('asks the pages after the question about the agents, so a note made while it is open is saved', async () => {
  const win = open()
  let answer = (_count: number) => {}
  world.agentsAnswer = new Promise<number>((resolve) => (answer = resolve))
  void quit.quit()
  await tick()
  expect(requests(win)).toEqual([])
  answer(0)
  await tick()
  expect(requests(win)).toHaveLength(1)
})

it('asks when a save failed, and stops no agent when the person stays', async () => {
  const win = open()
  world.agentsAnswer = Promise.resolve(1)
  // "Stop it and quit", then "Cancel".
  world.answers = [1, 1]
  const done = quit.quit()
  await tick()
  reply(win, 1)
  expect(await done).toBe(false)
  expect(world.asked).toEqual(['An agent is still working', 'A file has unsaved changes'])
  expect(world.log).not.toContain('stop agents')
  expect(quits()).toBe(0)
})

it('saves before a restart for an update', async () => {
  const win = open()
  const done = quit.quit(() => {})
  await tick()
  expect([requests(win).length, quits()]).toEqual([1, 0])
  reply(win)
  expect(await done).toBe(true)
})

it('asks about a page that does not answer while a note of it waits', async () => {
  const win = open()
  windows.waits(win.webContents, true)
  const done = quit.quit()
  await vi.advanceTimersByTimeAsync(4_900)
  expect(world.asked).toEqual([])
  await vi.advanceTimersByTimeAsync(200)
  expect(await done).toBe(false)
  expect(world.asked).toEqual(['A file has unsaved changes'])
})

it('gives the full time to a note that is announced after the request went out', async () => {
  const win = open()
  const done = quit.quit()
  await tick()
  windows.waits(win.webContents, true)
  await vi.advanceTimersByTimeAsync(1_100)
  expect(world.asked).toEqual([])
  await vi.advanceTimersByTimeAsync(900)
  reply(win)
  expect(await done).toBe(true)
  expect(world.asked).toEqual([])
})

it('asks after 5 s in all about a note that was announced late and is never saved', async () => {
  const win = open()
  void quit.quit()
  await tick()
  windows.waits(win.webContents, true)
  await vi.advanceTimersByTimeAsync(4_900)
  expect(world.asked).toEqual([])
  await vi.advanceTimersByTimeAsync(200)
  expect(world.asked).toEqual(['A file has unsaved changes'])
})

it('goes without a question past a page that hangs with nothing waiting', async () => {
  open()
  const done = quit.quit()
  await vi.advanceTimersByTimeAsync(1_100)
  expect(await done).toBe(true)
  expect(world.asked).toEqual([])
})

it.each([
  ['an old request', (win: Win) => reply(win, 0, requests(win)[0])],
  ['another page', (win: Win) => windows.saved({} as never, requests(win).at(-1)!, 0)],
  ['a number that is no count', (win: Win) => reply(win, -1)],
])('does not take the answer of %s', async (_name, answer) => {
  const win = open()
  windows.waits(win.webContents, true)
  const first = windows.savePages()
  await vi.advanceTimersByTimeAsync(5_100)
  expect(await first).toBe(1)
  let second: number | undefined
  void windows.savePages().then((failed) => (second = failed))
  answer(win)
  await tick()
  expect(second).toBeUndefined()
  reply(win)
  await tick()
  expect(second).toBe(0)
})

it('asks the page at shutdown, and does not hold the shutdown', async () => {
  const win = open()
  world.power.get('shutdown')!()
  expect(requests(win)).toHaveLength(1)
  const preventDefault = vi.fn()
  world.app.get('before-quit')!({ preventDefault })
  expect(preventDefault).not.toHaveBeenCalled()
})

it('closes one of two windows after its page has saved, once for two clicks', async () => {
  const one = open(), two = open()
  two.close()
  two.close()
  expect(two.gone).toBe(false)
  await tick()
  expect([requests(two).length, requests(one).length]).toEqual([1, 0])
  reply(two)
  await tick()
  expect(two.gone).toBe(true)
  expect(world.asked).toEqual([])
})

it('keeps a window whose notes are not saved while the person says so, and asks again at the next close', async () => {
  open()
  const two = open()
  world.answers = [1]
  two.close()
  await tick()
  reply(two, 1)
  await tick()
  expect([two.gone, world.asked]).toEqual([false, ['A file has unsaved changes']])
  two.close()
  await tick()
  expect(requests(two)).toHaveLength(2)
})

it('asks about the file text again after a note was not saved and the person stayed', async () => {
  open()
  const two = open()
  windows.unsaved(two.webContents, 1, false)
  // "Close anyway" for the file, then "Cancel" for the note.
  world.answers = [0, 1]
  two.close()
  await tick()
  reply(two, 1)
  await tick()
  world.asked = []
  two.close()
  await tick()
  expect([two.gone, world.asked]).toEqual([false, ['A file has unsaved changes']])
})

it('closes after a discard, also when the page tries to hold the close', async () => {
  open()
  const two = open()
  two.holds = true
  windows.unsaved(two.webContents, 1, false)
  world.answers = [0]
  two.close()
  await tick()
  reply(two)
  await tick()
  expect(two.gone).toBe(true)
})

it('asks nothing of a window that is gone by the time its save ends', async () => {
  open()
  const two = open()
  two.close()
  await tick()
  // A quit closes the window while it saves.
  windows.letWindowsClose()
  two.close()
  reply(two, 1)
  await tick()
  expect([two.gone, world.asked]).toEqual([true, []])
})

it('saves again at the next close of a window that was hidden instead of closed', async () => {
  const one = open(), two = open()
  one.close()
  two.close()
  await tick()
  reply(one)
  await tick()
  reply(two)
  await tick()
  expect([one.gone, two.gone, two.hidden]).toEqual([true, false, true])
  open()
  two.close()
  await tick()
  expect(requests(two)).toHaveLength(2)
})

it('closes a window whose page does not answer and has nothing waiting, after 1 s', async () => {
  open()
  const two = open()
  two.close()
  await vi.advanceTimersByTimeAsync(900)
  expect(two.gone).toBe(false)
  await vi.advanceTimersByTimeAsync(200)
  expect([two.gone, world.asked]).toEqual([true, []])
})

it('saves before the last window closes, where the app does not go on without one', async () => {
  windows.startWindows({ staysOpen: () => false, connect: () => {}, gone: () => {} })
  const win = open()
  win.close()
  await tick()
  expect([win.gone, requests(win).length]).toEqual([false, 1])
  reply(win)
  await tick()
  expect(win.gone).toBe(true)
})

it('asks about file text that was typed while the window saved', async () => {
  open()
  const two = open()
  two.holds = true
  two.close()
  await tick()
  windows.unsaved(two.webContents, 1, false)
  reply(two)
  await tick()
  expect([two.gone, world.asked]).toEqual([false, ['A file has unsaved changes']])
})

it('asks nothing when the last window only hides', async () => {
  const win = open()
  win.close()
  await tick()
  expect([win.hidden, win.gone, requests(win)]).toEqual([true, false, []])
})
