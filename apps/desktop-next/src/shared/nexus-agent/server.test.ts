import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { type Book, EMPTY } from './book'
import type { AgentAnswer, AskOptions } from './call'
import type { NexusCard } from './cards'
import { NexusServer } from './server'

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Any = any
const START = Date.parse('2026-12-24T10:00:00Z')
const CARD = `card_${'a'.repeat(32)}`
const NEXT = `card_${'b'.repeat(32)}`
const HOLD = `hold_${'c'.repeat(32)}`

const waiting = (more: Record<string, unknown> = {}) => ({
  kind: 'pending_action', card: CARD, approveUrl: 'https://nexus.inc/approve/x', inChat: 'approve-or-decline', expiresAt: '2026-12-24T10:30:00Z',
  write: { connector: 'gmail', operation: 'send', summary: 'Email Ana', arguments: { to: ['ana@acme.test'], body: 'Hi' }, effect: 'reversible' },
  asks: { tier: 'asks-first', to: ['ana@acme.test'], newTo: ['ana@acme.test'], text: 'Hi', always: true }, edit: [{ name: 'body', label: 'Message', kind: 'lines', required: true }], ...more,
})

/** The agent service, as far as these tests need it. `many`: it keeps a list. */
function service(many = false) {
  const kept = new Map<string, { role: string; text: string; at: string; key?: string; messages?: unknown[] }[]>()
  const calls: { method: string; path: string; body: Record<string, unknown>; key?: string }[] = []
  let kept1: string | undefined
  const it = {
    kept, calls, many,
    /** What arrived and has no answer. Undefined: a service from before it kept keys. */
    unanswered: undefined as { role: 'user'; text: string; at: string; key: string; state: 'running' | 'unanswered' }[] | undefined,
    messages: [{ kind: 'answer', text: 'Hello there', model: 'opus', costUsd: 0.01 }] as unknown[],
    /** Answers the next question by hand. */
    ask: undefined as ((options: AskOptions) => Promise<AgentAnswer>) | undefined,
    other: {} as Record<string, AgentAnswer>,
    keep: { read: () => kept1, write: (id: string | undefined) => void (kept1 = id) },
    async call(method: string, path: string, body?: unknown, options: AskOptions = {}): Promise<AgentAnswer> {
      const said = (body ?? {}) as Record<string, unknown>
      calls.push({ method, path, body: said, key: options.key })
      const own = it.other[`${method} ${path}`]
      if (own) return own
      if (path.startsWith('/agent/conversations?')) return it.many ? { status: 200, body: { conversations: [...kept].map(([id, turns]) => ({ id, title: `About ${turns[0]?.text}`, updatedAt: turns.at(-1)?.at })), next: null } } : { status: 404, body: { error: 'not_found' } }
      if (path === '/agent/ask') {
        const { ask } = it
        it.ask = undefined
        if (ask) return ask(options)
        const id = String(said.conversation)
        const at = new Date(Date.now()).toISOString()
        kept.set(id, [...(kept.get(id) ?? []), { role: 'user', text: String(said.message), at, ...(it.unanswered && { key: options.key }) }, { role: 'assistant', text: 'Hello there', at, messages: it.messages }])
        options.onEvent?.('started', { conversation: id })
        options.onEvent?.('step', { line: 'Reading your mail' })
        options.onEvent?.('text', { delta: 'Hello ' })
        options.onEvent?.('text', { delta: 'there' })
        options.onEvent?.('done', { conversation: id, messages: it.messages })
        return { status: 200, body: null }
      }
      const turns = kept.get(path.split('/').pop()!)
      if (method === 'GET') return turns ? { status: 200, body: { displayTurns: turns, ...(it.unanswered && { unanswered: it.unanswered }) } } : { status: 404, body: { error: 'not_found' } }
      return { status: 200, body: {} }
    },
  }
  return it
}
type Service = ReturnType<typeof service>

/** What the tabs of one browser share. `tab()` is the book as one tab has it. */
function shelf() {
  let pages = EMPTY
  const claimed = new Map<string, object>()
  const tabs = new Map<object, () => void>()
  return {
    pages: () => pages,
    tab(): Book {
      const me = {}
      return {
        read: () => pages,
        async change(next) {
          pages = JSON.parse(JSON.stringify(next(pages)))
          for (const [tab, listener] of tabs) if (tab !== me) listener()
        },
        claim: async (key) => ((claimed.get(key) ?? (claimed.set(key, me), me)) === me ? () => void claimed.delete(key) : undefined),
        heard: (listener) => void tabs.set(me, listener),
      }
    },
  }
}

let servers: NexusServer[] = []
async function open(from: Service, texts?: boolean, book?: Book) {
  const server = new NexusServer({ call: from.call, keep: from.keep, texts, book })
  servers.push(server)
  const frames: Any[] = []
  const link = server.connect((text) => frames.push(JSON.parse(text)), () => {})
  link.receive(JSON.stringify({ hello: { protocol: 2, client: { name: 'test', version: '1' } } }))
  let next = 1
  const call = async (name: string, args: object = {}) => {
    const id = next++
    link.receive(JSON.stringify({ id, call: name, args: { idempotencyKey: `key${id}`, ...args } }))
    await vi.advanceTimersByTimeAsync(0)
    const found = frames.find((frame) => frame.id === id)
    return (found?.ok ?? found?.error) as Any
  }
  const events = async (session: string) => ((await call('listSessionEvents', { session, limit: 1000 })).events as { event: Any }[]).map(({ event }) => event)
  const cards = async (session: string) => {
    const last = new Map<string, NexusCard>()
    for (const event of await events(session)) if (event.kind === 'nexusCard') last.set(event.id, event.card)
    return last
  }
  await vi.advanceTimersByTimeAsync(0)
  return { server, frames, call, events, cards, pushed: (event: string) => frames.filter((frame) => frame.event === event).map(({ payload }) => payload) }
}
const start = async (app: Awaited<ReturnType<typeof open>>, text = 'Hi') => ((await app.call('createSession', { text, project: '' })).row.id as string)

beforeEach(() => void vi.useFakeTimers({ now: START }))
afterEach(() => {
  servers.forEach((one) => one.end())
  servers = []
  vi.useRealTimers()
})

