import { beforeEach, describe, expect, it, vi } from 'vitest'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'
import type { StoredEvent } from '@shared/nexus-kit/protocol/types'

const server = vi.hoisted(() => ({ calls: [] as { name: string; key: string; delivery?: string }[], features: [] as string[], answers: {} as Record<string, () => Promise<unknown>>, keys: 0, up: [] as ((status: { kind: string }) => void)[] }))
vi.mock('@/services/core', () => ({
  reconnectCore: () => {},
  newKey: () => `k${++server.keys}`,
  core: () => ({
    hello: () => ({ features: server.features }),
    request: (name: string, args: { idempotencyKey: string; delivery?: string }) => (server.calls.push({ name, key: args.idempotencyKey, delivery: args.delivery }), server.answers[name]?.() ?? Promise.resolve({ turn: 't1', queued: false })),
    statusChanges: (listener: (status: { kind: string }) => void) => (server.up.push(listener), listener({ kind: 'waiting' }), () => (server.up = server.up.filter((one) => one !== listener))),
  }),
}))
vi.mock('./lists', () => ({ knownSession: (id: string) => (id === 'gone' ? undefined : { server: 'cloud', row: { state: 'running', where: { kind: 'cloud' } } }) }))
vi.mock('./sidebar', () => ({ sessionOf: () => 's' }))

const { arrived, cameBack, discardMessage, post, seesStopped, retryMessage, sendHeld, takeBack, unsentOf, useGoing, useMustWait, useOutbox, withoutGoing } = await import('./outbox')
const { setAuth } = await import('../account')
const { stop } = await import('./stopHold')
const { readDraft } = await import('../drafts')
const { useNotices } = await import('../notices')
const lost = () => Promise.reject(new CallError('timedOut', 'No answer in time.'))
const refused = () => Promise.reject(new CallError('refused', 'Not now.'))
const said = (seq: number, text: string, turn?: string) => ({ seq, at: new Date(1_000_000).toISOString(), turn, event: { kind: 'user', text } }) as StoredEvent
const states = () => unsentOf('s').map(([, one]) => one.state)

beforeEach(() => {
  for (const id of Object.keys(useOutbox.getState())) useOutbox.put(id, undefined)
  useGoing.setState({ all: [] })
  server.calls = []
  server.answers = {}
  server.features = []
  server.up = []
})

describe('a message for the turn under way', () => {
  const queued = () => Promise.resolve({ turn: 'q1', queued: true })
  const waiting = [{ turn: 'q0', text: 'before' }, { turn: 'q1', text: 'hello' }]

  it('goes from the queue into the turn, and does not show as waiting on its way', async () => {
    let shown: readonly unknown[] = []
    server.answers.sendSessionMessage = queued
    server.answers.changeQueuedMessage = () => ((shown = withoutGoing('s', waiting)), Promise.resolve({}))
    await post('s', 'hello', { now: true })
    expect(server.calls.map(({ name }) => name)).toEqual(['sendSessionMessage', 'changeQueuedMessage'])
    expect(shown).toEqual([waiting[0]])
    expect(withoutGoing('other', waiting)).toBe(waiting)
  })

  it('waits as the others do when a Stop came before the server had it', async () => {
    server.answers.sendSessionMessage = () => (void stop('s'), queued())
    await post('s', 'hello', { now: true })
    expect(server.calls.map(({ name }) => name)).not.toContain('changeQueuedMessage')
    expect(withoutGoing('s', waiting)).toBe(waiting)
  })

  it('shows as waiting again when the agent cannot take it', async () => {
    server.answers.sendSessionMessage = queued
    server.answers.changeQueuedMessage = refused
    await post('s', 'hello', { now: true })
    expect(withoutGoing('s', waiting)).toBe(waiting)
  })
})

describe('a press that asks to go on with a cut turn', () => {
  it('is sent as any message', async () => {
    await post('s', 'go on', { goesOn: true })
    expect(server.calls.map(({ name }) => name)).toEqual(['sendSessionMessage'])
  })

  it('is taken back when the engine went on by itself first, and nothing of it is left', async () => {
    server.answers.sendSessionMessage = () => Promise.resolve({ turn: 'q1', queued: true })
    expect(await post('s', 'go on', { goesOn: true })).toBe('sent')
    expect(server.calls.map(({ name }) => name)).toEqual(['sendSessionMessage', 'changeQueuedMessage'])
    expect(states()).toEqual([])
    // Its own turn began meanwhile: nobody can take it back, and nobody is told.
    server.answers.changeQueuedMessage = refused
    expect(await post('s', 'go on', { goesOn: true })).toBe('sent')
    expect(states()).toEqual([])
  })
})

