import { beforeEach, expect, it, vi } from 'vitest'

const disk = new Map<string, string>()
const cue = vi.hoisted(() => vi.fn())
vi.mock('@/models/cue', () => ({ cue }))
const board = vi.hoisted(() => ({ posts: [] as { key: string; text: string }[], answer: [] as { ok(): void; no(error: Error): void }[] }))
vi.stubGlobal('localStorage', { get length() { return disk.size }, key: (n: number) => [...disk.keys()][n] ?? null, getItem: (k: string) => disk.get(k) ?? null, setItem: (k: string, v: string) => void disk.set(k, v), removeItem: (k: string) => void disk.delete(k) })
vi.mock('@/services/platform', () => ({
  call: (method: string, args: { key: string; text: string }) =>
    method !== 'board.post' ? Promise.resolve({ localSaving: true }) : new Promise((ok, no) => (board.posts.push(args), board.answer.push({ ok: () => ok({ id: 'm1' }), no }))),
  platform: () => ({ has: {} }),
}))
vi.mock('./board', () => ({ refresh: async () => {} }))
vi.mock('@/services/core', () => ({ newKey: () => `k${Math.random()}`, reconnectCore() {} }))
vi.setConfig({ testTimeout: 30_000 })

/** `late`: the page loads Channels after the person is known, as the app does. */
async function open(user: string, late = false) {
  vi.resetModules()
  const { setAuth } = await import('@/models/account')
  if (!late) await import('./send')
  const signIn = (user: string) => setAuth({ status: 'signed-in', account: { gateway: 'https://gw', user, org: 'acme', orgName: null, userName: null, email: null } })
  signIn(user)
  const { send, usePosts, pendingIn } = await import('./send')
  await new Promise((go) => setTimeout(go))
  return { send, signIn, shown: () => pendingIn(usePosts.getState(), 'dm/ana-bob') }
}
beforeEach(() => (disk.clear(), cue.mockClear(), Object.assign(board, { posts: [], answer: [] })))

it('plays a tap only once the board accepts a send, including a manual retry', async () => {
  const { send, shown } = await open('ana')
  const reply = send('general', 'yes', 'root')
  expect(cue).not.toHaveBeenCalled()
  board.answer[0]!.ok()
  await reply
  expect(cue.mock.calls).toEqual([['send']])
  const failed = send('dm/ana-bob', 'hello')
  board.answer[1]!.no(new Error('Offline'))
  await failed
  expect(cue).toHaveBeenCalledTimes(1)
  const { post } = await import('./send')
  const retry = post(shown()[0]!)
  board.answer[2]!.ok()
  await retry
  expect(cue.mock.calls).toEqual([['send'], ['send']])
})

it('a post that fails after another person signed in is not shown to them', async () => {
  const { send, signIn, shown } = await open('ana')
  const going = send('dm/ana-bob', 'private words of Ana')
  signIn('bob')
  board.answer[0]!.no(new Error('The account changed.'))
  await going
  expect(shown()).toEqual([])
  // It is Ana's still, and goes out once she is back.
  signIn('ana')
  expect(shown()).toMatchObject([{ text: 'private words of Ana' }])
})

it.each([false, true])('a post on its way when the app quits goes again with the same key, and one that failed is still there (Channels loads late: %s)', async (late) => {
  const first = await open('ana')
  const refused = first.send('dm/ana-bob', 'one')
  board.answer[0]!.no(new Error('You may not post here.'))
  await refused
  void first.send('dm/ana-bob', 'two')
  await new Promise((go) => setTimeout(go))
  const next = await open('ana', late)
  expect(next.shown()).toMatchObject([{ text: 'one', failed: 'You may not post here.' }, { text: 'two' }])
  expect(board.posts.map(({ text }) => text)).toEqual(['one', 'two', 'two'])
  expect(board.posts[2]!.key).toBe(board.posts[1]!.key)
  board.answer[2]!.ok()
  await vi.waitFor(() => expect(next.shown()).toHaveLength(1))
  expect(cue).not.toHaveBeenCalled()
})
