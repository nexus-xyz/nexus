import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

// Windows are module instances over one storage, which tells each window what the others write, as a browser does.

const disk = new Map<string, string>()
type Listener = (event: { key: string }) => void
let windows: { heard: Listener[]; hide: (() => void)[] }[] = []
let now: (typeof windows)[number]
let saving = true
let toDisk = 0
/** The window that the person is in. */
let focused: (typeof windows)[number] | undefined
/** The longest value that the storage has room for. */
let room = Infinity
// Each test loads the modules new, as a window does.
vi.setConfig({ testTimeout: 30_000 })
vi.mock('@/services/platform', () => ({ call: async (method: string) => (method === 'app.keepStorage' ? void toDisk++ : { localSaving: saving }), platform: () => ({ has: {} }) }))
vi.mock('@/services/core', () => ({ reconnectCore: () => {}, newKey: () => 'k', core: () => ({}) }))

const person = (user: string | undefined, org = 'acme'): AuthState => ({ status: 'signed-in', account: { gateway: 'https://gw', user, org, orgName: null, userName: null, email: null } })

async function open(auth: AuthState = person('ana')) {
  vi.resetModules()
  const mine = (now = { heard: [] as Listener[], hide: [] as (() => void)[] })
  windows.push(mine)
  const inside = <T>(work: () => T): T => {
    now = mine
    return work()
  }
  const { setAuth } = await import('./account')
  const drafts = await import('./drafts')
  const { bySession, dropAbout, flushKept, kept } = await import('./kept')
  const { writeJson } = await import('@/services/persist')
  const width = kept<number>('width', { session: bySession })
  const folds = kept<string[]>('folds', { was: { open: 'sidebar.folds' } })
  setAuth(auth)
  await new Promise((done) => setTimeout(done))
  return {
    width,
    folds,
    drafts,
    focus: () => void (focused = mine),
    /** A write of this window that is not from its boxes: a copy it read a moment ago. */
    writeOld: (key: string, value: string) => inside(() => writeJson(key.replace(/^nexus\./, ''), JSON.parse(value))),
    signIn: (next: AuthState) => inside(() => setAuth(next)),
    type: (id: string, text: string) => inside(() => (drafts.keepDraft(id, text), flushKept())),
    put: (id: string, value?: number) => inside(() => width.put(id, value)),
    dropAbout: (session: string) => inside(() => dropAbout(session)),
  }
}

beforeEach(() => {
  // What the windows of the test before still wait to write goes out now, not into this test.
  for (const { hide } of windows) for (const leave of hide) leave()
  disk.clear()
  windows = []
  focused = undefined
  vi.stubGlobal('document', { hasFocus: () => now === focused, addEventListener: () => {} })
  saving = true
  room = Infinity
  // A window hears it as itself: `document` answers for the window that asks.
  const tell = (key: string) => {
    const writer = now
    for (const one of windows)
      if (one !== writer) {
        now = one
        one.heard.forEach((listener) => listener({ key }))
      }
    now = writer
  }
  vi.stubGlobal('window', { addEventListener: (name: string, listener: never) => void (name === 'storage' ? now.heard.push(listener) : now.hide.push(listener)) })
  vi.stubGlobal('localStorage', {
    get length() {
      return disk.size
    },
    key: (at: number) => [...disk.keys()][at] ?? null,
    getItem: (key: string) => disk.get(key) ?? null,
    setItem: (key: string, value: string) => {
      if (value.length > room) throw new Error('full')
      disk.set(key, value)
      tell(key)
    },
    removeItem: (key: string) => (disk.delete(key), tell(key)),
  })
})

