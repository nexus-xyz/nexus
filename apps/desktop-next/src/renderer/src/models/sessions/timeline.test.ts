import { describe, expect, it } from 'vitest'
import type { StoredEvent } from '@shared/nexus-kit/protocol/types'
import { NO_SANDBOX, type Row, Timeline } from './timeline'

const log = (...events: Record<string, unknown>[]) => events.map((event, at) => ({ seq: at + 1, at: '2026-12-21T07:00:00Z', event })) as unknown as StoredEvent[]
const read = (...events: Record<string, unknown>[]) => {
  const timeline = new Timeline()
  timeline.read(log(...events))
  return timeline
}
const tool = (row: Row | undefined) => row as Extract<Row, { kind: 'tool' }>
const call = { kind: 'tool', id: 't1', name: 'Bash', input: { command: 'ls' }, parent: null }

describe('Timeline', () => {
  it('keeps one card of Nexus for one write, as it ended', () => {
    const card = (state: string) => ({ kind: 'nexusCard', id: 'c1', card: { type: 'write', state } })
    const { rows } = read({ kind: 'user', text: 'Hi' }, card('waiting'), { kind: 'user', text: 'Go on' }, card('declined'))
    expect(rows.map(({ kind }) => kind)).toEqual(['user', 'nexus', 'user'])
    expect(rows[1]).toMatchObject({ card: { state: 'declined' } })
  })

  it('says who pays and until when, when Nexus goes on for the agent of a used-up plan', () => {
    const until = 'On Nexus credits until your plan resets at 3:40 PM.'
    const { rows } = read({ kind: 'agentSwitched', from: 'claude', to: 'nexus', text: until }, { kind: 'agentSwitched', from: 'claude', to: 'codex', text: 'Switched to Codex at turn 2. Its next message starts anew.' })
    expect(rows).toMatchObject([{ text: until }, { text: 'Switched to codex' }])
  })

  it('leaves the command out of a message that the app sent for the person', () => {
    const { rows } = read({ kind: 'user', text: '/find Look again' }, { kind: 'user', text: '/find my keys' })
    expect(rows).toMatchObject([{ text: 'Look again', finds: '/find Look again' }, { text: '/find my keys' }])
  })

  it('makes one row of a call and its result', () => {
    const { rows } = read({ kind: 'user', text: 'Hi' }, { kind: 'turnStart', turnId: 'a' }, call, { kind: 'toolResult', id: 't1', output: 'ok', isError: false }, { kind: 'turnEnd', turnId: 'a', status: 'success', durationMs: 5 })
    expect(rows.map(({ kind }) => kind)).toEqual(['user', 'tool', 'end'])
    expect(tool(rows[1])).toMatchObject({ state: 'done', output: 'ok' })
  })

  it('knows how long a call took, without the time it waited for the person', () => {
    const at = (second: number, event: Record<string, unknown>) => ({ at: `2026-12-21T07:00:${String(second).padStart(2, '0')}Z`, event })
    const timeline = new Timeline()
    timeline.read([at(0, call), at(1, { kind: 'approval', requestId: 'r', toolUseId: 't1', tool: 'Bash', input: {} }), at(31, { kind: 'approvalResolved', requestId: 'r', decision: 'allow' }), at(34, { kind: 'toolResult', id: 't1', output: 'ok' })].map((one, n) => ({ ...one, seq: n + 1 })) as unknown as StoredEvent[])
    expect(tool(timeline.rows[0]).ms).toBe(4_000)
  })

  it('says a refusal once when the agent gives it as its answer too', () => {
    const refusal = 'API Error: 402 person limit: this call may cost up to $2.728100'
    const { rows } = read({ kind: 'user', text: refusal }, { kind: 'turnStart', turnId: 'a' }, { kind: 'text', id: 'x', text: refusal, parent: null }, { kind: 'turnEnd', turnId: 'a', status: 'error', durationMs: 5, error: refusal })
    expect(rows.map(({ kind }) => kind)).toEqual(['user', 'end'])
    expect(rows[1]).toMatchObject({ error: refusal })
  })

  it('gathers what a sub-agent did once, at every depth', () => {
    const under = (parent: string, id: string) => ({ ...call, id, parent })
    const events = log({ ...call, id: 'top', name: 'Task' }, under('top', 'mid'), ...Array.from({ length: 5_000 }, (_, at) => under('mid', `leaf${at}`)), { kind: 'toolResult', id: 'leaf0', output: 'ok' })
    const timeline = new Timeline()
    timeline.read(events)
    const mid = tool(tool(timeline.rows[0]).children[0])
    expect(mid.children).toHaveLength(5_000)
    expect(tool(mid.children[0])).toMatchObject({ state: 'done', output: 'ok' })
    const [before] = timeline.rows
    timeline.read([...events, ...log(under('mid', 'last')).map((event) => ({ ...event, seq: events.length + 1 }))])
    expect(timeline.rows[0]).not.toBe(before)
    expect(tool(tool(timeline.rows[0]).children[0]).children).toHaveLength(5_001)
  })

  it('finds the row that shows an event, by the first level it is on', () => {
    const timeline = read({ kind: 'user', text: 'Hi' }, { kind: 'turnStart', turnId: 'a' }, { ...call, id: 'top', name: 'Task' }, { ...call, id: 'in', parent: 'top' }, { kind: 'text', id: 'x', text: 'Done' })
    expect([1, 2, 3, 4, 5].map((seq) => timeline.rowAt(seq))).toEqual(['user:1', 'user:1', 'tool:top', 'tool:top', 'item:x'])
    expect(new Timeline().rowAt(4)).toBeUndefined()
  })

  it('keeps the words of messages that an engine dropped when it went, in order, until they are sent again', () => {
    const waiting = [{ kind: 'user', text: 'slow' }, { kind: 'turnStart', turnId: 'a' }, { kind: 'user', text: 'first' }, { kind: 'user', text: 'second' }]
    const dropped = [...waiting, { kind: 'queueDropped', seq: 3 }, { kind: 'queueDropped', seq: 4 }]
    const words = (...events: Record<string, unknown>[]) => read(...dropped, ...events).lost.map(({ text }) => text)
    expect(read(...waiting).lost).toEqual([])
    expect(words()).toEqual(['first', 'second'])
    expect(read(...dropped).lost[0]).toMatchObject({ seq: 3, at: '2026-12-21T07:00:00Z' })
    // Sent again from any window or device.
    expect(words({ kind: 'user', text: 'first' })).toEqual(['second'])
    // The conversation went back to before they were sent.
    expect(words({ kind: 'rewind', before: 2 })).toEqual([])
    // The engine sent one after all: it is in the conversation, once.
    const back = read(...dropped, { kind: 'read', seq: 4 })
    expect(back.lost.map(({ text }) => text)).toEqual(['first'])
    expect(back.rows.filter((row) => row.kind === 'user').map((row) => row.kind === 'user' && row.text)).toEqual(['slow', 'second'])
  })

  it('puts a waiting message at the start of its turn, also when the agent reads it late', () => {
    const shown = (...events: Record<string, unknown>[]) => read(...events).rows.flatMap((row) => (row.kind === 'user' || row.kind === 'text' || row.kind === 'note' ? [row.text] : []))
    const end = (turnId: string, status = 'success') => ({ kind: 'turnEnd', turnId, status })
    const start = (turnId: string) => ({ kind: 'turnStart', turnId })
    const waiting = [{ kind: 'user', text: 'slow' }, start('a'), { kind: 'user', text: 'first' }, { kind: 'user', text: 'second' }]
    const goesOn = [end('a', 'interrupted'), { kind: 'notice', text: 'Nexus restarted; resuming your turn.' }, start('b')]
    const line = 'Nexus restarted; resuming your turn.'
    // The turn that goes on has its message: the others still wait.
    expect(shown(...waiting, ...goesOn)).toEqual(['slow', 'first', 'second', line])
    const answered = [...waiting, ...goesOn, { kind: 'text', id: 'x', text: 'Done' }, end('b'), start('c')]
    expect(shown(...answered)).toEqual(['slow', 'second', line, 'Done', 'first'])
    expect(shown(...answered, { kind: 'read', seq: 3 }, { kind: 'text', id: 'y', text: 'One' }, end('c'), start('d'))).toEqual(['slow', line, 'Done', 'first', 'One', 'second'])
    // A message sent while nothing ran begins its own turn, and one that waits on stays where it is.
    expect(shown(...waiting, end('a', 'interrupted'), { kind: 'user', text: 'other' }, start('b'))).toEqual(['slow', 'first', 'second', 'other'])
  })

  it('takes a message back out of the conversation when Stop came before the agent had it', () => {
    const shown = (...events: Record<string, unknown>[]) => read(...events).rows.map((row) => (row.kind === 'user' ? `${row.text}${row.midTurn ? ' (waits)' : ''}` : row.kind))
    const turn = (turnId: string, status: string, durationMs: number) => [{ kind: 'turnStart', turnId }, { kind: 'turnEnd', turnId, status, durationMs }]
    // As the engine logged it (dev/core-stop-race.ts): the turn begins, its message waits again, and the turn ends with nothing in it.
    const before = [{ kind: 'user', text: 'one' }, ...turn('a', 'completed', 900), { kind: 'user', text: 'two' }]
    const back = [{ kind: 'turnStart', turnId: 'b' }, { kind: 'queueNoticeHold', seq: 4, held: true }, { kind: 'turnEnd', turnId: 'b', status: 'interrupted', durationMs: 0 }]
    expect(shown(...before, ...back)).toEqual(['one', 'end', 'two (waits)'])
    // Another message goes first, and then this one, in the place where the agent reads it. The queue says that it waits no more.
    const goes = [{ kind: 'user', text: 'three' }, ...turn('c', 'completed', 900), { kind: 'queueNoticeHold', seq: 4, held: false }, ...turn('d', 'completed', 900)]
    expect(shown(...before, ...back, ...goes)).toEqual(['one', 'end', 'three', 'end', 'two (waits)', 'end'])
    // A turn that was really stopped says so, whatever waited behind it.
    expect(shown({ kind: 'user', text: 'one' }, { kind: 'turnStart', turnId: 'a' }, { kind: 'user', text: 'two' }, { kind: 'queueNoticeHold', seq: 3, held: true }, { kind: 'turnEnd', turnId: 'a', status: 'interrupted', durationMs: 900 })).toEqual(['one', 'two (waits)', 'end'])
  })

  it('begins no turn with a message that waits for the person', () => {
    const shown = (...events: Record<string, unknown>[]) => read(...events).rows.flatMap((row) => (row.kind === 'user' || row.kind === 'text' ? [row.text] : []))
    const start = (turnId: string) => ({ kind: 'turnStart', turnId })
    const end = (turnId: string, status = 'completed') => ({ kind: 'turnEnd', turnId, status, durationMs: 900 })
    const held = (seq: number, held: boolean) => ({ kind: 'queueNoticeHold', seq, held })
    const before = [{ kind: 'user', text: 'one' }, start('a'), { kind: 'user', text: 'two' }, { kind: 'user', text: 'three' }, held(3, true), end('a', 'interrupted')]
    // 'two' is paused, so the turn is of 'three'.
    const goes = [start('b'), { kind: 'text', id: 'x', text: 'Three done' }, end('b')]
    expect(shown(...before, ...goes)).toEqual(['one', 'two', 'three', 'Three done'])
    expect(shown(...before, ...goes, held(3, false), start('c'), { kind: 'text', id: 'y', text: 'Two done' })).toEqual(['one', 'three', 'Three done', 'two', 'Two done'])
    // Its turn had begun and Stop gave it back. It gets its turn again later.
    const back = [start('b'), held(4, true), { kind: 'turnEnd', turnId: 'b', status: 'interrupted', durationMs: 0 }]
    expect(shown(...before, ...back, held(4, false), start('c'), { kind: 'text', id: 'z', text: 'Three done' })).toEqual(['one', 'two', 'three', 'Three done'])
  })

  it('says nothing about a turn that the engine watches', () => {
    expect(read({ kind: 'user', text: 'Hi' }, { kind: 'watchTurn', turnId: 'a', chainAfter: 'b' }).rows).toHaveLength(1)
  })

  it('keeps a row that did not change the same object', () => {
    const events = log({ kind: 'user', text: 'Hi' }, call, { kind: 'toolResult', id: 't1', output: 'ok' })
    const timeline = new Timeline()
    timeline.read(events.slice(0, 2))
    const [user, before] = timeline.rows
    timeline.read(events)
    expect(timeline.rows[0]).toBe(user)
    expect(timeline.rows[1]).not.toBe(before)
    const { rows } = timeline
    timeline.read(events)
    expect(timeline.rows).toBe(rows)
  })

  it('takes a call away with all that is under it: the same ids after a rewind start new', () => {
    const nested = { ...call, id: 't2', parent: 't1' }
    const { rows } = read({ kind: 'user', text: 'Hi' }, call, nested, { kind: 'rewind', before: 1 }, { kind: 'user', text: 'Again' }, call)
    expect(rows.map(({ kind }) => kind)).toEqual(['user', 'tool'])
    expect(tool(rows[1]).children).toEqual([])
  })

  it('puts the work of a sub-agent under its call, and draws the call again for it', () => {
    const { rows } = read(call, { ...call, id: 't2', parent: 't1' }, { kind: 'toolResult', id: 't2', output: 'deep' })
    expect(rows).toHaveLength(1)
    expect(tool(tool(rows[0]).children[0])).toMatchObject({ id: 't2', state: 'done', output: 'deep' })
  })

  it('follows a permission from the question to the answer', () => {
    const asked = [call, { kind: 'approval', requestId: 'r', toolUseId: 't1', tool: 'Bash', input: { command: 'ls' } }]
    const timeline = read(...asked)
    expect(tool(timeline.rows[0]).state).toBe('waiting')
    expect(timeline.ask('r')).toMatchObject({ id: 't1', tool: 'Bash' })
    expect(tool(read(...asked, { kind: 'approvalResolved', requestId: 'r', decision: 'allow' }).rows[0]).state).toBe('running')
    const denied = read(...asked, { kind: 'approvalResolved', requestId: 'r', decision: 'deny' }, { kind: 'toolResult', id: 't1', output: 'no', isError: true })
    expect(tool(denied.rows[0]).state).toBe('denied')
  })

  it('stops what still ran when the turn ends', () => {
    expect(tool(read(call, { kind: 'turnEnd', turnId: 'a', status: 'interrupted' }).rows[0]).state).toBe('stopped')
  })

  it('says plainly that the sandbox kept an agent from starting, once', () => {
    const why = 'bwrap: setting up uid map: Permission denied'
    const end = { kind: 'turnEnd', turnId: 'a', status: 'error', error: why }
    const error = { kind: 'error', text: why, code: 'agent_sandbox_unavailable' }
    expect(read(end, error).rows).toMatchObject([{ kind: 'end', error: NO_SANDBOX }])
    const { rows } = read(error, end)
    expect(rows).toMatchObject([{ kind: 'note', text: NO_SANDBOX, detail: why }, { kind: 'end' }])
    expect(rows[1]).toHaveProperty('error', undefined)
  })

  it('says once why a turn failed, in either order', () => {
    const end = { kind: 'turnEnd', turnId: 'a', status: 'error', error: 'No credit' }
    const error = { kind: 'error', text: 'No credit' }
    expect(read(end, error).rows).toMatchObject([{ kind: 'end', error: 'No credit' }])
    expect(read(error, end).rows).toMatchObject([{ kind: 'note', text: 'No credit' }, { kind: 'end', error: undefined }])
  })

  it('starts again before the message of a rewind', () => {
    const { rows } = read({ kind: 'user', text: 'One' }, { kind: 'text', id: 'm', text: 'A' }, { kind: 'user', text: 'Two' }, { kind: 'text', id: 'n', text: 'B' }, { kind: 'rewind', before: 3 })
    expect(rows).toMatchObject([{ text: 'One' }, { text: 'A' }])
  })

  it('gives a sent message the key it had', () => {
    const timeline = new Timeline()
    timeline.alias(1, 'sent:k')
    timeline.read(log({ kind: 'user', text: 'Hi' }))
    expect(timeline.rows[0]?.key).toBe('sent:k')
  })
})

