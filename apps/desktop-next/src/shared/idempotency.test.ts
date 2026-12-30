import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { afterEach, expect, it, vi } from 'vitest'
import { Gateway } from './gateway'
import { agentCall } from './nexus-agent/call'
import { restHandlers } from './rest'

// A Gateway that enforces it refuses a POST without `Idempotency-Key` (idempotency.ts). A new call gets one by itself:
// these hold that it stays so.

const posts: { path: string; keys: string[] }[] = []
let answers: () => Response = () => new Response('{}', { headers: { 'content-type': 'application/json' } })
vi.stubGlobal('fetch', async (url: string, init: RequestInit = {}) => {
  if (init.method === 'POST') posts.push({ path: new URL(url).pathname, keys: Object.entries(init.headers as Record<string, string>).filter(([name]) => name.toLowerCase() === 'idempotency-key').map(([, value]) => value) })
  return answers()
})
afterEach(() => void (posts.length = 0))

const gateway = () => new Gateway({ base: 'http://127.0.0.1:1', token: 't', client: 'test' })
// What is typed in a page: applied twice, it is there once. The page's versions have a key.
const KEYLESS = /^\/v1\/(auth\/logout|presence|policies\/test|pages\/[^/]+\/doc)$/
/** Params of every shape: each name that a call reads is there. */
const anything: object = new Proxy({}, { get: (_all, name) => (name === 'then' || typeof name === 'symbol' ? undefined : 'x') })

it('every POST of every call of the app has one key', async () => {
  for (const handler of Object.values(restHandlers))
    for (const params of [undefined, {}, anything])
      await Promise.resolve()
        .then(() => (handler as (params: unknown, rest: Gateway) => unknown)(params, gateway()))
        .catch(() => {})
  expect(posts.length).toBeGreaterThan(40)
  expect(posts.filter((one) => one.keys.length !== (KEYLESS.test(one.path) ? 0 : 1))).toEqual([])
}, 60_000)

it('a profile photo upload has one key of its own for each press', async () => {
  const upload = restHandlers['profile.photo']!
  answers = () => Response.json({ public: false, shown: false, links: [] })
  try {
    for (let i = 0; i < 2; i++) await upload({ data: 'YWJj' }, gateway())
    expect(posts).toEqual(Array.from({ length: 2 }, () => ({ path: '/v1/profile/photo', keys: [expect.any(String)] })))
    expect(posts[0]!.keys).not.toEqual(posts[1]!.keys)
  } finally {
    answers = () => Response.json({})
  }
})

it('a second press has a new key, and a key that the act brought stays', async () => {
  await gateway().post('/v1/orgs/invitations', { emails: ['a@b.co'] })
  await gateway().post('/v1/orgs/invitations', { emails: ['a@b.co'] })
  await gateway().post('/v1/bots/b/sessions/s/messages', {}, { 'Idempotency-Key': 'made-at-send' })
  await gateway().post('/v1/sessions', { idempotencyKey: 'made-at-start' })
  const keys = posts.map((one) => one.keys)
  expect(keys[0]).not.toEqual(keys[1])
  expect(keys.slice(2)).toEqual([['made-at-send'], ['made-at-start']])
})

it("the agent service's calls keep the key of a message, and get one only where they had none", async () => {
  const call = agentCall(() => ({ base: 'http://127.0.0.1:1/v1', token: 't', client: 'test' }))
  // A question that may or may not have arrived goes again with its own key (nexus-agent/server.ts).
  await call('POST', '/agent/ask', { message: 'hi' }, { key: 'the-message' })
  await call('POST', '/agent/ask', { message: 'hi' }, { key: 'the-message' })
  await call('POST', '/agent/writes/c/approve', {})
  expect(posts.map((one) => one.keys)).toEqual([['the-message'], ['the-message'], [expect.any(String)]])
})

it('the client sends a call once, whatever the answer', async () => {
  answers = () => new Response('{}', { status: 401 })
  await gateway().post('/v1/teams').catch(() => {})
  answers = () => new Response('{}', { status: 503 })
  await gateway().post('/v1/teams').catch(() => {})
  expect(posts).toHaveLength(2)
})

it("says Gateway's answers about a key in words for a person", async () => {
  for (const code of ['idempotency_in_progress', 'idempotency_interrupted', 'idempotency_key_reused']) {
    answers = () => new Response(JSON.stringify({ error: { code, message: 'a request with this Idempotency-Key' } }), { status: 409 })
    const said = await gateway().post('/v1/teams').then(() => '', (error: Error) => error.message)
    expect(said).toMatch(/Couldn't|Nexus/)
    expect(said).not.toMatch(/Idempotency/i)
  }
})

it('no new file calls a server past the client without somebody looking at its key', () => {
  const root = join(__dirname, '..')
  const files = readdirSync(root, { recursive: true, encoding: 'utf8' }).filter((name) => /\.tsx?$/.test(name) && !/\.test\./.test(name) && !name.includes('nexus-kit'))
  const posting = files.filter((name) => {
    const text = readFileSync(join(root, name), 'utf8')
    return /(^|[^.\w#])fetch\(/m.test(text) && /['"]POST['"]/.test(text)
  })
  // gateway.ts adds the key. privateAsk, organization logos, profile photos and errors/once.ts send their own. board.ts is a server of its own, not Gateway.
  // nexus-agent/call.ts takes the function that sends, adds the key itself and is held above.
  expect(posting.map((name) => relative('.', name)).sort()).toEqual(['shared/gateway.ts', 'shared/rest/board/calls.ts', 'shared/rest/errors/once.ts', 'shared/rest/org/calls.ts', 'shared/rest/privateAsk/calls.ts', 'shared/rest/profile/calls.ts'])
})