describe('what this device keeps', () => {
  it('writes words while the person still types, not at each key, and has the disk take them', async () => {
    const { drafts } = await open()
    // The first words wait for the app to say that they may be kept.
    drafts.keepDraft('s1', 'a')
    await vi.waitFor(() => expect([...disk.values()].join()).toContain('a'))
    await new Promise((done) => setTimeout(done, 600))
    const before = toDisk
    const write = vi.spyOn(disk, 'set')
    const typedAt = Date.now()
    let text = ''
    // Never a pause of 100 ms.
    while (Date.now() - typedAt < 1_500) {
      drafts.keepDraft('s1', (text += 'x'))
      await new Promise((done) => setTimeout(done, 20))
    }
    const writes = write.mock.calls.length
    write.mockRestore()
    expect(writes).toBeGreaterThanOrEqual(2)
    expect(writes).toBeLessThanOrEqual(5)
    expect(toDisk - before).toBeGreaterThanOrEqual(2)
    expect(toDisk - before).toBeLessThanOrEqual(4)
  })

  it('an older copy that another window writes takes no letter from the window the person is in', async () => {
    const [one, two] = [await open(), await open()]
    one.focus()
    one.type('s', 'abc')
    const [key, old] = [...disk].find(([key]) => key.endsWith('/draft/s'))!
    one.type('s', 'abcdef')
    two.writeOld(key, old)
    expect(one.drafts.readDraft('s')).toBe('abcdef')
    expect(two.drafts.readDraft('s')).toBe('abcdef')
    // The person went to the other window: that one is the newer now.
    two.focus()
    two.type('s', 'abcdefg')
    expect(one.drafts.readDraft('s')).toBe('abcdefg')
  })

  it('two windows never write over each other, and each hears the other', async () => {
    const [one, two] = [await open(), await open()]
    one.type('s1', 'half an hour of typing')
    two.type('s2', 'x')
    one.put('s1', 400)
    two.put('s2', 300)
    expect(one.drafts.readDraft('s2')).toBe('x')
    expect(two.width.getState()).toEqual({ s1: 400, s2: 300 })
    const later = await open()
    expect([later.drafts.readDraft('s1'), later.drafts.readDraft('s2')]).toEqual(['half an hour of typing', 'x'])
    two.put('s1', undefined)
    expect(one.width.getState()).toEqual({ s2: 300 })
  })

  it('a composer hears of another window, without taking the focus', async () => {
    const [one, two] = [await open(), await open()]
    const heard = vi.fn()
    two.drafts.onDraft('s', heard)
    one.type('s', 'hello')
    expect(heard).toHaveBeenCalledExactlyOnceWith('hello', false)
    two.type('s', 'hello there')
    expect(heard).toHaveBeenCalledOnce()
    two.drafts.writeDraft('s', 'from the library')
    expect(heard).toHaveBeenLastCalledWith('from the library', true)
  })

  it('text given back goes under what the person had typed', async () => {
    const { drafts } = await open()
    drafts.keepDraft('s', 'half a thought')
    drafts.addToDraft('s', 'the old message')
    expect(drafts.readDraft('s')).toBe('half a thought\n\nthe old message')
  })

  it('another person, or another organization, has their own', async () => {
    const one = await open(person('ana'))
    one.type('s', 'private salary numbers')
    one.drafts.stash('parked')
    one.signIn({ status: 'signed-out' })
    expect(one.drafts.readDraft('s')).toBe('')
    one.signIn(person('bob'))
    expect([one.drafts.readDraft('s'), one.drafts.stashed()]).toEqual(['', []])
    one.signIn(person('ana', 'beta'))
    expect(one.drafts.readDraft('s')).toBe('')
    one.signIn(person('ana'))
    expect([one.drafts.readDraft('s'), one.drafts.stashed()[0]?.text]).toEqual(['private salary numbers', 'parked'])
  })

  it('what somebody kept without an account is theirs once they sign in', async () => {
    const none: AuthState = { status: 'signed-out', none: true }
    const before = await open(person('ana'))
    before.type('home', 'mine from before')
    before.signIn({ status: 'signed-out' })
    before.signIn(none)
    before.type('home', 'typed without an account')
    before.type('s1', 'half a message')
    before.put('s1', 400)
    before.signIn(person('ana'))
    // Words that they had already stay, and the others wait where they were.
    expect([before.drafts.readDraft('home'), before.drafts.readDraft('s1'), before.width.getState().s1]).toEqual(['mine from before', 'half a message', 400])
    before.signIn({ status: 'signed-out' })
    before.signIn(none)
    // Words move, so that none of them is sent twice. The rest is in both.
    expect([before.drafts.readDraft('home'), before.drafts.readDraft('s1'), before.width.getState().s1]).toEqual(['typed without an account', '', 400])
    // From one person to the next nothing comes along, whatever was between.
    before.signIn(person('ana'))
    before.type('s2', 'private')
    before.signIn({ status: 'signed-out', expired: true })
    before.signIn(person('bob'))
    expect(before.drafts.readDraft('s2')).toBe('')
  })

  it('words typed before the app finds nobody signed in go to the person who was here last, and to nobody else', async () => {
    const out = { status: 'signed-out' } as AuthState
    const early = async () => {
      const next = await open({ status: 'checking' })
      next.type('home', 'typed at once')
      next.signIn(out)
      expect(next.drafts.readDraft('home')).toBe('')
      return next
    }
    // Nobody was here before: it is not known whose they are.
    const unknown = await early()
    unknown.signIn(person('ana'))
    expect(unknown.drafts.readDraft('home')).toBe('')
    const same = await early()
    expect([...disk.values()].join()).not.toContain('typed at once')
    same.signIn(person('ana'))
    expect(same.drafts.readDraft('home')).toBe('typed at once')
    same.type('home', '')
    // Another person signs in, and then the one before: neither gets them.
    const other = await early()
    other.signIn(person('bo'))
    expect(other.drafts.readDraft('home')).toBe('')
    other.signIn(out)
    other.signIn(person('ana'))
    expect(other.drafts.readDraft('home')).toBe('')
  })
  it('words typed before the app knows who the person is stay, after the ones they had', async () => {
    const before = await open()
    before.type('home', 'from yesterday')
    const next = await open({ status: 'checking' })
    next.type('home', 'typed at once')
    next.type('s1', 'half a message')
    expect(next.drafts.readDraft('home')).toBe('typed at once')
    next.signIn(person('ana'))
    expect([next.drafts.readDraft('home'), next.drafts.readDraft('s1')]).toEqual(['from yesterday\n\ntyped at once', 'half a message'])
    await new Promise((done) => setTimeout(done, 450))
    expect((await open()).drafts.readDraft('s1')).toBe('half a message')
  })

  it('words typed before a sign-in is asked for go to nobody else', async () => {
    const one = await open({ status: 'checking' })
    one.type('home', 'mine')
    one.signIn({ status: 'signed-out', expired: true })
    one.signIn(person('bob'))
    expect(one.drafts.readDraft('home')).toBe('')
    expect([...disk.keys()]).toEqual(['nexus.last-person'])
  })

  it('keeps nothing while the person cannot be told apart from another', async () => {
    const one = await open(person(undefined))
    one.type('s', 'mine')
    one.put('s', 1)
    expect(one.drafts.readDraft('s')).toBe('mine')
    expect(disk.size).toBe(0)
  })

  it('an administrator who turned off saving: words stay in memory, and older ones go', async () => {
    ;(await open()).type('old', 'typed last week')
    saving = false
    const one = await open()
    one.type('s', 'typed now')
    one.put('s', 5)
    expect(one.drafts.readDraft('s')).toBe('typed now')
    expect([...disk].filter(([key]) => key !== 'nexus.last-person').map(([, value]) => value)).toEqual(['5'])
  })

  it('gives what earlier versions kept for the whole device to the first person known, once', async () => {
    disk.set('nexus.sidebar.folds', '["p1"]')
    const one = await open({ status: 'signed-out' })
    expect([one.folds.getState(), disk.has('nexus.sidebar.folds')]).toEqual([{}, true])
    one.signIn(person('ana'))
    expect([one.folds.getState(), disk.has('nexus.sidebar.folds')]).toEqual([{ open: ['p1'] }, false])
    one.signIn(person('ben'))
    expect(one.folds.getState()).toEqual({})
    one.signIn(person('ana'))
    expect(one.folds.getState()).toEqual({ open: ['p1'] })
  })

  it('drops what is about a session that the person deleted here, and of nobody else', async () => {
    const first = await open(person('ben'))
    first.type('gone', 'theirs')
    first.signIn(person('ana'))
    for (const id of ['gone', 'here', 'home']) first.type(id, id)
    first.put('gone', 1)
    first.dropAbout('gone')
    const next = await open()
    expect(['gone', 'here', 'home'].map(next.drafts.readDraft)).toEqual(['', 'here', 'home'])
    expect(next.width.getState()).toEqual({})
    next.signIn(person('ben'))
    expect(next.drafts.readDraft('gone')).toBe('theirs')
  })
})