it('does not show the engine\'s notices about its own terminal', () => {
  const timeline = new Timeline()
  timeline.read([{ seq: 1, at: '2026-12-21T07:00:00Z', event: { kind: 'notice', text: 'Terminal bypass (native_execution_unintercepted): the provider ran it.' } }])
  expect(timeline.rows).toEqual([])
})

it('keeps what a rewind replaced as a version of the new message', () => {
  const { rows } = read({ kind: 'user', text: 'Hi' }, { kind: 'text', text: 'Hello.' }, { kind: 'rewind', before: 1 }, { kind: 'user', text: 'Hi again' })
  expect(rows).toMatchObject([{ kind: 'user', text: 'Hi again', earlier: [{ text: 'Hi', answer: 'Hello.' }] }])
})

it('shows what another session sent, and how far it got', () => {
  const from = { kind: 'session', threadId: 'th_2', title: 'Docs' }
  const sent = { kind: 'inboxSent', inboxId: 1, from, relation: 'peer', text: 'The build is red', at: 0 }
  const [row] = read(sent).rows
  expect(row).toMatchObject({ kind: 'inbox', from: 'Docs', session: 'th_2', state: 'pending' })
  // The row that carries it to the agent is not the person's message.
  const { rows } = read(sent, { kind: 'text', id: 'm', text: 'Working' }, { kind: 'inboxState', inboxId: 1, state: 'delivered' }, { kind: 'user', text: 'framed', inboxIds: [1] })
  expect(rows.map((one) => one.kind)).toEqual(['text', 'inbox'])
})

