import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import type { Scope } from '../pageCalls'
import { bool, list, obj, query, seg, str, strings } from '../read'

const storage = (id: string, scope: Scope, key?: string) => `/v1/pages/${seg(id)}/storage/${scope}${key === undefined ? '' : `/${seg(key)}`}`

export default defineRest<'pageCalls'>({
  'pageCalls.complete': async ({ messages, maxTokens }, rest) => {
    const answer = obj(await rest.post('/v1/chat/completions', { model: 'nexus/auto', messages, max_tokens: maxTokens }))
    return str(obj(list(answer.choices)[0]?.message).content)
  },
  'pageCalls.get': async ({ id, scope, key }, rest) => {
    try {
      return str(obj(await rest.get(storage(id, scope, key))).value)
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'page_storage_key_not_found') return null
      throw error
    }
  },
  'pageCalls.set': async ({ id, scope, key, value }, rest) => void (await rest.put(storage(id, scope, key), { value })),
  'pageCalls.delete': async ({ id, scope, key }, rest) => bool(obj(await rest.delete(storage(id, scope, key))).deleted),
  'pageCalls.list': async ({ id, scope, prefix, cursor }, rest) => {
    const answer = obj(await rest.get(`${storage(id, scope)}${query({ prefix: prefix || undefined, cursor })}`))
    return { keys: strings(answer.keys), next: str(answer.nextCursor) || undefined }
  },
  'pageCalls.file': async ({ id, name, version }, rest) => {
    const file = obj(await rest.get(`/v1/pages/${seg(id)}/files/${seg(name)}${query({ version })}`))
    return { type: str(file.mediaType), data: str(file.data) }
  },
  'pageCalls.run': async ({ id, name, values, refresh }, rest) => {
    const answer = obj(await rest.post(`/v1/pages/${seg(id)}/queries/${seg(name)}/run`, { ...(values && { params: values }), ...(refresh && { refresh }) }))
    const error = obj(answer.error)
    return {
      columns: list(answer.columns).map((one) => ({ name: str(one.name), type: str(one.type) })),
      rows: Array.isArray(answer.rows) ? (answer.rows as unknown[][]) : [],
      truncated: bool(answer.truncated),
      readAt: str(answer.readAt),
      ...(str(error.code) && { error: { code: str(error.code), message: str(error.message) } }),
    }
  },
})