describe('incognito', () => {
  it('writes no words of an incognito chat or session, and forgets what an earlier write left', async () => {
    const one = await open()
    one.type('home', 'kept before')
    const incognito = await import('./incognito')
    incognito.setIncognito(true)
    one.type('home', 'typed in incognito')
    one.type(incognito.CHAT_BOX, 'a private chat')
    incognito.holdPrivate('s9')
    one.type('s9', 'a private session')
    one.type('s1', 'an ordinary session')
    const written = [...disk.values()].join()
    expect(written).not.toMatch(/kept before|in incognito|private/)
    expect(written).toContain('an ordinary session')
    // This window still has them, as typed.
    expect(one.drafts.readDraft('home')).toBe('typed in incognito')
  })
})

describe('the stash', () => {
  it('holds twenty, the newest first, and gives one back for what is typed', async () => {
    const { drafts } = await open()
    for (let at = 0; at < 22; at++) drafts.stash(`note ${at}`)
    expect(drafts.stashed().map(({ text }) => text)).toEqual(Array.from({ length: 20 }, (_, at) => `note ${21 - at}`))
    drafts.keepDraft('s', 'typed')
    drafts.restoreStashed('s', drafts.stashed()[1]!.id)
    expect(drafts.readDraft('s')).toBe('note 20')
    expect(drafts.stashed()[0]!.text).toBe('typed')
  })
})