describe('a server that takes the word for when a message is read', () => {
  const sent = () => server.calls.map(({ name, delivery }) => [name, delivery])
  beforeEach(() => void (server.features = ['messageDelivery']))

  it('gets one call, for the turn under way and for after it', async () => {
    await post('s', 'hello', { now: true })
    await post('s', 'later')
    expect(sent()).toEqual([['sendSessionMessage', 'steer'], ['sendSessionMessage', 'wait']])
  })

  it('says of an agent that cannot take it: it waits, and nothing is asked again', async () => {
    server.answers.sendSessionMessage = () => Promise.resolve({ turn: 'q7', queued: true })
    await post('s', 'hello', { now: true })
    expect(sent()).toEqual([['sendSessionMessage', 'steer']])
    expect(useMustWait.getState().q7).toBe(true)
    expect(withoutGoing('s', [{ turn: 'q7', text: 'hello' }])).toHaveLength(1)
  })

  it('does not blame the agent for a message that a Stop keeps', async () => {
    server.answers.sendSessionMessage = () => (void stop('s'), Promise.resolve({ turn: 'q8', queued: true }))
    await post('s', 'hello', { now: true })
    expect(useMustWait.getState().q8).toBeUndefined()
  })

  it('gets the same call again with the same key, also before it said hello', async () => {
    server.answers.sendSessionMessage = lost
    await post('s', 'hello', { now: true })
    server.answers = {}
    server.features = []
    retryMessage(unsentOf('s')[0]![0])
    await vi.waitFor(() => expect(sent()).toEqual([['sendSessionMessage', 'steer'], ['sendSessionMessage', 'steer']]))
    expect(new Set(server.calls.map(({ key }) => key)).size).toBe(1)
  })

  it('that is older hears no such word', async () => {
    server.features = []
    await post('s', 'hello')
    expect(sent()).toEqual([['sendSessionMessage', undefined]])
  })
})

describe('a message on its way', () => {
  it('stays when it is refused, and a new try is a new message', async () => {
    server.answers.sendSessionMessage = refused
    await post('s', 'hello')
    expect(states()).toEqual(['failed'])
    server.answers = {}
    retryMessage(unsentOf('s')[0]![0])
    await vi.waitFor(() => expect(states()).toEqual(['sent']))
    expect(new Set(server.calls.map(({ key }) => key)).size).toBe(2)
  })

  it('goes again by itself with the same key when the connection is back', async () => {
    server.answers.sendSessionMessage = lost
    await post('s', 'hello')
    expect(states()).toEqual(['unanswered'])
    server.answers = {}
    server.up.forEach((tell) => tell({ kind: 'up' }))
    await vi.waitFor(() => expect(states()).toEqual(['sent']))
    expect(server.calls).toHaveLength(2)
    expect(server.calls[0]!.key).toBe(server.calls[1]!.key)
  })

  it('that the person tries again after an hour goes again by itself too', async () => {
    server.answers.sendSessionMessage = lost
    await post('s', 'hello')
    const [id, one] = unsentOf('s')[0]!
    useOutbox.put(id, { ...one, at: Date.now() - 60 * 60_000 })
    retryMessage(id)
    await vi.waitFor(() => expect(server.calls).toHaveLength(2))
    await vi.waitFor(() => expect(states()).toEqual(['unanswered']))
    server.answers = {}
    server.up.forEach((tell) => tell({ kind: 'up' }))
    await vi.waitFor(() => expect(states()).toEqual(['sent']))
  })

  it('says so when the person is somewhere else', async () => {
    server.answers.sendSessionMessage = refused
    await post('other', 'hello')
    expect(useNotices.getState().at(-1)).toMatchObject({ title: "A message wasn't sent", description: 'hello' })
  })

  it('gives the words back when the session is gone', async () => {
    expect(await post('gone', 'hello')).toBe('refused')
    expect(cameBack('gone').map(([, { text }]) => text)).toEqual(['hello'])
  })
})

