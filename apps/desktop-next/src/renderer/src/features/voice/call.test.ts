import { beforeEach, expect, test, vi } from 'vitest'
import { Call, CANT_HEAR, type Command, ECHO_TAIL, RETRY, type Reply, SILENT, STEERED, WEAK, WORD_LEVEL, YIELD } from './call'
import { APPROVED, ASK_AGAIN, type Card, CONFIRM, LEFT, readBack } from './cards'

// The rules alone, without the session's views.
vi.mock('@/features/session', () => import('../session/approval'))

// The call on a made-up clock: the commands stand in for the ears, the voice and the timers.

let call: Call
let log: Command[]
let clock: number
beforeEach(() => {
  clock = 1_000
  call = new Call(clock)
  log = []
})
const run = () => {
  const commands = call.takeCommands()
  log.push(...commands)
  return commands
}
type Of<K extends Command['do']> = Extract<Command, { do: K }>
const all = <K extends Command['do']>(kind: K) => (run(), log.filter((one): one is Of<K> => one.do === kind))
const last = <K extends Command['do']>(kind: K) => all(kind).at(-1)!
const asked = () => all('ask').map(({ words }) => words)
const turn = () => last('ask').turn
/** What the voice got: `|` closes an utterance. */
const voiced = () => (run(), log.flatMap((one) => (one.do === 'speak' || one.do === 'more' ? one.text : one.do === 'finish' ? '|' : [])))
const fire = (ms: number) => (call.fired(all('later').findLast((one) => one.ms === ms)!.timer, clock), run())
const open = () => (call.earsOpened(last('open').opening, clock), run())
const hears = (words: string) => (call.heardTurn(words, clock), run())
const replies = (reply: Reply) => (call.turnEnded(turn(), reply, clock), run())
const said = () => (call.spoken(last('speak').turn, clock), run())

const listening = () => (call.start(), open())
const ANSWER = 'The Uber is about sixty four dollars, so it needs Face ID.'
const speaking = () => (listening(), hears('Book the Uber.'), replies({ say: ANSWER }), expect(call.state).toBe('speaking'))
const streaming = () => (listening(), hears('Book the Uber.'), call.streamed(turn(), 'Sure.'), run())

test('it opens the microphone only on start, shows the live words, asks the turn, says the answer and listens again', () => {
  expect(run()).toEqual([])
  listening()
  expect(call.state).toBe('listening')
  call.heardLevel(0.4, clock)
  expect(call.takeLevel()).toBe(0.4)
  call.heardWords('find a gift', clock)
  expect(call.heard).toBe('find a gift')
  hears('Find a gift for Ana.')
  expect(asked()).toEqual(['Find a gift for Ana.'])
  expect(call.state).toBe('thinking')
  replies({ say: 'On it.' })
  expect(call.said).toBe('On it.')
  call.word(turn())
  expect(call.takeLevel()).toBe(WORD_LEVEL)
  said()
  expect(call.state).toBe('listening')
})

test('it says why when the agent does not answer, and keeps listening', () => {
  listening()
  hears('Hello?')
  replies({ problem: 'No answer came.' })
  expect([call.state, call.problem]).toEqual(['listening', 'No answer came.'])
})

test('talking over it stops at once, settles, and then listens; a late end of that voice changes nothing', () => {
  speaking()
  const old = turn()
  call.heardWords('wait no stop please', clock)
  expect(run().map((one) => one.do)).toEqual(['hush', 'later'])
  call.turnEnded(old, { say: 'Stale.' }, clock)
  call.spoken(old, clock)
  expect(call.state).toBe('interrupted')
  fire(YIELD)
  expect(call.state).toBe('listening')
})

test('the turn that interrupted it is asked once it settled, typed or spoken', () => {
  speaking()
  hears('Actually make it Friday instead.')
  expect(call.state).toBe('interrupted')
  fire(YIELD)
  expect(asked().at(-1)).toBe('Actually make it Friday instead.')
  // Typed words are the person's, also when they repeat the answer.
  replies({ say: ANSWER })
  call.typeWords('about sixty four dollars', clock)
  run()
  fire(YIELD)
  expect(asked().at(-1)).toBe('about sixty four dollars')
})

