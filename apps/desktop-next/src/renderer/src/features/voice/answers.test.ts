import { expect, test, vi } from 'vitest'
import type { Prompt, Row } from '@/models/sessions'
import { IDLE, NOTE_GAP, Notes } from './notes'
import { Progress, THINKING } from './progress'
import { cardOf, Relay, type Shown } from './relay'
import { type Answer, AnswerStream, BRIEF } from './stream'

// The rules alone, without the session's views.
vi.mock('@/features/session', () => import('../session/approval'))

// ---- An answer, sentence by sentence (./stream.ts)

const writing = (prose: string): Answer => ({ prose, writing: true })
const resting = (prose: string): Answer => ({ prose, writing: false })
const done = (prose: string): Answer => ({ prose, writing: false, end: { quiet: 'Done. The details are in the session.' } })
const LONG = 'First point is short. '.repeat(30)

test('the first sentence is said while the rest is written, and each once', () => {
  const stream = new AnswerStream('session')
  expect(stream.read(writing('I found the bug. It is in'))).toMatchObject({ sentences: ['I found the bug.'], paused: false, end: undefined })
  expect(stream.read(writing('I found the bug. It is in the parser. Fixing')).sentences).toEqual(['It is in the parser.'])
  expect(stream.read(done('I found the bug. It is in the parser. Fixing it now.'))).toMatchObject({ sentences: ['Fixing it now.'], end: '' })
})

test('a pause says what is left, and a stream that lands does not cut the sentence under way', () => {
  const stream = new AnswerStream('session')
  expect(stream.read(writing('A timeout. The')).sentences).toEqual(['A timeout.'])
  expect(stream.read(resting(''))).toMatchObject({ sentences: [], paused: false })
  expect(stream.read(resting('A timeout. The runner waits'))).toMatchObject({ sentences: ['The runner waits.'], paused: true })
  // Text that is not a continuation adds nothing.
  expect(stream.read(resting('Something else. Entirely.')).sentences).toEqual([])
})

test('past the budget the voice stops, says at the end where the rest is, and keeps it for "say more"', () => {
  const stream = new AnswerStream('session')
  const { sentences } = stream.read(writing(LONG))
  expect(sentences.join(' ').length).toBeLessThanOrEqual(BRIEF)
  expect(sentences.length).toBeGreaterThan(5)
  const end = stream.read(done(`${LONG}The code is below:\n\n\`\`\`sh\nls\n\`\`\`\n\nLast one.`))
  expect(end).toMatchObject({ sentences: [], end: 'The rest is in the session.' })
  const rest = stream.takeRest()
  expect(rest.filter((one) => one === 'First point is short.')).toHaveLength(30 - sentences.length)
  expect(rest.slice(-3)).toEqual(['The code is below:', 'The code is in the session.', 'Last one.'])
  expect(stream.takeRest()).toEqual([])
})

test('a first sentence that is too long alone is cut, and no word of it is lost', () => {
  const stream = new AnswerStream('session')
  const one = `${Array.from({ length: 80 }, (_, at) => `w${at}`).join(' ')}.`
  const [head] = stream.read(done(one)).sentences
  expect(head).toMatch(/…$/)
  const [rest] = stream.takeRest()
  expect(one.endsWith(rest!)).toBe(true)
  const from = one.length - rest!.length
  expect(from).toBeLessThanOrEqual(head!.length)
  expect(one[from - 1]).toBe(' ')
})

// ---- One turn in its session (./relay.ts)

const user = (seq: number, more: Partial<Extract<Row, { kind: 'user' }>> = {}): Row => ({ kind: 'user', key: `user:${seq}`, seq, text: 'go', images: [], ...more })
const text = (words: string, streaming?: boolean): Row => ({ kind: 'text', key: words, text: words, streaming })
const end = (status: string, error?: string): Row => ({ kind: 'end', key: 'end', seq: 20, status, error })
const tool = (id: string, name: string, input: Record<string, unknown>, state: Extract<Row, { kind: 'tool' }>['state'] = 'running', output?: string, children: Row[] = []): Row => ({ kind: 'tool', key: id, id, name, input, state, output, children })
const shows = (rows: Row[], prompts: Prompt[] = [], atRest = false): Shown => ({ rows, prompts, atRest })
const follow = (streams = true) => {
  const relay = new Relay(1, 10, streams)
  const stream = new AnswerStream('session')
  return (shown: Shown) => {
    const answer = relay.follow(shown)
    return answer && stream.read(answer)
  }
}

