import { execFileSync } from 'node:child_process'
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import type { Auth } from '../src/host/auth'
import type { SessionPush, WatchItem } from '../src/shared/nexus-kit/protocol/client'
import type { OperationName, Operations, QueuedMessage, StoredEvent } from '../src/shared/nexus-kit/protocol/types'
import { fakeEnv } from './env'

// Stop pressed right after Send, many times, on a real engine and with no window:
//   NEXUS_HOST_BINARY=<nexus-host> npx tsx --tsconfig tsconfig.web.json dev/core-stop-race.ts [seconds] [cases]
//
// After each Stop the message is with the agent, or it waits, and never both. Resume sends one that waits, and then the
// agent has it once. The chat, read by the app's own code, shows it once at every moment. What the agent really got is
// written down by the agent, so nobody has to believe the engine about it. A try that breaks a rule prints what the
// engine logged: kinds and numbers, no words of anybody.

const host = resolve(process.env.NEXUS_HOST_BINARY ?? 'resources/bin/nexus-host')
if (!existsSync(host)) throw new Error(`There is no engine at ${host}. Set NEXUS_HOST_BINARY.`)
const seconds = Number(process.argv[2] ?? 50)
const DELAYS = [0, 5, 20, 50, 100, 200]
/** When the message is sent. `slow git`: writing down what a turn changed takes a while, as in a large project. */
const CASES = ['at rest', 'as a turn ends', 'as a turn ends, slow git', 'behind a turn', 'as its own turn begins', 'as its own turn begins, slow git', 'first of a session', 'after a restart of the agent', 'after a question'] as const
type Case = (typeof CASES)[number]
/** `after a question` is played by the repository's own stand-in for Claude Code, which can ask (`NEXUS_FAKE_CLAUDE`). */
const other = process.env.NEXUS_FAKE_CLAUDE && resolve(process.env.NEXUS_FAKE_CLAUDE)
const asks = process.argv[3] === 'after a question'
if (asks && !other) throw new Error('Set NEXUS_FAKE_CLAUDE.')
const chosen = asks ? (['after a question'] as const) : CASES.filter((name) => name !== 'after a question' && (process.argv.length < 4 || process.argv.slice(3).includes(name)))
const slow = chosen.length > 0 && chosen.every((name) => name.endsWith('slow git'))

