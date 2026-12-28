import { beforeEach, describe, expect, it, vi } from 'vitest'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'

const server = vi.hoisted(() => ({ calls: [] as { name: string; key: unknown; account: unknown }[], answer: async (): Promise<unknown> => ({}), keys: 0 }))
vi.mock('@/services/core', () => ({
  newKey: () => `k${++server.keys}`,
  core: () => ({ request: (name: string, args: { idempotencyKey?: string; account?: string }) => (server.calls.push({ name, key: args.idempotencyKey, account: args.account }), server.answer()) }),
}))
vi.mock('./sessions/lists', () => ({ knownSession: (id: string) => (id === 's' ? { server: 'cloud' } : undefined) }))

const { ask, inSession } = await import('./change')
const { resetScope } = await import('./scope')
const lost = () => Promise.reject(new CallError('timedOut', 'No answer in time.'))
const refused = () => Promise.reject(new CallError('refused', 'No.'))
const start = (text: string) => ask('cloud', 'createSession', { project: 'p', text }).catch(() => {})
const keys = () => server.calls.map(({ key }) => key)

beforeEach(() => {
  server.calls = []
  server.answer = async () => ({})
})

describe('a change that got no answer', () => {
  it('is the same change when asked again, until the answer is known', async () => {
    server.answer = lost
    await start('bake')
    await start('bake')
    server.answer = async () => ({})
    await start('other words')
    await start('bake')
    await start('bake')
    const [first, second, other, third, next] = keys()
    expect(second).toBe(first)
    expect(other).not.toBe(first)
    expect(third).toBe(first)
    expect(next).not.toBe(first)
  })

  it('is the same start whether the account was read by then or not, and names the first one: the server compares the calls', async () => {
    server.answer = lost
    const by = (text: string, account?: string) => ask('cloud', 'createSession', { project: 'p', text, account }).catch(() => {})
    await by('rye', 'acc_1')
    await by('rye')
    await by('oat')
    await by('oat', 'acc_1')
    const [one, two, three, four] = server.calls
    expect(two).toEqual(one)
    expect(four).toEqual(three)
    expect(three!.key).not.toBe(one!.key)
  })

  it('is a new one after a refusal, or while the first is under way', async () => {
    server.answer = refused
    await start('soup')
    await start('soup')
    let done = (_: unknown) => {}
    server.answer = () => new Promise((resolve) => (done = resolve))
    const one = start('two of them')
    server.answer = async () => ({})
    await start('two of them')
    done({})
    await one
    expect(new Set(keys()).size).toBe(4)
  })

  it('is a new one an hour later, and after minutes already where the old answer would do nothing', async () => {
    vi.useFakeTimers()
    server.answer = lost
    const restore = () => inSession('s', 'restoreSessionFiles', { after: 3 }).catch(() => {})
    await restore()
    await restore()
    await start('tea')
    vi.advanceTimersByTime(5 * 60_000)
    await restore()
    await start('tea')
    vi.useRealTimers()
    const [one, again, tea, later, sameTea] = keys()
    expect(again).toBe(one)
    expect(later).not.toBe(one)
    expect(sameTea).toBe(tea)
  })

  it('answers nobody once somebody else is signed in', async () => {
    let done = (_: unknown) => {}
    server.answer = () => new Promise((resolve) => (done = resolve))
    const going = ask('cloud', 'createSession', { project: 'p', text: 'secret' })
    resetScope()
    done({ row: { title: 'secret' } })
    await expect(going).rejects.toThrow('The account changed.')
  })

  it('keeps no key for what says how something should be', async () => {
    server.answer = lost
    await inSession('s', 'interruptSession', {}).catch(() => {})
    await inSession('s', 'interruptSession', {}).catch(() => {})
    expect(new Set(keys()).size).toBe(2)
  })
})

it('gives a read no key, and refuses a session that is gone', async () => {
  await inSession('s', 'getSessionGit', {})
  expect(keys()).toEqual([undefined])
  await expect(inSession('gone', 'getSessionGit', {})).rejects.toThrow('no longer available')
})

it('knows a session that only its person may steer by the first refusal, whatever was asked', async () => {
  const { isPersonOnly, PERSON_ONLY, PERSON_ONLY_WORDS } = await import('./sessions/personOnly')
  server.answer = refused
  await expect(inSession('s', 'openTerminal', { cols: 80, rows: 24 })).rejects.toThrow('No.')
  expect(isPersonOnly('s')).toBe(false)
  server.answer = () => Promise.reject(new CallError('refused', 'Only they can steer it', { type: 'permission_error', code: PERSON_ONLY, message: 'Only they can steer it' }))
  await expect(inSession('s', 'openTerminal', { cols: 80, rows: 24 })).rejects.toThrow(PERSON_ONLY_WORDS)
  expect(isPersonOnly('s')).toBe(true)
})

it('sends the same call again, with its key, while the engine does not know yet who is signed in', async () => {
  vi.useFakeTimers()
  let not = 2
  server.answer = () => (not-- > 0 ? Promise.reject(new CallError('refused', 'Signed out.', { type: 'authentication_error', code: 'engine_signed_out', message: 'Signed out.' })) : Promise.resolve({ turn: 't1' }))
  const said = inSession('s', 'sendSessionMessage', { text: 'go on' })
  await vi.advanceTimersByTimeAsync(2_000)
  await expect(said).resolves.toEqual({ turn: 't1' })
  expect(keys()).toHaveLength(3)
  expect(new Set(keys()).size).toBe(1)
  vi.useRealTimers()
})