test("only the agent's prose after the person's own message is said: no tools, thinking or sub-agents", () => {
  const read = follow()
  const rows = [user(4), text('Old answer.'), user(11), { kind: 'thinking', key: 't', text: 'I should run it' } as Row, text('Running the tests.'), tool('a', 'Task', {}, 'running', undefined, [text("A sub-agent's notes.")])]
  expect(read(shows(rows))).toMatchObject({ sentences: ['Running the tests.'], paused: true })
  expect(read(shows([...rows, text('All 42 pass.'), end('completed')]))).toMatchObject({ sentences: ['All 42 pass.'], end: '' })
})

test('nothing is followed before the agent reads the message, and never for the message of another session', () => {
  const read = follow()
  expect(read(shows([user(4), text('Earlier.')]))).toBeUndefined()
  expect(read(shows([user(11, { from: 'Lead' }), end('completed')]))).toBeUndefined()
  // Sent into a turn that runs: what follows still answers the message before.
  expect(read(shows([user(4), user(11, { midTurn: true }), text('Of before.')]))).toBeUndefined()
})

test('a text that may be thinking is said only once it is whole', () => {
  const read = follow(false)
  expect(read(shows([user(11), text('Maybe I should. Then', true)]))!.sentences).toEqual([])
  expect(read(shows([user(11), text('It is fixed. Then done.')]))!.sentences).toEqual(['It is fixed.', 'Then done.'])
})

test('a turn without words, a stopped one and a failed one are said plainly', () => {
  const last = (...rows: Row[]) => follow()(shows([user(11), ...rows]))!.end
  expect(last(end('completed'))).toBe('Done. The details are in the session.')
  expect(last(text('Half way.'), end('interrupted'))).toBe('The agent stopped before it finished.')
  expect(last(end('error', '\nRate limited by the provider\nmore'))).toBe("The agent hit an error: Rate limited by the provider. It's in the session.")
})

const prompt = (more: Partial<Prompt> = {}): Prompt => ({ requestId: 'r1', kind: 'approval', summary: 'rm -rf build', options: [{ decision: 'allow', label: 'Allow' }, { decision: 'deny', label: 'Deny' }], ask: { tool: 'Bash', input: { command: 'rm -rf build' } }, ...more }) as Prompt

test('a card is announced once, and is in every read while it waits', () => {
  const read = follow()
  const shown = shows([user(11), text("I'll remove it.")], [prompt()])
  expect(read(shown)).toMatchObject({ waiting: 'The agent needs your input in the session: rm -rf build.', card: { request: 'r1', tool: 'Bash' } })
  const again = read(shown)!
  expect([again.waiting, again.card?.request]).toEqual([undefined, 'r1'])
  expect(read(shows([user(11), text("I'll remove it."), text('Done.'), end('completed')]))!.card).toBeUndefined()
})

test('what is not known yet, has no Allow on the screen, or is the app its own question, is never for voice', () => {
  expect(cardOf(prompt()).special).toBe(false)
  for (const more of [{ ask: undefined }, { options: [{ decision: 'deny', label: 'Deny' }] }, { kind: 'ui' }, { feature: 'review' }]) expect(cardOf(prompt(more as Partial<Prompt>)).special, JSON.stringify(more)).toBe(true)
})

// ---- What the call says by itself (./notes.ts, ./progress.ts)

const T0 = 1_000_000
const REST = ['Second point.', 'Third point.']

test('"say more" gives the rest once, right after the brief; after that it goes to the agent', () => {
  const notes = new Notes()
  notes.briefEnded(REST)
  expect([notes.offersMore('Read the rest.'), notes.offersMore('Fix it.')]).toEqual([true, false])
  expect(notes.asked('Say more.', T0)).toEqual(REST)
  expect(notes.asked('Say more.', T0)).toBeUndefined()
  notes.briefEnded(REST)
  expect(notes.asked('Now fix the parser.', T0)).toBeUndefined()
  expect(notes.asked('Say more.', T0)).toBeUndefined()
})