const { env, home, remove } = await fakeEnv('http://127.0.0.1:9', async (home) => {
  const bin = join(home, 'bin')
  await mkdir(bin)
  const agent = join(bin, 'agent.mjs')
  await writeFile(agent, `import { appendFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
await import(${JSON.stringify(new URL('steps-agent.mjs', import.meta.url).href)})
createInterface({ input: process.stdin }).on('line', (line) => {
  const said = JSON.parse(line)
  if (said.type === 'user') appendFileSync(${JSON.stringify(join(home, 'got.txt'))}, JSON.stringify(said.message.content) + '\\n')
})
`)
  await writeFile(join(bin, 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${agent}' "$@"\n`, { mode: 0o755 })
  if (asks) await writeFile(join(bin, 'claude'), `#!/bin/sh\nexport FAKE_CLAUDE_SLOW_MS=1000\ncase "$*" in *--input-format*) tee -a '${join(home, 'got.txt')}' | '${other}' "$@";; *) exec '${other}' "$@";; esac\n`, { mode: 0o755 })
  if (slow) await writeFile(join(bin, 'git'), `#!/bin/sh\nsleep 0.15\nexec /usr/bin/git "$@"\n`, { mode: 0o755 })
  return { PATH: `${bin}:${process.env.PATH}` }
})
for (const name of Object.keys(process.env)) if (!(name in env)) delete process.env[name]
Object.assign(process.env, env)

const { LocalService, wsTransport } = await import('../src/host/local')
// The page's own code. Its files belong to another TypeScript project than this script, so they are found by name.
interface Said {
  kind: string
  text: string
}
const page = '../src/renderer/src'
const { Timeline } = (await import(`${page}/models/sessions/timeline.ts`)) as { Timeline: new () => { rows: readonly Said[]; read(events: readonly StoredEvent[]): void } }
const { withoutWaiting } = (await import(`${page}/features/session/conversation.ts`)) as { withoutWaiting(rows: readonly Said[], queue: readonly QueuedMessage[]): readonly Said[] }
const { SessionStore } = await import('../src/shared/nexus-kit/protocol/session-store')
const { Client } = await import('../src/shared/nexus-kit/protocol/client')
const { interrupt, keepThenStop } = await import('../src/shared/stop')
const { newIdempotencyKey } = await import('../src/shared/nexus-kit/idempotency-key')
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
async function until<T>(what: string, look: () => T | undefined | false, limit = 20_000): Promise<T> {
  for (const end = Date.now() + limit; ; await wait(5)) {
    const seen = look()
    if (seen) return seen
    if (Date.now() > end) throw new Error(`${what}: not in ${limit / 1000} s`)
  }
}

const local = new LocalService({ engineSignIn: () => null, goesWithout: true } as unknown as Auth, host, { version: '0.0.0', packaged: false })
await local.start()
await until('the engine', () => local.view.state === 'ready', 60_000)
const core = local.core()
const client = new Client({ client: { name: 'stop-race', version: '0' }, tokens: async () => (await core.token()) ?? '' }, wsTransport(() => core.open() as never))
const call = <Name extends OperationName>(name: Name, args: Omit<Operations[Name]['args'], 'idempotencyKey'>) =>
  client.call(name, { ...args, idempotencyKey: newIdempotencyKey() } as never) as Promise<Operations[Name]['answer']>

/** How often the agent got a message with these words. */
const got = (words: string) => (existsSync(join(home, 'got.txt')) ? readFileSync(join(home, 'got.txt'), 'utf8').split(words).length - 1 : 0)

/** The lines the agent read with these words. All of them are this script's own. */
const heard = (words: string) => readFileSync(join(home, 'got.txt'), 'utf8').split('\n').filter((line) => line.includes(words)).map((line) => `    ${line.slice(0, 900)}`).join('\n')

/** A session as the page follows it: its events as they come, and what it says of now. */
class Session {
  readonly #store
  readonly timeline = new Timeline()
  readonly #watch
  constructor(readonly id: string) {
    this.#store = new SessionStore(id)
    this.#watch = client.watchSession(id, 0, (item: WatchItem<SessionPush>) => {
      if (this.#store.take(item)) this.timeline.read(this.events)
    })
  }
  get events() {
    return this.#store.events
  }
  get queue() {
    return this.#store.queue ?? []
  }
  get prompts() {
    return this.#store.prompts
  }
  get works() {
    return this.#store.phase.kind === 'catchingUp' || this.#store.currentTurn !== undefined
  }
  /** How often the chat and the list over the box show these words. */
  shown(words: string) {
    const rows = withoutWaiting(this.timeline.rows, this.queue).filter((row) => row.kind === 'user' && row.text.includes(words)).length
    return { chat: rows, waits: this.queue.filter(({ text }) => text.includes(words)).length }
  }
  rest = async () => {
    for (let still = 0; still < 40; still++) {
await until('the end of a turn', () => !this.works)
      await wait(10)
      if (this.works) still = 0
    }
  }
  ends = () => this.events.filter(({ event }) => event.kind === 'turnEnd').length
  end = () => this.#watch.end()
}

const project = join(home, 'bakery')
mkdirSync(project)
writeFileSync(join(project, 'README.md'), '# Bakery\n')
const git = (...words: string[]) => execFileSync('/usr/bin/git', ['-c', 'user.name=T', '-c', 'user.email=t@example.com', ...words], { cwd: project, stdio: 'ignore' })
git('init', '-b', 'main')
git('add', '.')
git('commit', '-m', 'First')
const { id: bakery } = (await call('addProject', { folder: project, picked: true })).project
const start = async (text: string) => new Session((await call('createSession', { project: bakery, text, agent: 'claude', provider: 'subscription:claude:own' })).row.id)

const tally: Record<string, number> = {}
const count = (what: string) => (tally[what] = (tally[what] ?? 0) + 1)
let tries = 0
let broken = 0

async function once(session: Session | undefined, kind: Case, delay: number): Promise<Session> {
  const mine = ++tries
  const name = `m${mine}_`
  const words = `${name} ${asks ? 'slow' : 'take 1 seconds'}`
  const from = session?.events.length ?? 0
  const answers: string[] = []
  const began = Date.now()
  const note = (what: string) => (value?: unknown) => void answers.push(`${Date.now() - began} ms: ${what}${value instanceof Error ? ` refused: ${value.message}` : value && typeof value === 'object' ? ` ${JSON.stringify(value)}` : ''}`)
  let twice = false
  if (kind === 'first of a session' || !session) {
    session?.end()
    session = await start(words)
    note('started')()
  } else if (kind.startsWith('as its own turn begins')) {
    // It waited behind a turn, and goes by itself.
    const ends = session.ends()
    await call('sendSessionMessage', { session: session.id, text: 'take 1 seconds' })
    await until('a turn', () => session!.works)
    await call('sendSessionMessage', { session: session.id, text: words, delivery: 'wait' }).then(note('Send'), note('Send'))
    await until('the end of the turn before it', () => session!.ends() > ends)
    note('The turn before it ended')()
  } else {
    if (kind === 'after a restart of the agent') {
      await call('stopSession', { session: session.id, restart: false })
      await wait(300)
    }
    if (kind.startsWith('as a turn ends')) {
      const ends = session.ends()
      await call('sendSessionMessage', { session: session.id, text: 'quick' })
      await until('a quick turn', () => session!.ends() > ends)
    }
    if (kind === 'after a question') {
      const ends = session.ends()
      await call('sendSessionMessage', { session: session.id, text: 'use a tool' })
      const { requestId } = await until('a question', () => session!.prompts[0])
      await call('answerSessionPrompt', { session: session.id, requestId, decision: 'allow' })
      await until('the end of the turn with a question', () => session!.ends() > ends)
    }
    if (kind === 'behind a turn') {
      await call('sendSessionMessage', { session: session.id, text: 'take 1 seconds' })
      await until('a turn', () => session!.works)
      await wait(850)
    }
    void call('sendSessionMessage', { session: session.id, text: words, ...(kind === 'behind a turn' && { delivery: 'wait' as const }) }).then(note('Send'), note('Send'))
  }
  await wait(delay)
  note('Stop pressed')()
  await keepThenStop(client, session.id, interrupt(client, session.id)).then(note('Stop'), note('Stop'))
  const look = setInterval(() => {
    const { chat, waits } = session!.shown(name)
    twice ||= chat + waits > 1
  }, 5)
  const wrong: string[] = []
  try {
    await session.rest()
    const before = got(name)
    const { chat, waits } = session.shown(name)
    if (chat + waits > 1) wrong.push('it stands in the chat and waits')
    if (chat + waits === 0) wrong.push('it is nowhere')
    if (before > 1) wrong.push('the agent got it twice before Resume')
    if (waits && before) wrong.push('it waits, and the agent has it')
    // A person goes on in one of three ways: Resume at once, Resume a while later, or a new message, which it follows.
    const way = mine % 3 === 0 ? 'Resume a while later' : mine % 3 === 1 ? 'Resume' : 'a new message'
    if (waits) {
      const { turn } = session.queue.find(({ text }) => text.includes(name))!
      if (way === 'Resume a while later') await wait(4_000)
      note(`${way}, pressed`)()
      if (way === 'a new message') await call('sendSessionMessage', { session: session.id, text: `n${mine}_new quick` }).then(note(way), note(way))
      else await call('changeQueuedMessage', { session: session.id, message: turn, change: { kind: 'sendNow' } }).then(note(way), note(way))
      await until('the message goes', () => session!.queue.length === 0)
      await until('the agent has it', () => got(name) > before, 5_000).catch(() => wrong.push(`${way} did not send it`))
      await session.rest()
      const fresh = got(`n${mine}_new`)
      if (way === 'a new message' && fresh !== 1) wrong.push(`THE AGENT GOT THE NEW MESSAGE ${fresh} TIMES`)
      const after = got(name)
      if (after > 1) wrong.push(`THE AGENT GOT IT ${after} TIMES, with ${way}`)
      const at = session.shown(name)
      if (at.chat !== 1 || at.waits) wrong.push(`after ${way} it stands ${at.chat} times in the chat and ${at.waits} times in the list`)
    }
    count(waits ? `it waited, and went with ${way}` : before ? 'the agent had it, and stopped' : 'stopped before the agent had it')
  } catch (error) {
    wrong.push((error as Error).message)
  }
  clearInterval(look)
  if (twice && !wrong.length) wrong.push('for a moment it stood in the chat and in the list')
  if (wrong.length) {
    const engines = wrong.every((one) => one.startsWith('THE AGENT GOT'))
    broken++
    for (const one of wrong) count(`✗ ${one}`)
    if (broken <= 6) {
      const log = session.events.slice(from).map(({ seq, at, event, turn }) => {
        const { kind, text, ...rest } = event as Record<string, unknown>
        return `    ${at} ${seq} ${String(kind)}${typeof text === 'string' ? (text.includes(name) ? ' (the message)' : ' (other words)') : ''} ${turn ?? ''} ${JSON.stringify(rest).slice(0, 160)}`
      })
      console.log(`${engines ? '✗ the engine:' : '✗'} ${kind}, Stop ${delay} ms after Send: ${wrong.join('; ')}\n  answers\n    ${answers.join('\n    ')}\n  what the agent got, all of it\n${heard(name)}\n  the engine's log\n${log.join('\n')}`)
    }
  }
  return session
}

const over = Date.now() + seconds * 1000
/** Sessions side by side: as many as keep this computer busy, and no more. */
await Promise.all(chosen.flatMap((kind) => Array.from({ length: Math.max(1, Math.round(4 / chosen.length)) }, async (_, lane) => {
  let session: Session | undefined = kind === 'first of a session' ? undefined : await start('quick')
  await session?.rest()
  for (let at = lane; Date.now() < over; at++) {
    const delay = DELAYS[at % DELAYS.length]!
    session = await once(session, kind, delay)
    await session.rest()
  }
})))
console.log(`${broken ? '✗' : '✓'} ${tries} times Stop right after Send (${chosen.join(', ')}), ${broken} against the rules`)
for (const [what, times] of Object.entries(tally).sort(([, a], [, b]) => b - a)) console.log(`  ${times} × ${what}`)
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${chosen.join(', ')}: ${tries} tries, ${broken} wrong. ${JSON.stringify(tally)}\n`)
client.close()
local.stop()
await remove().catch(() => {})
process.exit(broken ? 1 : 0)