describe('a message behind one without an answer', () => {
  const texts = () => server.calls.filter(({ name }) => name === 'sendSessionMessage').map(({ key }) => key)
  const settled = () => new Promise((done) => setTimeout(done, 20))
  const back = () => {
    server.answers.sendSessionMessage = () => Promise.resolve({ turn: 't1', queued: false })
    for (const tell of [...server.up]) tell({ kind: 'up' })
  }
  /** The calls so far. A busy computer takes its time. */
  const went = (...keys: string[]) => vi.waitFor(() => expect(texts()).toEqual(keys), 4_000)

  it('leaves this device after it, once each and in order', async () => {
    server.answers.sendSessionMessage = lost
    await post('s', 'one', { key: 'a' })
    expect([await post('s', 'two', { key: 'b' }), await post('s', 'three', { key: 'c' })]).toEqual(['waits', 'waits'])
    expect(texts()).toEqual(['a'])
    expect(states()).toEqual(['unanswered', 'held', 'held'])
    back()
    await went('a', 'a', 'b', 'c')
  })

  it('waits for the person when that one is refused, and follows what they choose', async () => {
    // Each has an id of its own, as in the app: the lock that keeps two windows from sending one lasts a second.
    for (const [id, choose] of [['b1', () => retryMessage('a')], ['b2', () => discardMessage('a')], ['b3', () => sendHeld('b3')]] as const) {
      for (const old of Object.keys(useOutbox.getState())) useOutbox.put(old, undefined)
      server.calls = []
      server.answers.sendSessionMessage = () => new Promise((_, no) => setTimeout(() => no(new CallError('refused', 'Not now.')), 5))
      const first = post('s', 'one', { key: 'a' })
      await post('s', 'two', { key: id })
      await first
      expect(states()).toEqual(['failed', 'held'])
      server.answers = {}
      choose()
      await vi.waitFor(() => expect(texts().at(-1)).toBe(id), 4_000)
      await settled()
      expect(texts().filter((key) => key === id)).toHaveLength(1)
    }
  })

  it('starts nothing by itself after a Stop, and follows the next message of the person', async () => {
    server.answers.sendSessionMessage = lost
    await post('s', 'one', { key: 'a' })
    await post('s', 'two', { key: 'd' })
    await stop('s')
    back()
    await settled()
    expect(texts()).toEqual(['a'])
    expect(states()).toEqual(['held', 'held'])
    await new Promise((done) => setTimeout(done, 5))
    await post('s', 'go on', { key: 'c' })
    await went('a', 'c', 'a', 'd')
  })

  it('that the server has all the same is there once', async () => {
    server.answers.sendSessionMessage = lost
    await post('s', 'one', { key: 'a', after: 5 })
    await stop('s')
    expect(states()).toEqual(['held'])
    const [, one] = unsentOf('s')[0]!
    expect(arrived(said(9, 'one'), [['a', one]])).toBe('a')
    seesStopped('s', [{ turn: 'x', text: 'two' }])
    expect(states()).toEqual(['held'])
    seesStopped('s', [{ turn: 'y', text: 'one' }])
    expect(states()).toEqual([])
  })

  it('is not taken for an older one with the same words', () =>
    expect(arrived(said(9, 'go on'), [['a', { session: 's', server: 'cloud', key: 'a', text: 'go on', attachments: [], at: 1, after: 5, state: 'held' }]])).toBeUndefined())
})

describe('a message that takes the place of another', () => {
  it('is dropped when the session cannot go back: nothing was cut', async () => {
    server.answers.rewindSession = refused
    expect(await post('s', 'better', { rewind: 4 })).toBe('refused')
    expect(states()).toEqual([])
    expect(server.calls.map(({ name }) => name)).toEqual(['rewindSession'])
  })

  it('is kept when a later try is refused: its words are nowhere else', async () => {
    server.answers.rewindSession = lost
    expect(await post('s', 'better', { rewind: 4 })).toBe('waits')
    server.answers.rewindSession = refused
    const [id] = unsentOf('s')[0]!
    retryMessage(id)
    await vi.waitFor(() => expect(unsentOf('s')[0]![1]).toMatchObject({ state: 'failed', text: 'better', error: 'Not now.' }))
    expect(takeBack(id)?.text).toBe('better')
    expect([readDraft('s'), states()]).toEqual(['better', []])
  })

  it('is kept when the send fails after the cut, and does not cut again', async () => {
    server.answers.sendSessionMessage = refused
    expect(await post('s', 'better', { rewind: 4 })).toBe('waits')
    server.answers = {}
    retryMessage(unsentOf('s')[0]![0])
    await vi.waitFor(() => expect(states()).toEqual(['sent']))
    expect(server.calls.map(({ name }) => name)).toEqual(['rewindSession', 'sendSessionMessage', 'sendSessionMessage'])
  })
})