test('its own voice from the speakers neither stops it nor is asked, while it speaks and right after', () => {
  speaking()
  call.heardWords('the uber is about sixty four', clock)
  hears('The Uber is about sixty four dollars.')
  expect(call.state).toBe('speaking')
  said()
  clock += 800
  call.heardWords('about sixty four dollars', clock)
  expect(call.heard).toBe('Book the Uber.')
  hears('About sixty four dollars, so it needs Face ID.')
  expect(asked()).toEqual(['Book the Uber.'])
  // A question of the person's right after is asked, and past the tail the same words are theirs.
  clock += ECHO_TAIL
  hears('It needs Face ID?')
  expect(asked().at(-1)).toBe('It needs Face ID?')
})

test('the turn that opened while it spoke stays its echo until it ends', () => {
  speaking()
  call.heardWords('the uber is about', clock)
  said()
  clock += ECHO_TAIL + 1_000
  hears('The Uber is about sixty four dollars.')
  expect(asked()).toHaveLength(1)
  hears('The Uber is about sixty four dollars?')
  expect(asked()).toHaveLength(2)
})

test('words while the agent works steer it, and it says that it heard', () => {
  listening()
  hears('Fix the tests.')
  hears('Only the parser.')
  expect(asked()).toEqual(['Fix the tests.', 'Only the parser.'])
  expect(voiced()).toEqual([STEERED, '|'])
  replies({ say: 'All fixed.' })
  said()
  expect(voiced()).toEqual([STEERED, '|', 'All fixed.', '|'])
  call.end(clock)
  expect(all('close')).toHaveLength(1)
})

test('mute closes the microphone and lets Nexus finish; unmute opens it again', () => {
  speaking()
  call.toggleMute(clock)
  expect(run().at(-1)!.do).toBe('close')
  call.heardWords('ignored now because muted', clock)
  hears('Ignored too.')
  expect(call.state).toBe('speaking')
  said()
  expect(call.state).toBe('muted')
  call.toggleMute(clock)
  open()
  expect(call.state).toBe('listening')
  expect(asked()).toHaveLength(1)
})

test.each([
  ['denied', "Nexus can't use the microphone."],
  ['unavailable', "Voice isn't available here. Click Type to continue."],
  ['no-microphone', 'No microphone found. Click Type to continue.'],
] as const)('a microphone that is %s says why', (problem, words) => {
  call.start()
  call.earsFailed(last('open').opening, problem)
  expect([call.state, call.problem]).toEqual(['cant-hear', words])
})

test('digital silence reads as a microphone that is off, and recovers', () => {
  listening()
  call.heardLevel(0, clock)
  clock += CANT_HEAR + 1
  call.heardLevel(0, clock)
  expect([call.state, call.problem]).toEqual(['cant-hear', SILENT])
  call.heardLevel(0.1, clock)
  expect([call.state, call.problem]).toEqual(['listening', undefined])
})

test('a lost connection says so, and tries again', () => {
  listening()
  call.heardLost()
  run()
  expect([call.state, call.problem]).toEqual(['poor', WEAK])
  fire(RETRY)
  open()
  expect(call.state).toBe('listening')
})

test('ending stops the voice and keeps the words; an answer that still comes lands unspoken', () => {
  listening()
  hears("What's happening with dinner?")
  clock += 240_000
  call.end(clock)
  expect(run().at(-1)!.do).toBe('close')
  expect([call.state, call.record()]).toEqual(['ended', undefined])
  call.turnEnded(turn(), { say: 'Booked.' }, clock)
  expect(voiced()).toEqual([])
  expect(call.record()).toMatchObject({ startedAt: 1_000, endedAt: 241_000, turns: [{ who: 'you' }] })
  hears('Too late.')
  call.end(clock + 5_000)
  expect(run()).toEqual([])
  expect(asked()).toHaveLength(1)
})

test('an answer is said sentence by sentence as it streams, and the end adds only what is left', () => {
  streaming()
  call.streamed(turn(), 'It is booked.')
  replies({ say: 'The rest is in the session.' })
  expect(voiced()).toEqual(['Sure.', 'It is booked.', 'The rest is in the session.', '|'])
  call.end(clock)
  expect(call.record()!.turns.map(({ who }) => who)).toEqual(['you', 'nexus'])
})

test('the caption and the echo keep only the words that the voice began', () => {
  streaming()
  call.streamed(turn(), 'The Uber is about sixty four dollars.')
  expect(call.caption().text).toBe('Sure. The Uber is about sixty four dollars.')
  call.progress(turn(), 0)
  expect(call.caption().text).toBe('')
  call.progress(turn(), 3)
  const { text, now } = call.caption()
  expect([text, call.said.slice(...now!)]).toEqual(['Sure. The Uber', 'Uber'])
  // Words that were not said yet are the person's.
  call.heardWords('about sixty four dollars', clock)
  expect(call.state).toBe('interrupted')
  // What still streams for that turn is not said.
  const count = voiced().length
  call.streamed(turn(), 'More.')
  expect(voiced()).toHaveLength(count)
})