test('"status" gives the step, and an aside is never the answer to a card', () => {
  const notes = new Notes()
  expect(notes.besideCard('Postgres.')).toBeUndefined()
  expect(notes.besideCard('Status?')).toEqual([])
  notes.read({ now: 'Running the tests.' })
  expect(notes.asked('What are you doing?', T0)).toEqual(['Running the tests.'])
  expect([notes.duringWork('Say more.'), notes.duringWork('Use Postgres instead.')]).toEqual(['Running the tests.', undefined])
  notes.briefEnded(REST)
  expect(notes.besideCard('Say more.')).toEqual(REST)
  notes.read({})
  expect(notes.asked('Status', T0)).toEqual([IDLE])
})

test('a progress note comes only when the person turned them on, after 20 quiet seconds, once', () => {
  const news = { now: 'Editing a.rs.', milestone: 'Changed a.rs.' }
  const off = new Notes()
  off.asked('Fix it.', T0)
  off.read(news)
  expect(off.due(true, T0 + NOTE_GAP * 3)).toBeUndefined()
  const notes = new Notes()
  notes.auto = true
  notes.asked('Fix it.', T0)
  notes.voiced(T0 + 5_000)
  notes.read(news)
  const at = T0 + 5_000 + NOTE_GAP
  expect(notes.due(true, at - 1)).toBeUndefined()
  notes.heard(true)
  expect(notes.due(true, at)).toBeUndefined()
  notes.heard(false)
  expect(notes.due(false, at)).toBeUndefined()
  expect(notes.due(true, at)).toBe('Changed a.rs.')
  expect(notes.due(true, at + NOTE_GAP * 2)).toBeUndefined()
  notes.read(news)
  notes.asked('Also the docs.', at)
  expect(notes.due(true, at + NOTE_GAP * 3)).toBeUndefined()
})

test('the step under way is one short sentence, and never the name of a tool', () => {
  const now = (...rows: Row[]) => new Progress().read([user(1), ...rows]).now
  expect(now()).toBe(THINKING)
  expect(now(tool('a', 'Bash', { command: 'cargo nextest run -p voice' }))).toBe('Running the tests.')
  expect(now(tool('b', 'Edit', { file_path: 'crates/voice/src/stream.rs' }))).toBe('Editing stream.rs.')
  expect(now(tool('c', 'Grep', { pattern: 'BRIEF' }))).toBe('Reading the code.')
  expect(now(tool('d', 'Bash', { command: 'git status' }))).toBe('Running a command.')
  expect(now(tool('e', 'mcp__linear__get_issue', {}))).toBe('Using a tool.')
  expect(now(tool('f', 'Task', {}, 'running', undefined, [tool('g', 'Edit', { file_path: 'a.rs' })]))).toBe('Editing a.rs.')
  expect(now(tool('h', 'TodoWrite', { todos: [{ content: 'Find the bug', status: 'completed' }, { content: 'Fix the parser', status: 'in_progress' }] }, 'done'))).toBe('Working on: Fix the parser.')
  expect(now(tool('i', 'Bash', { command: 'ls' }, 'done'), end('completed'))).toBeUndefined()
})

test('each milestone is news once, and what was there before is none', () => {
  const progress = new Progress()
  const rows = [user(1), tool('old', 'Edit', { file_path: 'src/old.rs' }, 'done')]
  const next = (...more: Row[]) => (rows.push(...more), progress.read([...rows]).milestone)
  expect(next()).toBeUndefined()
  expect(next(tool('a', 'Edit', { file_path: 'src/parser.rs' }, 'done'))).toBe('Changed parser.rs.')
  expect(next()).toBeUndefined()
  expect(next(tool('b', 'Bash', { command: 'cargo test' }, 'done', 'test result: ok. 12 passed; 0 failed'))).toBe('The tests passed.')
  expect(next(tool('c', 'Bash', { command: 'npm test' }, 'done', 'Tests: 1 failed, 4 passed'))).toBe('The tests failed.')
  expect(next(tool('d', 'Bash', { command: 'ls' }, 'done'))).toBeUndefined()
  expect(next(tool('e', 'Bash', { command: 'cargo build' }, 'failed'))).toBe('A command failed.')
  expect(next(tool('f', 'TodoWrite', { todos: [{ content: 'Find the bug', status: 'completed' }] }, 'done'))).toBe('Finished: Find the bug.')
})
