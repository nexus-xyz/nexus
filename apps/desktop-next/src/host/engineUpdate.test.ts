import { expect, it, onTestFinished } from 'vitest'
import type { Holding } from '@shared/contract'
import { heldBy, refusedForUpdate, throughUpdates, waitsWords } from '@shared/engineUpdate'
import { CallError, type Client } from '@shared/nexus-kit/protocol/client'
import { atWork, reserve } from './engineUpdate'

const refusal = (message: string, code?: string) => new CallError('refused', message, { type: 'server_error', code: code ?? 'server_error', message } as never)

/** An engine: what `host_status` says, what it refuses, and its rows and terminals. */
function engine({ status = { sessions: [] }, refuses = {}, rows = [], terminals = () => [], features = ['reserve'], core = [], elsewhere = [] }: { status?: object; refuses?: Record<string, string>; rows?: object[]; terminals?(looks: number): object[]; features?: string[]; core?: string[]; elsewhere?: Holding[] }) {
  const asked: string[] = []
  let looks = 0
  const ask = async (call: string, args: Record<string, unknown>) => {
    const name = [call, args.for].filter(Boolean).join(' ')
    asked.push(name)
    if (refuses[name]) throw new Error(refuses[name])
    return status
  }
  const client = {
    hello: () => ({ features: core }),
    call: async (name: string, args: { terminal?: string }) => {
      if (name === 'closeTerminal') return void asked.push(`close ${args.terminal}`)
      if (name === 'listSessions') return { rows: rows.map((row, at) => ({ id: `s${at}`, title: `Session ${at}`, busy: false, openPrompts: 0, queued: 0, ...row })) }
      if (name === 'listTerminals') return { terminals: terminals(++looks) }
      throw refusal('Unknown.', 'unknown_call')
    },
  } as unknown as Client
  return { asked, atWork: () => atWork(ask as never, client, { version: '1', features }, elsewhere), reserve: () => reserve(ask as never, client, { version: '1', features }, elsewhere) }
}

it('reserves an engine that has nothing to do, also against a sleep, which a busy terminal refuses', async () => {
  const one = engine({ rows: [{}] })
  expect(await one.reserve()).toEqual([])
  expect(one.asked).toEqual(['host_status', 'host_reserve sleep', 'host_reserve update'])
})

it('reserves nothing while a turn runs or a question is open', async () => {
  const turn = engine({ status: { sessions: [{ id: 's0', title: 'Fix it' }] } })
  expect(await turn.reserve()).toEqual([{ kind: 'turn', session: 's0', title: 'Fix it' }])
  const question = engine({ rows: [{}, { openPrompts: 1 }] })
  expect(await question.reserve()).toEqual([{ kind: 'question', session: 's1', title: 'Session 1' }])
  const command = engine({ rows: [{}], terminals: () => [{ state: 'awaitingUser', command: 'npm test' }] })
  expect(await command.reserve()).toMatchObject([{ kind: 'question' }])
  expect([turn, question, command].flatMap(({ asked }) => asked).filter((name) => name.startsWith('host_reserve'))).toEqual([])
})

it('counts an open terminal as busy where nobody can tell', async () => {
  const shell = engine({ rows: [{}], terminals: () => [{ state: 'running' }, { state: 'completed' }] })
  expect(await shell.reserve()).toEqual(process.platform === 'linux' ? [] : [{ kind: 'terminal', session: 's0' }])
})

it('closes a hidden command of an older app that hangs, before it asks, and no other', async () => {
  const { platform } = process
  onTestFinished(() => void Object.defineProperty(process, 'platform', { value: platform }))
  Object.defineProperty(process, 'platform', { value: 'win32' })
  const hung = { id: 't1', state: 'running', command: 'git remote', cols: 500, rows: 50, head: 4, createdAt: new Date(Date.now() - 300_000).toISOString() }
  const one = engine({ rows: [{}], terminals: (looks) => (looks > 1 ? [] : [hung]) })
  expect(await one.reserve()).toEqual([])
  expect(one.asked).toEqual(['host_status', 'close t1', 'host_reserve sleep', 'host_reserve update'])
  for (const other of [{ cols: 120 }, { rows: 24 }, { head: 90 }, { createdAt: new Date().toISOString() }]) {
    const runs = engine({ rows: [{}], terminals: () => [{ ...hung, ...other }] })
    expect(await runs.reserve()).toMatchObject([{ kind: 'command' }])
    expect(runs.asked).toEqual(['host_status'])
  }
  Object.defineProperty(process, 'platform', { value: 'darwin' })
  expect(await engine({ rows: [{}], terminals: () => [hung] }).reserve()).toMatchObject([{ kind: 'command' }])
})

it('follows the refusal, and looks once more after a yes', async () => {
  const busy = engine({ refuses: { 'host_reserve sleep': 'busy: This machine is still in use: a job runs in your shell.' } })
  expect(await busy.reserve()).toEqual([{ kind: 'terminal' }])
  expect(busy.asked.at(-1)).toBe('host_reserve sleep')
  const late = engine({ rows: [{}], terminals: (looks) => (looks > 1 ? [{ state: 'awaitingUser', command: 'ls' }] : []) })
  expect(await late.reserve()).toMatchObject([{ kind: 'question' }])
})

it('waits for what was left in another organization, and reserves nothing', async () => {
  const elsewhere = [{ kind: 'terminal', elsewhere: true }]
  const one = engine({ rows: [{}], elsewhere })
  expect(await one.reserve()).toEqual(elsewhere)
  expect(one.asked).toEqual(['host_status'])
  expect(await engine({ rows: [{ openPrompts: 1 }], elsewhere }).reserve()).toMatchObject([{ kind: 'question' }])
  expect(await engine({ elsewhere, core: ['engineUpdate'] }).reserve()).toEqual([])
})

