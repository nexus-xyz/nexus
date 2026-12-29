import { afterEach, expect, it, vi } from 'vitest'
import { Gateway } from './gateway'
import { restHandlers } from './rest'

const nobody = () => new Gateway({ base: 'http://127.0.0.1:1', token: null, client: 'test', nobody: () => true })
const sent: string[] = []
vi.stubGlobal('fetch', (url: string) => (sent.push(new URL(url).pathname), Promise.reject(new Error('offline'))))
afterEach(() => void (sent.length = 0))

/** Params of every shape: each name that a call reads is there. */
const anything: object = new Proxy({}, { get: (_all, name) => (name === 'then' ? undefined : typeof name === 'symbol' ? undefined : 'x') })

it('with nobody signed in, no call of the app leaves this computer but the notices for this build', async () => {
  const names = Object.keys(restHandlers)
  expect(names.length).toBeGreaterThan(200)
  const made: Record<string, string[]> = {}
  for (const name of names) {
    for (const params of [undefined, {}, anything]) {
      await Promise.resolve()
        .then(() => (restHandlers[name as keyof typeof restHandlers] as (params: unknown, rest: Gateway) => unknown)(params, nobody()))
        .catch(() => {})
      const asked = sent.splice(0)
      if (asked.length) made[name] = asked
    }
  }
  expect(made).toEqual({ 'notices.list': ['/v1/client-notices'] })
}, 60_000)

it('the gate says what is missing, lets a sign-in through, and is open to a token', async () => {
  const code = (run: Promise<unknown>) => run.then(() => 'ok', (error: { code?: string | null; status?: number }) => error.code ?? error.status)
  expect(await code(nobody().get('/v1/bots'))).toBe('no_account')
  expect(await code(nobody().file('/v1/artifacts/a', 1_000))).toBe('no_account')
  expect(await code(nobody().beside('http://127.0.0.1:2', 'other').get('/v1/bots'))).toBe('no_account')
  expect(() => nobody().headers()).toThrow('This needs a Nexus account.')
  expect(sent).toEqual([])
  expect(await code(nobody().post('/v1/auth/device'))).toBe(0)
  expect(await code(nobody().withToken('t').get('/v1/bots'))).toBe(0)
  expect(sent).toEqual(['/v1/auth/device', '/v1/bots'])
})

it("a connector run waits past Gateway's 125 s deadline, and every other call keeps 20 s", async () => {
  const waits = vi.spyOn(AbortSignal, 'timeout')
  const gateway = new Gateway({ base: 'http://x', token: 't', client: 'desktop' })
  const calls: [string, string][] = [
    ['POST', '/v1/connectors/linear/issues/read'],
    ['POST', '/v1/connectors/linear/comment_create'],
    ['GET', '/v1/connectors/linear'],
    ['POST', '/v1/connectors/linear/issues/other'],
    ['POST', '/v1/bots'],
  ]
  for (const [method, path] of calls) await gateway.call(method, path, method === 'POST' ? {} : undefined).catch(() => {})
  expect(waits.mock.calls.map(([ms]) => ms)).toEqual([130_000, 130_000, 20_000, 20_000, 20_000])
  waits.mockRestore()
})

it('only the page on the website hears that an organization has the app no more', async () => {
  const answer = () => new Response(JSON.stringify({ error: { code: 'app_off', message: 'no' } }), { status: 403 })
  vi.stubGlobal('fetch', async () => answer())
  const refused = vi.fn()
  await new Gateway({ base: 'http://x', token: 't', client: 'desktop', refused }).get('/v1/bots').catch(() => {})
  expect(refused).not.toHaveBeenCalled()
  await new Gateway({ base: 'http://x', token: null, byCookie: true, client: 'web', refused }).get('/v1/bots').catch(() => {})
  expect(refused.mock.calls).toEqual([['app_off']])
})
