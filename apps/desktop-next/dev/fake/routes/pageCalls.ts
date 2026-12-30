import { START } from '../data'
import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'
import { pageNow } from './library'
import { tell } from './pageDraft'

// What the code of a page keeps, reads and asks, and the queries of a page, as Gateway has them.

type Values = Record<string, string>
const kept = (world: World, id: string, scope: string) => {
  pageNow(world, id)
  if (scope !== 'personal' && scope !== 'shared') throw new Refused(404, 'not_found', 'No such storage.')
  return part(world, `storage:${id}:${scope}`, (): Values => ({}))
}
const keyOf = (key = '') => {
  if (!key || key.length > 200 || /[\s/"']/.test(key)) throw new Refused(400, 'page_storage_key_invalid', 'No such key.')
  return key
}

export interface FakeQuery {
  name: string
  params: { name: string; type: string; default?: unknown }[]
  refreshSeconds: number
  status: 'approved' | 'pending'
  connector: string
  account: string
  statement: string
  reason?: string
  lastReadAt?: string
  lastRowCount?: number
  lastError?: { code: string; message: string }
}
const queries = (world: World, id: string) => (pageNow(world, id), part(world, `queries:${id}`, (): FakeQuery[] => []))
const queryOf = (world: World, id: string, name: string) => {
  const found = queries(world, id).find((one) => one.name === name)
  if (!found) throw new Refused(404, 'page_query_not_found', 'No such query.')
  return found
}
const owns = (world: World, id: string) => (part(world, 'pages', () => []) as { id: string }[]).some((one) => one.id === id)
const ROWS = [['2 Nov', 212], ['9 Nov', 268], ['16 Nov', 251], ['23 Nov', 334], ['30 Nov', 402], ['7 Dec', 471]]

export default {
  'POST /v1/chat/completions': ({ world, body }) => {
    const { model, messages, max_tokens: most } = body as { model?: string; messages?: unknown[]; max_tokens?: number }
    if (model !== 'nexus/auto' || !messages?.length || !most) throw new Refused(400, 'invalid_request', 'This is no question.')
    const asked = part(world, 'completions', () => ({ count: 0 }))
    asked.count++
    return { choices: [{ message: { role: 'assistant', content: 'Sign-ups grow by about 17% a week, and passed the goal on 23 November.' } }] }
  },
  'GET /v1/pages/:id/storage/:scope': ({ world, params, query }) => {
    const prefix = query.get('prefix') ?? ''
    const all = Object.keys(kept(world, params.id!, params.scope!)).filter((key) => key.startsWith(prefix)).sort()
    const from = Number(query.get('cursor') ?? 0)
    return { scope: params.scope, prefix, keys: all.slice(from, from + 1_000), ...(all.length > from + 1_000 && { nextCursor: String(from + 1_000) }) }
  },
  'GET /v1/pages/:id/storage/:scope/:key': ({ world, params }) => {
    const value = kept(world, params.id!, params.scope!)[keyOf(params.key)]
    if (value === undefined) throw new Refused(404, 'page_storage_key_not_found', 'No such key.')
    return { key: params.key, scope: params.scope, value, updatedAt: new Date(START).toISOString() }
  },
  'PUT /v1/pages/:id/storage/:scope/:key': ({ world, params, body }) => {
    const { value } = body as { value?: unknown }
    if (typeof value !== 'string' || value.includes('\0')) throw new Refused(400, 'page_storage_value_invalid', 'A value is text.')
    if (value.length > 5 * 1024 * 1024) throw new Refused(413, 'page_storage_value_too_large', 'Too large.')
    kept(world, params.id!, params.scope!)[keyOf(params.key)] = value
    return { key: params.key, scope: params.scope, bytes: value.length }
  },
  'DELETE /v1/pages/:id/storage/:scope/:key': ({ world, params }) => {
    const all = kept(world, params.id!, params.scope!)
    const deleted = keyOf(params.key) in all
    delete all[params.key!]
    return { key: params.key, scope: params.scope, deleted }
  },
  'GET /v1/pages/:id/files/:name': ({ world, params }) => {
    pageNow(world, params.id!)
    if (params.name !== 'goals.csv') throw new Refused(404, 'page_file_not_found', 'No such file.')
    return { name: params.name, mediaType: 'text/csv', bytes: 22, version: 1, data: Buffer.from('What,Goal\nSign-ups,300').toString('base64') }
  },
  'GET /v1/pages/:id/queries': ({ world, params }) => {
    if (world.rest?.noLiveData) throw new Refused(404, 'page_queries_off', 'Live data is off.')
    const all = queries(world, params.id!)
    const owner = owns(world, params.id!)
    return { owner, queries: owner ? all : all.map(({ name, params: takes, refreshSeconds, lastReadAt }) => ({ name, params: takes, refreshSeconds, lastReadAt })) }
  },
  'PUT /v1/pages/:id/queries/:name': ({ world, params, body }) => {
    const { connector, account, statement, params: takes = [], refreshSeconds = 3600, reason } = body as Partial<FakeQuery>
    if (!connector || !account || !statement?.trim()) throw new Refused(400, 'invalid_request', 'A query needs a connection and a statement.')
    if (!/^\s*(select|with)\b/i.test(statement)) throw new Refused(422, 'page_query_not_read_only', 'A query may only read. Start it with SELECT or WITH.')
    const all = queries(world, params.id!)
    const before = all.find((one) => one.name === params.name)
    const query: FakeQuery = { ...before, name: params.name!, connector, account, statement, params: takes, refreshSeconds, reason, status: 'approved' }
    if (before) all.splice(all.indexOf(before), 1, query)
    else all.push(query)
    return { query, created: !before }
  },
  'DELETE /v1/pages/:id/queries/:name': ({ world, params }) => {
    const all = queries(world, params.id!)
    all.splice(all.indexOf(queryOf(world, params.id!, params.name!)), 1)
    return { name: params.name, deleted: true }
  },
  'POST /v1/pages/:id/queries/:name/run': ({ world, params, body }) => {
    const query = queryOf(world, params.id!, params.name!)
    if (query.status === 'pending') throw new Refused(409, 'page_query_pending', 'Its owner has not approved it.')
    const { params: values = {}, refresh } = (body ?? {}) as { params?: Record<string, unknown>; refresh?: boolean }
    if (query.params.some((one) => values[one.name] === undefined && one.default === undefined)) throw new Refused(400, 'page_query_params_invalid', 'A value is missing.')
    if (refresh || !query.lastReadAt) {
      query.lastReadAt = new Date().toISOString()
      query.lastRowCount = ROWS.length
      query.lastError = undefined
      tell(world, params.id!, 'query', { name: query.name, paramsKey: 'k1', readAt: query.lastReadAt })
    }
    return { name: query.name, paramsKey: 'k1', columns: [{ name: 'week', type: 'text' }, { name: 'signups', type: 'integer' }], rows: ROWS, truncated: false, readAt: query.lastReadAt, refreshSeconds: query.refreshSeconds, ...(query.lastError && { error: query.lastError }) }
  },
} satisfies Routes