it('leaves it to an engine that says itself what holds it', async () => {
  const one = engine({ rows: [{ openPrompts: 1 }], core: ['engineUpdate'] })
  expect(await one.reserve()).toEqual([])
})

it('says what the update waits for', () => {
  const words = (...waitsFor: Parameters<typeof waitsWords>[0]['waitsFor']) => waitsWords({ waitsFor })
  expect(words()).toBeUndefined()
  expect(words({ kind: 'turn', session: 'a', title: 'Fix the login' }, { kind: 'terminal' })).toBe('Nexus updates when “Fix the login” is done.')
  expect(words({ kind: 'turn', session: 'a', title: 'New session' }, { kind: 'question', session: 'b', title: 'New session' })).toBe('Nexus updates when 2 sessions are done. “New session” needs your answer.')
  expect(words({ kind: 'question', title: 'Check the build' })).toBe('Nexus is waiting to update. “Check the build” needs your answer.')
  expect(words({ kind: 'question' })).toBe('Nexus is waiting to update. A session needs your answer.')
  expect(words({ kind: 'question', title: 'Here' }, { kind: 'question', elsewhere: true })).toBe('Nexus is waiting to update. “Here” needs your answer.')
  expect(words({ kind: 'turn', title: 'Here' }, { kind: 'question', elsewhere: true })).toBe('Nexus updates when “Here” is done.')
  expect(words({ kind: 'terminal' }, { kind: 'terminal' })).toBe('Nexus updates when your terminals are closed.')
  expect(words({ kind: 'terminal', elsewhere: true })).toBe('Nexus updates when your terminals in another organization are closed.')
  expect(words({ kind: 'terminal', elsewhere: true }, { kind: 'question', elsewhere: true })).toBe('Nexus updates when your work in another organization is done.')
  expect(words({ kind: 'unknown', elsewhere: true })).toBe('Nexus has an update. A terminal may still be open in another organization.')
  expect(words({ kind: 'something new' })).toBe('Nexus updates when the running work is done.')
  expect(heldBy('busy: This machine is still in use: an agent waits for your answer and a command runs in the background.')).toEqual([{ kind: 'question' }, { kind: 'command' }])
  expect(heldBy('No.')).toEqual([{ kind: 'work' }])
})

it('holds changes while the engine makes way, and sends them again in their order', async () => {
  let up = () => {}
  let making = true
  const done: string[] = []
  const through = throughUpdates((then) => ((up = then), () => {}), 60_000)
  const send = (name: string) => through(() => (making ? Promise.reject(refusal('This machine is updating Nexus. Send your message once it is back.')) : Promise.resolve(void done.push(name))))
  const all = [send('a'), send('b')]
  await new Promise((r) => setTimeout(r, 5))
  all.push(send('c'))
  making = false
  up()
  await Promise.all(all)
  expect(done).toEqual(['a', 'b', 'c'])
  await expect(through(() => Promise.reject(refusal('Not now.')))).rejects.toThrow('Not now.')
  expect(refusedForUpdate(new Error('This machine is updating Nexus.'))).toBe(false)
})

// Where the administrator allows no sessions, nobody comes back to an engine from before.
const says = (...words: string[]) => ({ 'host_reserve update': `busy: This machine is still in use: ${words.join(' and ')}.`, 'host_reserve sleep': `busy: This machine is still in use: ${words.join(' and ')}.` })
const CORE = ['engineUpdate']
it('goes on for what ends by itself, and for nothing that waits for a person', async () => {
  const is = async (one: Parameters<typeof engine>[0]) => (await engine({ core: CORE, ...one }).atWork()).is
  expect(await is({})).toBe('rests')
  expect(await is({ status: { sessions: [{ id: 's0', status: 'running' }] } })).toBe('works')
  const asks = { sessions: [{ id: 's0', status: 'approval' }], holds: [{ thread: 's0', activity: 'turn' }] }
  expect(await is({ status: asks, refuses: says('an agent waits for your answer') })).toBe('rests')
  expect(await is({ status: asks, refuses: says('an agent waits for your answer', 'a command runs in the background') })).toBe('works')
  // A message that waits counts as a turn, with no turn there.
  const paused = { sessions: [], holds: [{ thread: 's0', activity: 'turn' }] }
  expect(await is({ status: paused, rows: [{}], refuses: says('an agent is working') })).toBe('rests')
  // The same in another organization may be a turn.
  expect(await is({ status: paused, refuses: says('an agent is working') })).toBe('unsure')
  // It waits for one that waits for the person.
  const crew = { sessions: [{ id: 's0', status: 'running' }, { id: 's1', status: 'approval' }], holds: [{ thread: 's0', activity: 'linked' }, { thread: 's1', activity: 'turn' }] }
  expect(await is({ status: crew, refuses: says('an agent is working', 'an agent waits for your answer') })).toBe('rests')
  expect(await is({ refuses: says('a job runs in your shell') })).toBe('works')
  expect(await is({ refuses: says('an agent is being installed or updated') })).toBe('works')
  expect(await is({ rows: [{}], terminals: () => [{ state: 'running' }] })).toBe('rests')
})

it('cannot tell a shell of an older engine outside Linux, and says since when', async () => {
  const { platform } = process
  onTestFinished(() => void Object.defineProperty(process, 'platform', { value: platform }))
  const shell = engine({ status: { sessions: [], idleSince: 7 }, rows: [{}], terminals: () => [{ state: 'running' }] })
  expect(await shell.atWork()).toEqual({ is: process.platform === 'linux' ? 'rests' : 'unsure', since: 7 })
})