describe('what the person said, and how long a turn worked', () => {
  const ask = { kind: 'approval', requestId: 'r', toolUseId: 'q', tool: 'AskUserQuestion', input: {} }
  const question = { ...call, id: 'q', name: 'AskUserQuestion' }

  it('keeps the answer to a question, and nothing of a skipped one', () => {
    const answered = read(question, ask, { kind: 'approvalResolved', requestId: 'r', decision: 'allow', message: 'Rye' }, { kind: 'toolResult', id: 'q', output: 'ok' })
    expect(tool(answered.rows[0])).toMatchObject({ answer: 'Rye', state: 'done' })
    const skipped = read(question, ask, { kind: 'approvalResolved', requestId: 'r', decision: 'deny', message: 'The person skipped the question.' })
    expect(tool(skipped.rows[0]).answer).toBeUndefined()
  })

  it('does not count the time a message waited as work', () => {
    const events = log({ kind: 'turnStart', turnId: 'a' }, { kind: 'turnEnd', turnId: 'a', status: 'success', durationMs: 20_000 })
    const timeline = new Timeline()
    timeline.read(events.map((event, at) => ({ ...event, at: `2026-12-24T07:00:0${at}Z` })))
    expect(timeline.rows[0]).toMatchObject({ durationMs: 1000 })
  })
})