describe('a message whose session is not there', () => {
  const notThere = () => Promise.reject(new CallError('refused', 'No session s.', { type: 'not_found', code: 'session_not_found', message: 'No session s.' }))
  const file = { id: 'f', name: 'a.csv', type: 'text/csv', size: 3, uploaded: { server: 'cloud' as const, session: 's', id: 'up', at: 1 } }

  it('waits for its message box with what was behind it, and nothing goes out again', async () => {
    let answer = () => {}
    server.answers.sendSessionMessage = () => new Promise<void>((done) => (answer = done)).then(notThere)
    const first = post('s', 'one', { attachments: ['up'], files: [file] })
    expect(await post('s', 'two')).toBe('waits')
    await vi.waitFor(() => expect(server.calls).toHaveLength(1))
    answer()
    await first
    expect(cameBack('s').map(([, { text, files }]) => [text, files?.length])).toEqual([['one', 1], ['two', undefined]])
    server.answers = {}
    setAuth({ status: 'signed-in', account: { gateway: 'https://gw', user: 'ana', org: 'acme', orgName: null, userName: null, email: null, avatar: null } })
    await new Promise((done) => setTimeout(done, 20))
    expect(server.calls).toHaveLength(1)
  })
})

describe('the event of a message', () => {
  const one = { session: 's', server: 'cloud' as const, key: 'k', text: 'go on', attachments: [], at: 1_000_000, after: 7 }
  it('is known by its turn, or by its words after it went out', () => {
    expect(arrived(said(9, 'go on', 't2'), [['a', { ...one, state: 'sent', turn: 't1' }]])).toBeUndefined()
    expect(arrived(said(9, 'go on', 't1'), [['a', { ...one, state: 'sent', turn: 't1' }]])).toBe('a')
    expect(arrived(said(7, 'go on'), [['a', { ...one, state: 'sending' }]])).toBeUndefined()
    expect(arrived(said(8, "go on\n\nAttached files (on this session's computer):\n- \"a\": \"/a\""), [['a', { ...one, state: 'unanswered' }]])).toBe('a')
  })
  it('of one that joined the turn under way names that turn', () => {
    expect(arrived(said(9, 'go on', 'running'), [['a', { ...one, now: true, state: 'sent', turn: 't1' }]])).toBe('a')
    expect(arrived(said(9, 'something else', 'running'), [['a', { ...one, now: true, state: 'sent', turn: 't1' }]])).toBeUndefined()
  })
  it('of Nexus is known by its key in every tab, wherever it stands there', () => {
    const asked = { ...one, server: 'nexus' as const, key: 'a-1', state: 'sending' as const, after: 20 }
    expect(arrived(said(4, 'go on', 't_a1'), [['a', asked]])).toBe('a')
    expect(arrived(said(4, 'go on', 't_b2'), [['a', asked]])).toBeUndefined()
    // It showed as not sent, and has arrived after all.
    expect(arrived(said(4, 'go on', 't_a1'), [['a', { ...asked, state: 'failed' }]])).toBe('a')
    // This tab read the answer before it heard who asked.
    expect(arrived({ ...said(4, 'go on', 'k2'), at: new Date(one.at).toISOString() }, [['a', asked]])).toBe('a')
    expect(arrived({ ...said(4, 'go on', 'k2'), at: new Date(one.at - 60_000).toISOString() }, [['a', asked]])).toBeUndefined()
  })
  it('is not that of a refused one', () => expect(arrived(said(9, 'go on'), [['a', { ...one, state: 'failed' }]])).toBeUndefined())
})
