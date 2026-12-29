import { expect, test } from 'vitest'
import type { Rest, RestApi } from '../api'
import pages from '../pages/calls'
import share from './calls'

const sent: [method: string, path: string, body?: unknown][] = []
const answering = (answers: Record<string, unknown>) => {
  sent.length = 0
  const answer = (method: string) => async (path: string, body?: unknown) => {
    sent.push(body === undefined ? [method, path] : [method, path, body])
    const found = answers[path.split('?')[0]!]
    if (found instanceof Error) throw found
    return found ?? {}
  }
  const get = answer('GET')
  return { get, shared: get, post: answer('POST'), delete: answer('DELETE') } as unknown as Rest
}

const run = <M extends keyof RestApi>(name: M, params: RestApi[M]['params'], rest: Rest) => ({ ...pages, ...share })[name]!(params, rest) as Promise<RestApi[M]['result']>

test('the list says who can open each, and what waits', async () => {
  const rest = answering({ '/v1/artifacts/external': { artifacts: [{ id: 'art_1', title: 'Plan', author: { email: 'ana@x.co' }, status: 'active', audience: { kind: 'external', people: ['kim@y.co'] }, opens: 2, requests: 1, reports: 0, createdAt: '2026-12-01' }, { id: 'art_2', status: 'revoked', audience: { kind: 'public' }, reports: 3 }], totals: { active: 5, named: 2, public: 3 }, nextCursor: 'c2' } })
  const page = await run('share.outside', { audience: 'external', q: 'plan & more', cursor: undefined }, rest)
  expect(sent).toEqual([['GET', '/v1/artifacts/external?audience=external&q=plan+%26+more&limit=50']])
  expect(page).toMatchObject({ named: 2, public: 3, next: 'c2' })
  expect(page.shares).toMatchObject([{ id: 'art_1', by: 'ana@x.co', public: false, people: ['kim@y.co'], active: true, opens: 2, requests: 1 }, { id: 'art_2', title: 'Untitled', by: 'Someone', public: true, active: false, reports: 3 }])
})

test('many are ended a hundred at a time, and only what was ended counts', async () => {
  const rest = answering({ '/v1/artifacts/revoke': { revoked: [{ id: 'a' }], skipped: [{ id: 'b' }] } })
  expect(await run('share.endAll', { ids: Array.from({ length: 150 }, (_, i) => `art_${i}`) }, rest)).toEqual({ ended: 2 })
  expect(sent.map(([, , body]) => (body as { ids: string[] }).ids.length)).toEqual([100, 50])
})

const page = (access: unknown) => answering({ '/v1/artifacts': { artifacts: [{ id: 'art_1', status: 'active', audience: { kind: 'external', people: ['kim@y.co'] } }, { id: 'art_2', status: 'active', audience: { kind: 'org' } }] }, '/v1/artifacts/art_1/access': access })

test("a page's links outside say who used them, and only those are asked", async () => {
  const { shares } = await run('pages.sharing', { id: 'pag_1' }, page({ status: 'active', opens: 3, people: [{ email: 'kim@y.co', status: 'granted', opens: 3 }, { email: 'old@y.co', status: 'removed' }] }))
  expect(shares.find(({ id }) => id === 'art_1')!.readers).toMatchObject({ opens: 3, people: [{ email: 'kim@y.co' }] })
  expect(shares.find(({ id }) => id === 'art_2')).not.toHaveProperty('readers')
  expect(sent.filter(([, path]) => path.endsWith('/access'))).toHaveLength(1)
})

test('Share still opens when nobody can say who used a link', async () => {
  const { shares } = await run('pages.sharing', { id: 'pag_1' }, page(new Error('Try later.')))
  expect(shares).toHaveLength(2)
  expect(shares.find(({ id }) => id === 'art_1')!.readers).toBeNull()
})

test('new links come first, then the people outside, and what is replaced ends last', async () => {
  await run('pages.setAccess', { id: 'pag_1', create: [{ audience: 'org', role: 'view' }], end: ['art_2'], people: { id: 'art_1', grant: ['jo@y.co'], remove: [] } }, answering({}))
  expect(sent).toEqual([['POST', '/v1/pages/pag_1/share', { audience: 'org', role: 'view' }], ['POST', '/v1/artifacts/art_1/access', { grant: ['jo@y.co'], remove: [] }], ['DELETE', '/v1/artifacts/art_2']])
})