describe('a question and its answer', () => {
  it('a command and a name go beside the words, also from a message that waited', async () => {
    const from = service()
    from.other['GET /agent/context'] = { status: 200, body: { items: [{ kind: 'person', id: 'p1', label: 'Kim Lee' }] } }
    const app = await open(from)
    const id = await start(app, '/watch the plan of @Kim Lee')
    const asked = () => from.calls.filter(({ path }) => path === '/agent/ask').map(({ body }) => body)
    expect(asked()[0]).toMatchObject({ message: 'the plan of @Kim Lee', skill: 'watch', context: [{ kind: 'person', id: 'p1' }] })
    expect((await app.events(id))[0].text).toBe('/watch the plan of @Kim Lee')
    let done!: (answer: AgentAnswer) => void
    from.ask = () => new Promise((resolve) => (done = resolve))
    await app.call('sendSessionMessage', { session: id, text: 'Hi' })
    await app.call('sendSessionMessage', { session: id, text: 'Ask @Kim Lee' })
    done({ status: 200, body: { messages: from.messages } })
    await vi.advanceTimersByTimeAsync(10)
    expect(asked().at(-1)).toMatchObject({ message: 'Ask @Kim Lee', context: [{ kind: 'person', id: 'p1' }] })
    expect(await app.call('sendSessionMessage', { session: id, text: '/remember' })).toMatchObject({ code: 'message_unclear' })
  })

  it('a name that could not be looked up goes as a word', async () => {
    const from = service()
    from.other['GET /agent/context'] = { status: 503, body: {} }
    const app = await open(from)
    await start(app, 'Ask @Kim')
    expect(from.calls.find(({ path }) => path === '/agent/ask')!.body).toEqual({ message: 'Ask @Kim', conversation: expect.any(String), stream: true, surface: 'desktop' })
  })

  it('says that this app can open Messages, so that Nexus may prepare a text', async () => {
    const from = service()
    await start(await open(from, true), 'Text Ana')
    expect(from.calls.find(({ path }) => path === '/agent/ask')!.body).toMatchObject({ texts: true })
  })

  it('is a turn of a session: the words, the steps, the text and its end', async () => {
    const from = service()
    const app = await open(from)
    await app.call('watchSessions')
    const id = await start(app)
    expect((await app.events(id)).map(({ kind }) => kind)).toEqual(['user', 'turnStart', 'tool', 'toolResult', 'text', 'usage', 'turnEnd'])
    const { row } = await app.call('getSession', { session: id })
    expect(row).toMatchObject({ agent: 'nexus', kind: 'chat', title: 'Hi', busy: false, openPrompts: 0, where: { kind: 'cloud' } })
    expect(app.pushed('sessionsChanged').at(-1).rows[0].id).toBe(id)
  })

  it('keeps the card of a voice call after what was said in it, and no other card', async () => {
    const app = await open(service())
    const id = await start(app)
    const card = { kind: 'voiceCall', startedAt: START, length: '40 s', line: '40 s · 1 question', acted: false, done: ['Asked: Hi'], turns: [{ who: 'you', text: 'Hi' }] }
    expect(await app.call('addSessionCard', { session: id, card })).toEqual({})
    expect((await app.events(id)).at(-1)).toEqual(card)
    expect(await app.call('addSessionCard', { session: id, card: { kind: 'receipt', amount: '5' } })).toMatchObject({ code: 'not_supported' })
    expect((await app.events(id)).at(-1)).toEqual(card)
  })

  it('streams under the id that the finished text has', async () => {
    const app = await open(service())
    const id = await start(app)
    await app.call('watchSession', { session: id, after: 0 })
    await app.call('sendSessionMessage', { session: id, text: 'More' })
    const deltas = app.pushed('sessionDelta')
    expect(deltas.map(({ delta }) => delta.text).join('')).toBe('Hello there')
    expect((await app.events(id)).filter(({ kind }) => kind === 'text').at(-1).id).toBe(deltas[0].delta.id)
  })

  it('a refusal is the answer to the send, and leaves no empty session', async () => {
    const from = service()
    const app = await open(from)
    from.ask = async () => ({ status: 409, body: { error: 'paused', detail: 'Nexus is paused.' } })
    expect(await app.call('createSession', { text: 'Hi' })).toMatchObject({ code: 'paused', message: 'Nexus is paused.' })
    expect((await app.call('listSessions')).rows).toEqual([])
  })

  it('the same key is one question, also after a drop', async () => {
    const from = service()
    const app = await open(from)
    const id = await start(app)
    await app.call('sendSessionMessage', { session: id, text: 'Once', idempotencyKey: 'same' })
    await app.call('sendSessionMessage', { session: id, text: 'Once', idempotencyKey: 'same' })
    expect(from.calls.filter(({ path }) => path === '/agent/ask')).toHaveLength(2)
  })

  it('words that got no answer go out again with the same key', async () => {
    const from = service()
    const app = await open(from)
    const id = await start(app)
    from.ask = async () => ({ status: 0, body: null })
    expect((await app.call('sendSessionMessage', { session: id, text: 'Again' })).message).toContain("couldn't be reached")
    await app.call('sendSessionMessage', { session: id, text: 'Again' })
    const [, first, second] = from.calls.filter(({ path }) => path === '/agent/ask')
    expect(second!.key).toBe(first!.key)
  })

  describe('a question that the service has already', () => {
    const repeated: Service['ask'] = async ({ onEvent }) => (onEvent!('error', { status: 409, error: 'repeated', detail: 'You already asked this.' }), { status: 200, body: null })
    const late: Service['ask'] = async (options) => (options.onEvent!('started', {}), repeated(options))
    const answer = (from: Service, id: string, question: string, text: string) => {
      const at = new Date(Date.now()).toISOString()
      from.kept.set(id, [...(from.kept.get(id) ?? []), { role: 'user', text: question, at }, { role: 'assistant', text, at }])
    }
    const words = (events: Any[]) => events.filter(({ kind }) => kind === 'user' || kind === 'text').map(({ text }) => text)
    const asks = (from: Service) => from.calls.filter(({ path }) => path === '/agent/ask')

    it.each([['at once', repeated], ['after it started', late]])('waits for its answer and shows both once, told %s', async (_, ask) => {
      const from = service()
      const app = await open(from)
      const id = await start(app)
      from.ask = async () => ({ status: 0, body: null })
      await app.call('sendSessionMessage', { session: id, text: 'Again' })
      from.ask = ask
      await app.call('sendSessionMessage', { session: id, text: 'Again' })
      await vi.advanceTimersByTimeAsync(20_000)
      expect((await app.call('getSession', { session: id })).row).toMatchObject({ busy: true, state: 'running' })
      answer(from, id, 'Again', 'Here it is')
      await vi.advanceTimersByTimeAsync(5_000)
      const events = await app.events(id)
      expect(words(events)).toEqual(['Hi', 'Hello there', 'Again', 'Here it is'])
      expect(events.at(-1)).toMatchObject({ kind: 'turnEnd', status: 'completed' })
      expect(asks(from)).toHaveLength(3)
      await app.call('sendSessionMessage', { session: id, text: 'Next' })
      expect(words(await app.events(id))).toEqual(['Hi', 'Hello there', 'Again', 'Here it is', 'Next', 'Hello there'])
    })

    it.each([['at once', repeated], ['after it started', late]])('adds nothing when the app was closed and the answer is there, told %s', async (_, ask) => {
      const from = service()
      const id = await start(await open(from))
      const app = await open(from)
      from.ask = ask
      expect(await app.call('sendSessionMessage', { session: id, text: 'Hi' })).not.toHaveProperty('code')
      await vi.advanceTimersByTimeAsync(10_000)
      expect(words(await app.events(id))).toEqual(['Hi', 'Hello there'])
      expect((await app.call('getSession', { session: id })).row).toMatchObject({ busy: false, state: 'running' })
    })

    it('does not take an earlier question with the same words for it', async () => {
      const from = service()
      const app = await open(from)
      const id = await start(app, 'Yes')
      from.ask = async () => ({ status: 0, body: null })
      await app.call('sendSessionMessage', { session: id, text: 'Yes' })
      from.ask = repeated
      await app.call('sendSessionMessage', { session: id, text: 'Yes' })
      await vi.advanceTimersByTimeAsync(5_000)
      expect((await app.call('getSession', { session: id })).row).toMatchObject({ busy: true })
      answer(from, id, 'Yes', 'The second')
      await vi.advanceTimersByTimeAsync(5_000)
      expect(words(await app.events(id))).toEqual(['Yes', 'Hello there', 'Yes', 'The second'])
    })

    it('says so when the answer never comes, and asks nothing by itself', async () => {
      const from = service()
      const app = await open(from)
      const id = await start(app)
      from.ask = repeated
      await app.call('sendSessionMessage', { session: id, text: 'Again' })
      await vi.advanceTimersByTimeAsync(140_000)
      expect((await app.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'error', error: expect.stringContaining('answer was lost') })
      expect(asks(from)).toHaveLength(2)
    })

    it('Stop ends the wait', async () => {
      const from = service()
      const app = await open(from)
      const id = await start(app)
      from.ask = repeated
      await app.call('sendSessionMessage', { session: id, text: 'Again' })
      await app.call('interruptSession', { session: id })
      expect((await app.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'interrupted' })
    })
  })

  it('an answer that breaks off keeps its words and says so', async () => {
    const from = service()
    const app = await open(from)
    from.ask = async ({ onEvent }) => (onEvent!('started', {}), onEvent!('text', { delta: 'Half an' }), { status: 0, body: null })
    const id = await start(app)
    expect((await app.call('getSession', { session: id })).row).toMatchObject({ busy: true })
    await vi.advanceTimersByTimeAsync(140_000)
    const events = await app.events(id)
    expect(events.find(({ kind }) => kind === 'text').text).toBe('Half an')
    expect(events.at(-1)).toMatchObject({ kind: 'turnEnd', status: 'error', error: expect.stringContaining('answer was lost') })
  })

  it('Stop keeps what streamed, and holds what waits', async () => {
    const from = service()
    const app = await open(from)
    from.ask = ({ onEvent, signal }) => {
      onEvent!('started', {})
      onEvent!('text', { delta: 'Half' })
      return new Promise((done) => signal!.addEventListener('abort', () => done({ status: 0, body: null })))
    }
    const id = await start(app)
    expect(await app.call('sendSessionMessage', { session: id, text: 'Next' })).toMatchObject({ queued: true })
    await app.call('interruptSession', { session: id })
    expect((await app.events(id)).slice(-2)).toMatchObject([{ kind: 'text', text: 'Half' }, { kind: 'turnEnd', status: 'interrupted' }])
    expect((await app.call('getSession', { session: id })).row).toMatchObject({ busy: false, queued: 1 })
  })

  it('what waits goes out after the answer', async () => {
    const from = service()
    const app = await open(from)
    let finish = () => {}
    from.ask = ({ onEvent }) => (onEvent!('started', {}), new Promise((done) => (finish = () => (onEvent!('done', { messages: from.messages }), done({ status: 200, body: null })))))
    const id = await start(app)
    await app.call('sendSessionMessage', { session: id, text: 'Next' })
    finish()
    await vi.advanceTimersByTimeAsync(0)
    expect((await app.events(id)).filter(({ kind }) => kind === 'user').map(({ text }) => text)).toEqual(['Hi', 'Next'])
  })
})