describe('before the page leaves the app for good', () => {
  const leave = async () => (await import('@/services/leaving')).writeDown()

  it('writes what was just typed, and names only the words that do not fit', async () => {
    const { drafts } = await open()
    drafts.keepDraft('s1', 'fits')
    expect(await leave()).toEqual([])
    expect([...disk.values()]).toContain('"fits"')
    room = 20
    drafts.keepDraft('s2', 'more than there is room for')
    drafts.keepDraft('s1', 'fits too')
    expect(await leave()).toEqual([{ name: 'An unsent message', text: 'more than there is room for' }])
    expect([...disk.values()]).toContain('"fits too"')
    room = Infinity
    expect(await leave()).toEqual([])
    expect([...disk.values()]).toContain('"more than there is room for"')
  })

  it('a window leaves the words that another one wrote since as they are', async () => {
    const one = await open()
    one.type('s1', 'older')
    const writeOne = (await import('@/services/leaving')).writeDown
    const two = await open()
    two.type('s1', 'newer')
    await writeOne()
    expect([...disk.values()]).toContain('"newer"')
  })

  it('words of the person before are not shown to the next', async () => {
    const one = await open()
    room = 0
    one.type('s1', 'words of ana')
    one.signIn(person('bo'))
    expect(await leave()).toEqual([])
  })
})

it('erases unreadable old drafts as well when local saving is disabled', async () => {
  const first = await open()
  first.type('old', 'private')
  const key = [...disk.keys()].find((key) => key.endsWith('/draft/old'))!
  disk.set(key, '"incomplete')
  saving = false
  await open()
  expect(disk.has(key)).toBe(false)
})