describe('after the engine is killed and goes on by itself', () => {
  it('says one line, the true one', () => {
    const { rows } = read(
      { kind: 'user', text: 'slow cake' },
      { kind: 'turnStart', turnId: 'a' },
      { kind: 'text', id: 'm', text: 'Message 1' },
      { kind: 'turnEnd', turnId: 'a', status: 'interrupted', durationMs: 0 },
      { kind: 'notice', text: 'Nexus closed while this session was working.' },
      { kind: 'notice', text: 'Nexus restarted; resuming your turn.' },
      { kind: 'turnStart', turnId: 'b' },
      { kind: 'turnEnd', turnId: 'b', status: 'interrupted', durationMs: 0 },
      { kind: 'notice', text: "Claude Code couldn't reopen its saved copy of this conversation, so it continued from Nexus's copy." },
    )
    expect(rows.map((row) => (row.kind === 'note' ? row.text : row.kind))).toEqual(['user', 'text', 'Nexus restarted; resuming your turn.'])
  })

  it('goes by what a notice means, so other words change nothing', () => {
    const cut = { kind: 'notice', text: 'Closed.', noticeKind: { type: 'cut', by: 'quit' } }
    const events = [{ kind: 'user', text: 'slow cake' }, { kind: 'turnStart', turnId: 'a' }, { kind: 'text', id: 'm', text: 'Message 1' }, { kind: 'turnEnd', turnId: 'a', status: 'interrupted', durationMs: 0 }, cut]
    expect(read(...events).rows.at(-1)).toMatchObject({ kind: 'note', text: 'Closed.', cut: 'quit' })
    const on = read(...events, { kind: 'notice', text: 'Going on.', noticeKind: { type: 'resumed', after: 'restart' } }, { kind: 'turnStart', turnId: 'b' }, { kind: 'turnEnd', turnId: 'b', status: 'interrupted', durationMs: 0 })
    expect(on.rows.map((row) => (row.kind === 'note' ? row.text : row.kind))).toEqual(['user', 'text', 'Going on.'])
    expect(read({ kind: 'notice', text: 'The provider ran it.', audience: 'developer' }).rows).toEqual([])
    // Words that used to mean something mean nothing beside a kind.
    // A start that waits for a sign-in has its card, and leaves no line behind.
    expect(read({ kind: 'notice', text: 'Sign in to ChatGPT to start this session.', noticeKind: { type: 'signInWait', requestId: 'signin_a', agent: 'codex' } }).rows).toEqual([])
    expect(read({ kind: 'notice', text: 'Nexus closed while this session was working.', noticeKind: { type: 'moved' } }).rows).toMatchObject([{ kind: 'note', cut: undefined }])
  })

  it('keeps the silent command a notice tells of on its row', () => {
    const silent = { kind: 'notice', text: 'No output from "cargo test" (cmd-1) for 15 min.', noticeKind: { type: 'silent', id: 'cmd-1', name: 'cargo test', minutes: 15, delivered: true } }
    expect(read(silent).rows).toMatchObject([{ kind: 'note', silent: { id: 'cmd-1', minutes: 15 } }])
    expect(read({ kind: 'notice', text: 'Compacted the conversation.' }).rows[0]).not.toHaveProperty('silent')
  })
})

it('shows a voice call as a card, and an older one as its line', () => {
  const card = { kind: 'voiceCall', startedAt: 5, length: '4 min', line: '4 min · 1 question', acted: false, done: ['Asked: Fix it'], turns: [{ who: 'you', text: 'Fix it' }, { who: 'nexus', text: 'Done.' }, { who: 'you' }] }
  expect(read(card).rows).toMatchObject([{ kind: 'call', length: '4 min', startedAt: 5, acted: false, done: ['Asked: Fix it'], turns: [{ who: 'you', text: 'Fix it' }, { who: 'nexus', text: 'Done.' }] }])
  expect(read({ kind: 'voiceCall', line: '4 min' }).rows).toMatchObject([{ kind: 'note', text: 'Voice call: 4 min' }])
})