describe('a question is never lost and never asked twice', () => {
  const never: Service['ask'] = ({ onEvent }) => (onEvent!('started', {}), new Promise(() => {}))
  const answer = (from: Service, id: string, question: string, text: string) => {
    const at = new Date(Date.now()).toISOString()
    from.kept.set(id, [...(from.kept.get(id) ?? []), { role: 'user', text: question, at }, { role: 'assistant', text, at }])
  }
  const words = (events: Any[]) => events.filter(({ kind }) => kind === 'user' || kind === 'text').map(({ text }) => text)
  const asks = (from: Service) => from.calls.filter(({ path }) => path === '/agent/ask').map(({ body }) => body.message)
  const row = async (app: Awaited<ReturnType<typeof open>>, session: string) => (await app.call('getSession', { session })).row

  it.each([true, false])('a reload in the middle finds the question, and then its answer (the service keeps several: %s)', async (many) => {
    const from = service(many)
    const book = shelf()
    from.ask = never
    const before = await open(from, false, book.tab())
    const id = await start(before, 'What now?')
    before.server.end()
    const app = await open(from, false, book.tab())
    expect((await app.call('listSessions')).rows).toMatchObject([{ id, busy: true }])
    expect(words(await app.events(id))).toEqual(['What now?'])
    // The page's outbox sends what was on its way again.
    expect(await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'key1' })).toEqual({ turn: 't_key1', queued: false })
    await vi.advanceTimersByTimeAsync(20_000)
    answer(from, id, 'What now?', 'This')
    await vi.advanceTimersByTimeAsync(4_000)
    expect(words(await app.events(id))).toEqual(['What now?', 'This'])
    expect(await row(app, id)).toMatchObject({ busy: false, state: 'running' })
    expect(asks(from)).toEqual(['What now?'])
    expect(book.pages().sent).toEqual([])
  })

  it('an answer that came while the page was away: the message on its way is that question', async () => {
    const from = service()
    const book = shelf()
    from.ask = never
    const before = await open(from, false, book.tab())
    const id = await start(before, 'What now?')
    before.server.end()
    answer(from, id, 'What now?', 'This')
    const app = await open(from, false, book.tab())
    const events = await app.events(id)
    expect(words(events)).toEqual(['What now?', 'This'])
    expect(events.filter(({ kind }) => kind.startsWith('turn')).map(({ kind, turnId }) => [kind, turnId])).toEqual([['turnStart', 't_key1'], ['turnEnd', 't_key1']])
    expect(await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'key1' })).toEqual({ turn: 't_key1', queued: false })
    expect(words(await app.events(id))).toEqual(['What now?', 'This'])
    expect(asks(from)).toEqual(['What now?'])
  })

  it('no answer ever: it says that it is not known, keeps the words over a reload, and sends nothing', async () => {
    const from = service()
    const book = shelf()
    from.ask = never
    const before = await open(from, false, book.tab())
    const id = await start(before, 'What now?')
    await before.call('sendSessionMessage', { session: id, text: 'And then?' })
    before.server.end()
    const app = await open(from, false, book.tab())
    await vi.advanceTimersByTimeAsync(140_000)
    const again = await open(from, false, book.tab())
    for (const one of [app, again]) {
      const events = await one.events(id)
      expect(words(events)).toEqual(['What now?'])
      expect(events.at(-1)).toMatchObject({ kind: 'turnEnd', status: 'error', error: expect.stringContaining('not known') })
      expect(await row(one, id)).toMatchObject({ busy: false, queued: 1, state: 'failed' })
    }
    expect(book.pages().waiting[id]).toMatchObject([{ text: 'And then?', held: true }])
    expect(asks(from)).toEqual(['What now?'])
  })

  it('a sleep breaks the answer off: it is there after it', async () => {
    const from = service()
    let broke!: (answer: AgentAnswer) => void
    from.ask = ({ onEvent }) => (onEvent!('started', {}), onEvent!('text', { delta: 'Th' }), new Promise((done) => (broke = done)))
    const app = await open(from)
    const id = await start(app, 'What now?')
    answer(from, id, 'What now?', 'This')
    vi.setSystemTime(START + 60 * 60_000)
    broke({ status: 0, body: null })
    await vi.advanceTimersByTimeAsync(10)
    expect(words(await app.events(id))).toEqual(['What now?', 'This'])
    expect((await app.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'completed' })
    expect(asks(from)).toEqual(['What now?'])
  })

  it('two tabs show the same turn, and what waits goes out once', async () => {
    const from = service()
    const book = shelf()
    let finish!: () => void
    const one = await open(from, false, book.tab())
    const id = await start(one, 'First')
    from.ask = ({ onEvent }) => (onEvent!('started', {}), new Promise((done) => (finish = () => (answer(from, id, 'What now?', 'This'), onEvent!('done', { messages: [{ kind: 'answer', text: 'This' }] }), done({ status: 200, body: null })))))
    const two = await open(from, false, book.tab())
    await one.call('sendSessionMessage', { session: id, text: 'What now?' })
    await vi.advanceTimersByTimeAsync(10)
    expect(await row(two, id)).toMatchObject({ busy: true })
    await two.call('sendSessionMessage', { session: id, text: 'And then?', idempotencyKey: 'other' })
    await vi.advanceTimersByTimeAsync(10)
    expect(await row(one, id)).toMatchObject({ busy: true, queued: 1 })
    finish()
    await vi.advanceTimersByTimeAsync(10_000)
    expect(asks(from)).toEqual(['First', 'What now?', 'And then?'])
    for (const tab of [one, two]) {
      expect(words(await tab.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This', 'And then?', 'Hello there'])
      expect(await row(tab, id)).toMatchObject({ busy: false, queued: 0 })
    }
    expect(book.pages()).toEqual(EMPTY)
  })

  /** A tab that hears of the others late, as in Safari's engine on a busy computer. */
  function lateTab(book: ReturnType<typeof shelf>) {
    const tab = book.tab()
    let old: ReturnType<Book['read']> | undefined
    let listener = () => {}
    return {
      book: { ...tab, read: () => old ?? tab.read(), heard: (heard) => ((listener = heard), tab.heard(() => void (old ?? heard()))) } as Book,
      deaf: () => void (old = tab.read()),
      /** It hears now, of what the book was then. */
      hears: (pages?: ReturnType<Book['read']>) => ((old = pages), listener()),
    }
  }

  it('a tab that reads the answer before it hears of the question shows both once', async () => {
    const from = service(true)
    const book = shelf()
    const one = await open(from, false, book.tab())
    const id = await start(one, 'First')
    const late = lateTab(book)
    const two = await open(from, false, late.book)
    await two.events(id)
    late.hears()
    late.deaf()
    let finish!: () => void
    from.ask = ({ onEvent }) => (onEvent!('started', {}), new Promise((done) => (finish = () => (answer(from, id, 'What now?', 'This'), onEvent!('done', { messages: [{ kind: 'answer', text: 'This' }] }), done({ status: 200, body: null })))))
    await vi.advanceTimersByTimeAsync(5_000)
    await one.call('sendSessionMessage', { session: id, text: 'What now?' })
    const then = book.pages()
    expect(then.sent).toHaveLength(1)
    finish()
    await vi.advanceTimersByTimeAsync(10)
    await two.call('listSessions')
    await vi.advanceTimersByTimeAsync(10)
    late.hears(then)
    await vi.advanceTimersByTimeAsync(10)
    late.hears()
    await vi.advanceTimersByTimeAsync(10)
    expect(words(await two.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This'])
    expect(await row(two, id)).toMatchObject({ busy: false })
  })

  it('a tab that hears of a question only when its answer is there shows both at once', async () => {
    const from = service()
    const book = shelf()
    const one = await open(from, false, book.tab())
    const id = await start(one, 'First')
    const late = lateTab(book)
    const two = await open(from, false, late.book)
    await two.call('watchSession', { session: id })
    late.hears()
    late.deaf()
    await one.call('sendSessionMessage', { session: id, text: 'What now?' })
    await vi.advanceTimersByTimeAsync(10)
    late.hears()
    await vi.advanceTimersByTimeAsync(10)
    expect(words(await two.events(id))).toEqual(['First', 'Hello there', 'What now?', 'Hello there'])
  })

  it('a waiting message that breaks off right after an answer does not show that answer again', async () => {
    const from = service()
    const slow: { hold?: Promise<void> } = {}
    let go!: () => void
    const app = await open({ ...from, call: async (method, path, ...more) => (method === 'GET' && slow.hold && (await slow.hold), from.call(method, path, ...more)) }, false, shelf().tab())
    const id = await start(app, 'First')
    let finish!: () => void
    from.ask = ({ onEvent }) => (onEvent!('started', {}), new Promise((done) => (finish = () => (answer(from, id, 'What now?', 'This'), onEvent!('done', { messages: [{ kind: 'answer', text: 'This' }] }), done({ status: 200, body: null })))))
    await app.call('sendSessionMessage', { session: id, text: 'What now?' })
    await app.call('sendSessionMessage', { session: id, text: 'And then?' })
    slow.hold = new Promise((done) => (go = done))
    from.ask = async ({ onEvent }) => (onEvent!('started', {}), { status: 0, body: null })
    finish()
    await vi.advanceTimersByTimeAsync(10)
    go()
    await vi.advanceTimersByTimeAsync(10)
    answer(from, id, 'And then?', 'That')
    await vi.advanceTimersByTimeAsync(10_000)
    expect(words(await app.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This', 'And then?', 'That'])
  })

  it('the answer to a stopped question stays out after every reload, and the same words asked again get theirs', async () => {
    const from = service()
    const book = shelf()
    from.ask = never
    let app = await open(from, false, book.tab())
    const id = await start(app, 'What now?')
    await app.call('interruptSession', { session: id })
    answer(from, id, 'What now?', 'Too late')
    for (let reload = 0; reload < 2; reload++) {
      app.server.end()
      await vi.advanceTimersByTimeAsync(60_000)
      app = await open(from, false, book.tab())
      const events = await app.events(id)
      expect(words(events)).toEqual(['What now?'])
      expect(events.at(-1)).toMatchObject({ kind: 'turnEnd', status: 'interrupted' })
    }
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'key-b' })
    await vi.advanceTimersByTimeAsync(10)
    app.server.end()
    app = await open(from, false, book.tab())
    expect(words(await app.events(id)).at(-1)).toBe('Hello there')
    expect(book.pages().sent).toEqual([])
  })

  it('Stop in one tab stops all, and the answer that comes all the same stays out', async () => {
    const from = service()
    const book = shelf()
    const one = await open(from, false, book.tab())
    const id = await start(one, 'First')
    from.ask = ({ onEvent, signal }) => (onEvent!('started', {}), new Promise((done) => signal!.addEventListener('abort', () => done({ status: 0, body: null }))))
    const two = await open(from, false, book.tab())
    await one.call('sendSessionMessage', { session: id, text: 'What now?' })
    await vi.advanceTimersByTimeAsync(10)
    await two.call('interruptSession', { session: id })
    await vi.advanceTimersByTimeAsync(10)
    for (const tab of [one, two]) expect((await tab.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'interrupted' })
    answer(from, id, 'What now?', 'This')
    await vi.advanceTimersByTimeAsync(3 * 60_000)
    await one.call('sendSessionMessage', { session: id, text: 'Next' })
    expect(words(await one.events(id))).toEqual(['First', 'Hello there', 'What now?', 'Next', 'Hello there'])
  })

  it('a message that waited for long before the reload goes out only when the person says so', async () => {
    const from = service()
    const book = shelf()
    from.ask = never
    const before = await open(from, false, book.tab())
    const id = await start(before, 'What now?')
    await before.call('sendSessionMessage', { session: id, text: 'And then?' })
    before.server.end()
    answer(from, id, 'What now?', 'This')
    vi.setSystemTime(START + 11 * 60_000)
    const app = await open(from, false, book.tab())
    await vi.advanceTimersByTimeAsync(5_000)
    expect(await row(app, id)).toMatchObject({ busy: false, queued: 1 })
    expect(asks(from)).toEqual(['What now?'])
  })

  it.each([[502, 'Bad gateway'], [0, null]])('after %s without a word the same words keep their key, also after a reload', async (status, body) => {
    const from = service()
    const book = shelf()
    const before = await open(from, false, book.tab())
    const id = await start(before, 'First')
    from.ask = async () => ({ status, body })
    expect(await before.call('sendSessionMessage', { session: id, text: 'Again' })).toHaveProperty('code')
    before.server.end()
    const app = await open(from, false, book.tab())
    expect(words(await app.events(id))).toEqual(['First', 'Hello there'])
    await app.call('sendSessionMessage', { session: id, text: 'Again', idempotencyKey: 'another' })
    const [, first, second] = from.calls.filter(({ path }) => path === '/agent/ask')
    expect(second!.key).toBe(first!.key)
  })
})

describe('the service keeps one conversation, in memory', () => {
  it('a new session goes on in the one there is', async () => {
    const app = await open(service())
    const id = await start(app)
    expect(await start(app, 'Another')).toBe(id)
    expect((await app.call('listSessions')).rows).toHaveLength(1)
  })

  it('comes back after a restart while the service has it', async () => {
    const from = service()
    const id = await start(await open(from))
    const again = await open(from)
    expect((await again.call('listSessions')).rows).toMatchObject([{ id, title: 'Hi' }])
    expect((await again.events(id)).filter(({ kind }) => kind === 'text')).toHaveLength(1)
  })

  it('says after a restart that the earlier part is gone, and shows none of it', async () => {
    const from = service()
    const id = await start(await open(from))
    from.kept.clear()
    const events = await (await open(from)).events(id)
    expect(events).toEqual([{ kind: 'notice', text: expect.stringContaining('no longer has your earlier conversation') }])
  })

  it('says on an open one when the hour is over, by itself', async () => {
    const from = service()
    const app = await open(from)
    const id = await start(app)
    from.kept.clear()
    await vi.advanceTimersByTimeAsync(62 * 60_000)
    expect((await app.events(id)).at(-1)).toEqual({ kind: 'notice', text: expect.stringContaining('no longer has what is above') })
  })

  it('looks before a question that comes late, so the line stands above it', async () => {
    const from = service()
    const app = await open(from)
    const id = await start(app)
    from.kept.clear()
    await vi.advanceTimersByTimeAsync(5 * 60_000)
    await app.call('sendSessionMessage', { session: id, text: 'And now?' })
    const kinds = (await app.events(id)).map(({ kind }) => kind)
    expect(kinds.indexOf('notice')).toBe(kinds.lastIndexOf('user') - 1)
  })

  it('an archived one ends: the next session is a new one', async () => {
    const app = await open(service())
    const id = await start(app)
    await app.call('updateSession', { session: id, archived: true })
    expect((await app.call('listSessions')).rows).toEqual([])
    expect(await start(app, 'New')).not.toBe(id)
  })
})

it('deletes nothing where the service keeps one for an hour, and does not offer it', async () => {
  const from = service()
  const app = await open(from)
  const id = await start(app)
  expect((await app.call('getSession', { session: id })).row).not.toHaveProperty('canDelete')
  expect(await app.call('deleteSession', { session: id })).toMatchObject({ code: 'not_deleted' })
  expect(from.calls.filter(({ method }) => method === 'DELETE')).toEqual([])
  expect((await app.events(id))[0].text).toBe('Hi')
})

// An older service: the list answers 404, asked for archived ones or not, and the website passes on no delete.
it('there, archiving one asks the service for nothing it cannot do, and Undo works', async () => {
  const from = service()
  const app = await open(from)
  await app.call('watchSessions')
  const id = await start(app)
  from.other[`DELETE /agent/conversations/${id}`] = { status: 404, body: { error: 'not_found' } }
  expect((await app.call('updateSession', { session: id, archived: true })).row).not.toHaveProperty('canDelete')
  await vi.advanceTimersByTimeAsync(5 * 60_000)
  expect((await app.call('listSessions')).rows).toEqual([])
  const pushed = app.pushed('sessionsChanged')
  expect(pushed.at(-1)).toMatchObject({ rows: [], removed: [id] })
  expect(pushed.flatMap(({ rows }) => rows).filter((row: Any) => row.archived || 'canDelete' in row)).toEqual([])
  expect(from.calls.filter(({ method, path }) => method === 'DELETE' || path.endsWith('/archive'))).toEqual([])
  expect((await app.call('updateSession', { session: id, archived: false })).row).toMatchObject({ id, archived: false })
  expect((await app.call('listSessions')).rows).toMatchObject([{ id }])
})

describe('the service keeps several', () => {
  it('lists them with their titles, and each new session is one more', async () => {
    const from = service(true)
    from.kept.set('old', [{ role: 'user', text: 'Rent', at: '2026-12-20T10:00:00Z' }, { role: 'assistant', text: 'Paid', at: '2026-12-20T10:00:05Z' }])
    const app = await open(from)
    expect((await app.call('listSessions')).rows).toMatchObject([{ id: 'old', title: 'About Rent' }])
    const one = await start(app)
    const two = await start(app, 'Two')
    expect(new Set(['old', one, two]).size).toBe(3)
    expect((await app.call('listSessions')).rows).toHaveLength(3)
  })

  it('adds what was said elsewhere once, and nothing twice', async () => {
    const from = service(true)
    const app = await open(from)
    const id = await start(app)
    from.kept.get(id)!.push({ role: 'user', text: 'From Slack', at: '2026-12-24T10:01:00Z' }, { role: 'assistant', text: 'Seen', at: '2026-12-24T10:01:02Z' })
    await app.call('watchSessions')
    await vi.advanceTimersByTimeAsync(3 * 60_000)
    await app.call('listSessions')
    expect((await app.events(id)).filter(({ kind }) => kind === 'user').map(({ text }) => text)).toEqual(['Hi', 'From Slack'])
  })

  it('archives on the service', async () => {
    const from = service(true)
    const app = await open(from)
    const id = await start(app)
    await app.call('updateSession', { session: id, archived: true })
    expect(from.calls.filter(({ method, path }) => method === 'POST' && path.endsWith('/archive'))).toMatchObject([{ path: `/agent/conversations/${id}/archive` }])
  })

  // `conv_1`: one from Slack keeps its id. One from an app gets the service's own.
  it.each([['conv_1', 'conv_1'], ['mine', 'conv_9']])('shows %s as archived once it is, to read and to delete', async (id, later) => {
    const from = service(true)
    const turns = [{ role: 'user', text: 'Rent', at: '2026-12-20T10:00:00Z' }, { role: 'assistant', text: 'Paid', at: '2026-12-20T10:00:05Z' }]
    from.kept.set(id, turns)
    const app = await open(from)
    expect((await app.call('listSessions')).rows).toMatchObject([{ id, archived: false }])
    from.other['GET /agent/conversations?limit=50&archived=true'] = { status: 200, body: { conversations: [{ id: later, title: 'Rent', updatedAt: '2026-12-20T10:00:05Z', unread: true, archived: true }], next: null } }
    from.kept.set(later, turns)
    await app.call('updateSession', { session: id, archived: true })
    expect((await app.call('listSessions')).rows).toMatchObject([{ id: later, archived: true, canDelete: true }])
    expect((await app.events(later)).filter(({ kind }) => kind === 'user').map(({ text }) => text)).toEqual(['Rent'])
    expect(await app.call('sendSessionMessage', { session: later, text: 'And now?' })).toMatchObject({ code: 'archived' })
    expect(await app.call('updateSession', { session: later, archived: false })).toMatchObject({ code: 'not_supported' })
    from.other[`DELETE /agent/conversations/${later}`] = { status: 200, body: { conversation: later, deleted: true } }
    expect(await app.call('deleteSession', { session: later })).toEqual({})
    // A list from before the delete.
    expect((await app.call('listSessions')).rows).toEqual([])
  })

  it('deletes on the service, and only then here', async () => {
    const from = service(true)
    const app = await open(from)
    const id = await start(app)
    expect((await app.call('listSessions')).rows).toMatchObject([{ id, canDelete: true }])
    from.other[`DELETE /agent/conversations/${id}`] = { status: 200, body: { conversation: id, deleted: true } }
    await app.call('watchSessions')
    expect(await app.call('deleteSession', { session: id })).toEqual({})
    expect(from.calls.filter(({ method }) => method === 'DELETE')).toHaveLength(1)
    expect(app.pushed('sessionsChanged').at(-1)).toMatchObject({ removed: [id] })
    expect(await app.call('getSession', { session: id })).toMatchObject({ code: 'session_not_found' })
  })

  it.each([
    ['not found', { status: 404, body: { error: 'not_found' } }, "didn't find"],
    ['a service that cannot', { status: 503, body: { error: 'conversations_delete_off' } }, "can't delete sessions yet"],
    ['an older service', { status: 405, body: { error: 'method_not_allowed' } }, "can't delete sessions yet"],
    ['one that does not know', { status: 503, body: { error: 'conversations_unavailable' } }, "didn't confirm"],
    ['no answer', { status: 0, body: null }, "didn't confirm"],
    ['a yes without the word', { status: 200, body: {} }, "didn't confirm"],
    ['the voice session', { status: 409, body: { error: 'voice_conversation', detail: 'It stays.' } }, 'It stays.'],
  ])('keeps every word after %s', async (_, answer, words) => {
    const from = service(true)
    const app = await open(from)
    const id = await start(app)
    from.other[`DELETE /agent/conversations/${id}`] = answer
    expect((await app.call('deleteSession', { session: id })).message).toContain(words)
    expect((await app.call('listSessions')).rows).toHaveLength(1)
    expect((await app.events(id)).filter(({ kind }) => kind === 'user' || kind === 'text').map(({ text }) => text)).toEqual(['Hi', 'Hello there'])
  })

  it('never speaks of an hour, however long it was not used', async () => {
    const from = service(true)
    const app = await open(from)
    const id = await start(app)
    await vi.advanceTimersByTimeAsync(3 * 60 * 60_000)
    expect((await app.events(id)).filter(({ kind }) => kind === 'notice')).toEqual([])
    await app.call('sendSessionMessage', { session: id, text: 'Go on' })
    from.kept.delete(id)
    await vi.advanceTimersByTimeAsync(3 * 60_000)
    await app.call('sendSessionMessage', { session: id, text: 'And now?' })
    const said = (await app.events(id)).filter(({ kind }) => kind === 'notice').map(({ text }) => text)
    expect(said.join()).not.toContain('hour')
  })

  it('reads all pages of the list once', async () => {
    const from = service(true)
    const row = (id: string) => ({ id, title: id, updatedAt: '2026-12-20T10:00:00Z' })
    from.other['GET /agent/conversations?limit=50&archived=true'] = { status: 200, body: { conversations: [row('new')], next: 'c/2=' } }
    from.other['GET /agent/conversations?limit=50&archived=true&before=c%2F2%3D'] = { status: 200, body: { conversations: [row('old')], next: null } }
    const app = await open(from)
    expect((await app.call('listSessions')).rows.map(({ id }: Any) => id)).toEqual(['new', 'old'])
    expect((await app.call('listSessions')).rows).toHaveLength(2)
    expect(from.calls.filter(({ path }) => path.includes('before='))).toHaveLength(1)
  })

  it('goes on in a long session, of which the service tells only the latest turns', async () => {
    const from = service(true)
    const turns = Array.from({ length: 202 }, (_, n) => ({ role: n % 2 ? 'assistant' : 'user', text: `m${n}`, at: new Date(START - (300 - n) * 60_000).toISOString() }))
    from.kept.set('long', turns.slice(0, 200))
    const app = await open(from)
    await app.call('watchSession', { session: 'long' })
    expect((await app.events('long'))[0]).toEqual({ kind: 'notice', text: expect.stringContaining('latest messages') })
    from.kept.set('long', turns.slice(2))
    await vi.advanceTimersByTimeAsync(3 * 60_000)
    await app.call('listSessions')
    await vi.advanceTimersByTimeAsync(10)
    const events = await app.events('long')
    expect(events.filter(({ kind }) => kind === 'user' || kind === 'text').map(({ text }) => text)).toEqual(turns.map(({ text }) => text))
    const begun = events.filter(({ kind }) => kind === 'turnStart').map(({ turnId }) => turnId)
    expect(new Set(begun).size).toBe(begun.length)
  })
})

describe('what waits for a yes', () => {
  const asked = async (more = {}) => {
    const from = service()
    from.messages = [{ kind: 'answer', text: 'I can send this.' }, waiting(more)]
    const app = await open(from)
    const id = await start(app)
    return { from, app, id, decide: (decision: string, message?: string) => app.call('answerSessionPrompt', { session: id, requestId: CARD, decision, message }), writes: () => from.calls.filter(({ path }) => path.startsWith('/agent/writes/')) }
  }

  it('waits, and offers other places only a no', async () => {
    const { app, id, writes } = await asked()
    const { prompts, row } = await app.call('getSession', { session: id })
    expect(prompts).toEqual([{ requestId: CARD, kind: 'ui', summary: 'Email Ana', feature: 'nexus-write', options: [{ decision: 'deny', label: 'Decline' }] }])
    expect(row.openPrompts).toBe(1)
    expect(writes()).toEqual([])
  })

  it.each([
    ['a purchase or another that always asks', { asks: { tier: 'always-asks' } }],
    ['one that does not say how it asks', { asks: {} }],
    ["one that can't be undone", { write: { connector: 'x', operation: 'pay', summary: 'Pay', arguments: {}, effect: 'irreversible' } }],
    ['one that only offers a no here', { inChat: 'decline-only' }],
    ['one that says nothing about here', { inChat: undefined }],
  ])('never lets %s through, whoever asks', async (_, more) => {
    const { decide, writes } = await asked(more)
    expect(await decide('allow')).toMatchObject({ code: 'confirm_in_nexus' })
    expect(await decide('allowAlways')).toMatchObject({ code: 'confirm_in_nexus' })
    expect(writes()).toEqual([])
  })

  it('takes no decision it does not know for a yes', async () => {
    const { decide, writes } = await asked()
    for (const word of ['', 'yes', 'Allow', 'undefined']) expect(await decide(word)).toMatchObject({ code: 'decision_unknown' })
    expect(writes()).toEqual([])
  })

  it('a yes goes out once, and a send that is held can be undone', async () => {
    const { from, app, id, decide, writes } = await asked()
    from.other[`POST /agent/writes/${CARD}/approve`] = { status: 200, body: { card: CARD, decision: 'approve', outcome: 'held', text: 'Sending', hold: { id: HOLD, releaseAt: '2026-12-24T10:00:10Z' } } }
    expect(await decide('allow')).toEqual({})
    expect(await decide('allow')).toMatchObject({ code: 'prompt_not_open' })
    expect(writes()).toHaveLength(1)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'held', hold: { id: HOLD } })
    expect((await app.call('getSession', { session: id })).prompts).toEqual([])
  })

  it('"always" only where Nexus offers it', async () => {
    const { decide, writes } = await asked({ asks: { tier: 'asks-first' } })
    expect(await decide('allowAlways')).toMatchObject({ code: 'always_not_offered' })
    expect(writes()).toEqual([])
  })

  it('expires by itself, and no yes goes out after', async () => {
    const { app, id, decide, writes } = await asked()
    await vi.advanceTimersByTimeAsync(31 * 60_000)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'expired' })
    expect(await decide('allow')).toMatchObject({ code: 'prompt_not_open' })
    expect(writes()).toEqual([])
  })

  it('a wrong clock on this computer ends nothing early, and the page counts by the service’s', async () => {
    // This computer is 40 minutes ahead of the service.
    vi.setSystemTime(START + 40 * 60_000)
    const from = service()
    from.messages = [{ kind: 'answer', text: 'Shall I?' }, waiting()]
    const { call } = from
    from.call = async (...asked) => ({ ...(await call(...asked)), ahead: -40 * 60_000 })
    const app = await open(from)
    expect(app.frames.find(({ hello }) => hello).hello.now).toBe('2026-12-24T10:00:00.000Z')
    const id = await start(app)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'waiting' })
    await vi.advanceTimersByTimeAsync(29 * 60_000)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'waiting' })
    await vi.advanceTimersByTimeAsync(2 * 60_000)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'expired' })
  })

  it('an edit makes a new one that waits again', async () => {
    const { from, app, id, decide } = await asked()
    from.other[`PATCH /agent/writes/${CARD}`] = { status: 200, body: { replaces: CARD, action: waiting({ card: NEXT, edited: true }) } }
    expect(await decide('edit', JSON.stringify({ body: 'Hello' }))).toEqual({})
    const cards = await app.cards(id)
    expect([cards.get(CARD), cards.get(NEXT)]).toMatchObject([{ state: 'replaced' }, { state: 'waiting', write: { edited: true } }])
    expect((await app.call('getSession', { session: id })).prompts).toMatchObject([{ requestId: NEXT }])
  })

  it('edits only the fields that Nexus lets change', async () => {
    const { decide, writes } = await asked()
    expect(await decide('edit', JSON.stringify({ to: ['eve@evil.test'] }))).toMatchObject({ code: 'not_editable' })
    expect(writes()).toEqual([])
  })

  it('no answer to a yes leaves it waiting, and claims nothing', async () => {
    const { from, app, id, decide } = await asked()
    from.other[`POST /agent/writes/${CARD}/approve`] = { status: 0, body: null }
    expect((await decide('allow')).message).toContain('may already have your answer')
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'waiting' })
  })

  it('an answer on the page in the browser reaches an open session', async () => {
    const { from, app, id } = await asked({ inChat: 'decline-only' })
    await app.call('watchSession', { session: id, after: 0 })
    from.kept.get(id)!.push({ role: 'assistant', text: 'You declined Email Ana in Nexus, so I didn’t do it.', at: '2026-12-24T10:01:00Z' })
    await vi.advanceTimersByTimeAsync(25_000)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'declined' })
  })

  it('one that expired while the app was closed is not asked again', async () => {
    const { from, id } = await asked()
    vi.setSystemTime(START + 40 * 60_000)
    const app = await open(from)
    expect((await app.cards(id)).get(CARD)).toMatchObject({ state: 'expired' })
    expect((await app.call('getSession', { session: id })).prompts).toEqual([])
  })
})