// ---- "Answer cards by voice"

const bash = (request: string, command: string): Card => ({ request, tool: 'Bash', summary: command, input: { command } })
const question = (request: string, text: string): Card => ({ request, tool: 'AskUserQuestion', summary: text, input: { questions: [{ question: text }] } })
const answers = () => all('card').map(({ request, answer }) => [request, answer])
const working = ({ on = true, touchId = true } = {}) => {
  call.answersCards = on
  call.touchId = touchId
  listening()
  hears('Fix the test.')
}
const shown = (card: Card) => (call.card(1, card), run(), said())

test('a low-risk card is read back, and only a clear verb after that approves it', () => {
  working()
  const card = bash('req-1', 'cargo test')
  call.card(1, card)
  expect(voiced()).toEqual([readBack(card, true), '|'])
  // Not yet: it is being read back.
  expect(call.cardWaits()).toBe(false)
  said()
  expect(call.state).toBe('needs-you')
  // The same card read again is not said again.
  call.card(1, card)
  expect(run()).toEqual([])
  hears('Yes, approve.')
  expect(answers()).toEqual([['req-1', { kind: 'allow', confirm: false }]])
  expect(voiced()).toContain(APPROVED)
  expect(asked()).toEqual(['Fix the test.'])
  said()
  expect(call.state).toBe('thinking')
})

test('an unclear answer is asked again once, then left for the screen, where voice no longer answers it', () => {
  working()
  shown(bash('req-1', 'cargo test'))
  hears('Yes.')
  expect(voiced().at(-2)).toBe(ASK_AGAIN)
  said()
  hears('Hmm, maybe.')
  expect(voiced().at(-2)).toBe(LEFT)
  said()
  clock += ECHO_TAIL + 1
  hears('Approve.')
  expect(answers()).toEqual([])
  expect(asked().at(-1)).toBe('Approve.')
})

test('a risky card needs Touch ID to be approved, and without Touch ID voice never approves it', () => {
  working()
  shown(bash('req-1', 'gh pr merge 12'))
  hears('Approve.')
  expect(answers()).toEqual([['req-1', { kind: 'allow', confirm: true }]])
  expect(voiced()).toContain(CONFIRM)
})
test('a risky card on a computer without Touch ID is left for the screen, and may still be denied', () => {
  working({ touchId: false })
  shown(bash('req-1', 'gh pr merge 12'))
  hears('Approve.')
  expect(answers()).toEqual([])
  expect(voiced()).toContain(LEFT)
  said()
  call.card(1, undefined)
  shown(bash('req-2', 'git push origin main'))
  hears('No.')
  expect(answers()).toEqual([['req-2', { kind: 'deny' }]])
})

test('a question takes free words, and an aside beside it is not its answer', () => {
  working()
  shown(question('req-q', 'Which database?'))
  expect(call.besideCard(['Running the tests.'])).toBe(true)
  expect(answers()).toEqual([])
  said()
  expect(call.cardWaits()).toBe(true)
  hears('Postgres, the managed one.')
  expect(answers()).toEqual([['req-q', { kind: 'text', text: 'Postgres, the managed one.' }]])
})

test('a late "approve" never reaches a newer card, nor one that is read back or talked over', () => {
  working()
  shown(bash('req-1', 'cargo test'))
  call.card(1, undefined)
  call.card(1, bash('req-2', 'cargo build'))
  run()
  hears('Approve.')
  expect(answers()).toEqual([])
  // Talked over, the card is left for the screen.
  call.interrupt()
  fire(YIELD)
  hears('Approve.')
  expect(answers()).toEqual([])
})

test('a card during a note is read back after it, and binds only then', () => {
  working()
  expect(call.note(1, 'The tests ran.')).toBe(true)
  call.card(1, bash('req-1', 'cargo test'))
  expect(voiced()).toEqual(['The tests ran.', '|'])
  said()
  expect(call.cardWaits()).toBe(false)
  said()
  expect(call.cardWaits()).toBe(true)
})

test('with it off, a card is only announced, and "approve" is a message like any other', () => {
  working({ on: false })
  call.card(1, bash('req-1', 'cargo test'))
  expect(run()).toEqual([])
  call.waits(1, 'The agent needs your input in the session: cargo test.')
  said()
  hears('Approve.')
  expect(answers()).toEqual([])
  expect(asked().at(-1)).toBe('Approve.')
})