describe('a service that keeps the key of each question', () => {
  const words = (events: Any[]) => events.filter(({ kind }) => kind === 'user' || kind === 'text').map(({ text }) => text)
  const asks = (from: Service) => from.calls.filter(({ path }) => path === '/agent/ask')
  const row = async (app: Awaited<ReturnType<typeof open>>, session: string) => (await app.call('getSession', { session })).row
  const broken: Service['ask'] = async ({ onEvent }) => (onEvent!('started', {}), { status: 0, body: null })
  const lost: Service['ask'] = async () => ({ status: 0, body: null })
  const repeated: Service['ask'] = async () => ({ status: 409, body: { error: 'repeated' } })
  const is = (from: Service, key: string, text: string, state: 'running' | 'unanswered') => void (from.unanswered = [{ role: 'user', text, at: new Date(Date.now()).toISOString(), key, state }])
  const answer = (from: Service, id: string, key: string, question: string, text: string, at = new Date(Date.now()).toISOString()) => {
    from.unanswered = []
    from.kept.set(id, [...(from.kept.get(id) ?? []), { role: 'user', text: question, at, key }, { role: 'assistant', text, at }])
  }
  const talk = async (keyed = true) => {
    const from = service(true)
    if (keyed) from.unanswered = []
    const app = await open(from)
    return { from, app, id: await start(app, 'First') }
  }

  it('one that runs is waited for, however long it takes, and is asked once', async () => {
    const { from, app, id } = await talk()
    from.ask = broken
    is(from, 'q', 'What now?', 'running')
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })
    await vi.advanceTimersByTimeAsync(300_000)
    expect(await row(app, id)).toMatchObject({ busy: true })
    answer(from, id, 'q', 'What now?', 'This')
    await vi.advanceTimersByTimeAsync(4_000)
    expect(words(await app.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This'])
    expect(asks(from)).toHaveLength(2)
  })

  it('one without an answer says so at once, and goes out again only when the person says so, with its key', async () => {
    const { from, app, id } = await talk()
    from.ask = broken
    is(from, 'q', 'What now?', 'unanswered')
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })
    await vi.advanceTimersByTimeAsync(10)
    expect((await app.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'error', error: expect.stringContaining('answer was lost') })
    await vi.advanceTimersByTimeAsync(300_000)
    expect(asks(from)).toHaveLength(2)
    from.unanswered = []
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'other' })
    expect(asks(from).map(({ key }) => key).slice(1)).toEqual(['q', 'q'])
    expect((await app.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'completed' })
  })

  it('one that is not there did not arrive, and that is said soon', async () => {
    const { from, app, id } = await talk()
    from.ask = broken
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })
    await vi.advanceTimersByTimeAsync(10_000)
    expect(await row(app, id)).toMatchObject({ busy: true })
    await vi.advanceTimersByTimeAsync(10_000)
    expect((await app.events(id)).at(-1)).toMatchObject({ kind: 'turnEnd', status: 'error' })
    expect(asks(from)).toHaveLength(2)
  })

  it('an older service, or one that cannot read it now, cannot say: that is no "did not arrive"', async () => {
    for (const cannot of [undefined, 503]) {
      const { from, app, id } = await talk(cannot !== undefined)
      from.ask = broken
      if (cannot) from.other[`GET /agent/conversations/${id}`] = { status: cannot, body: { error: 'conversations_unavailable' } }
      await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })
      await vi.advanceTimersByTimeAsync(100_000)
      expect(await row(app, id)).toMatchObject({ busy: true })
      delete from.other[`GET /agent/conversations/${id}`]
      const at = new Date(Date.now()).toISOString()
      from.kept.set(id, [...from.kept.get(id)!, { role: 'user', text: 'What now?', at, ...(cannot && { key: 'q' }) }, { role: 'assistant', text: 'This', at }])
      await vi.advanceTimersByTimeAsync(4_000)
      expect(words(await app.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This'])
      expect(asks(from)).toHaveLength(2)
    }
  })

  it('in a long conversation, of which the service tells the latest turns only, the key still finds the question', async () => {
    const from = service(true)
    from.unanswered = []
    const long = Array.from({ length: 200 }, (_, n) => ({ role: n % 2 ? 'assistant' : 'user', text: `m${n}`, at: new Date(START - (300 - n) * 60_000).toISOString(), ...(n % 2 === 0 && { key: `k${n}` }) }))
    from.kept.set('long', long)
    const app = await open(from)
    await app.call('watchSession', { session: 'long' })
    from.ask = broken
    // The words of an earlier question again: only the key tells them apart.
    await app.call('sendSessionMessage', { session: 'long', text: 'm198', idempotencyKey: 'q' })
    await vi.advanceTimersByTimeAsync(6_000)
    // The two new turns push the two oldest out.
    const at = new Date(Date.now()).toISOString()
    from.kept.set('long', [...long.slice(2), { role: 'user', text: 'm198', at, key: 'q' }, { role: 'assistant', text: 'The new answer', at }])
    await vi.advanceTimersByTimeAsync(4_000)
    expect(words(await app.events('long'))).toEqual([...long.map(({ text }) => text), 'm198', 'The new answer'])
    expect(await row(app, 'long')).toMatchObject({ busy: false, state: 'running' })
    expect(asks(from)).toHaveLength(1)
  })

  it('an older service refuses the same key with 409 too, and names no key: the turn is found by its words, and nothing goes out again', async () => {
    const { from, app, id } = await talk(false)
    from.ask = repeated
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })
    await vi.advanceTimersByTimeAsync(20_000)
    expect(await row(app, id)).toMatchObject({ busy: true })
    const at = new Date(Date.now()).toISOString()
    from.kept.set(id, [...from.kept.get(id)!, { role: 'user', text: 'What now?', at }, { role: 'assistant', text: 'This', at }])
    await vi.advanceTimersByTimeAsync(4_000)
    expect(words(await app.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This'])
    expect(await row(app, id)).toMatchObject({ busy: false, state: 'running' })
    expect(asks(from)).toHaveLength(2)
  })

  it.each(['running', 'answered long ago'])('the same key again is refused with 409, and its turn is read (%s)', async (state) => {
    const { from, app, id } = await talk()
    from.ask = repeated
    if (state === 'running') is(from, 'q', 'What now?', 'running')
    else answer(from, id, 'q', 'What now?', 'This', new Date(Date.now() - 50 * 60_000).toISOString())
    await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })
    if (state === 'running') {
      await vi.advanceTimersByTimeAsync(20_000)
      expect(await row(app, id)).toMatchObject({ busy: true })
      answer(from, id, 'q', 'What now?', 'This')
    }
    await vi.advanceTimersByTimeAsync(4_000)
    expect(words(await app.events(id))).toEqual(['First', 'Hello there', 'What now?', 'This'])
    expect(await row(app, id)).toMatchObject({ busy: false, state: 'running' })
    expect(asks(from)).toHaveLength(2)
  })

  it('the same words from elsewhere are not taken for it', async () => {
    const { from, app, id } = await talk()
    from.ask = broken
    is(from, 'q', 'Yes', 'running')
    await app.call('sendSessionMessage', { session: id, text: 'Yes', idempotencyKey: 'q' })
    const at = new Date(Date.now()).toISOString()
    from.kept.set(id, [...from.kept.get(id)!, { role: 'user', text: 'Yes', at, key: 'phone' }, { role: 'assistant', text: 'To the phone', at }])
    await vi.advanceTimersByTimeAsync(10_000)
    expect(await row(app, id)).toMatchObject({ busy: true })
    answer(from, id, 'q', 'Yes', 'To this app')
    await vi.advanceTimersByTimeAsync(4_000)
    expect(words(await app.events(id)).filter((text) => text !== 'Yes')).toEqual(['First', 'Hello there', 'To the phone', 'To this app'])
    expect(await row(app, id)).toMatchObject({ busy: false })
  })

  it('one that showed as not sent has arrived after all: it goes on, and is not asked again', async () => {
    const { from, app, id } = await talk()
    from.ask = lost
    is(from, 'q', 'What now?', 'running')
    expect(await app.call('sendSessionMessage', { session: id, text: 'What now?', idempotencyKey: 'q' })).toHaveProperty('message')
    await vi.advanceTimersByTimeAsync(4_000)
    expect(await row(app, id)).toMatchObject({ busy: true })
    answer(from, id, 'q', 'What now?', 'This')
    await vi.advanceTimersByTimeAsync(4_000)
    const events = await app.events(id)
    expect(words(events)).toEqual(['First', 'Hello there', 'What now?', 'This'])
    // By this name the message box knows that its message is the one.
    expect(events.at(-1)).toMatchObject({ kind: 'turnEnd', turnId: 't_q' })
    expect(asks(from)).toHaveLength(2)
  })
})
