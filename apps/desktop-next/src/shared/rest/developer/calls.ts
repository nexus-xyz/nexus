import { defineRest } from '../api'
import { list, num, obj, seg, str, strings } from '../read'

const path = '/v1/developer/clients'
function client(value: unknown) {
  const item = obj(value)
  if (!str(item.id) || !str(item.name)) throw new Error('Refresh to check your apps.')
  return {
    id: str(item.id), name: str(item.name), scopes: strings(item.allowedScopes),
    revoked: str(item.revokedAt), reason: str(item.revokedReason),
    rate: num(item.rateLimitPerMinute), concurrent: num(item.maxConcurrentPerUser),
  }
}

export default defineRest<'developer'>({
  'developer.list': async (_, rest) => {
    const data = obj(await rest.get(path).catch(() => null))
    if (!Array.isArray(data.clients)) return null
    return { clients: list(data.clients).map(client), scopes: strings(data.grantableScopes) }
  },
  'developer.register': async (body, rest) => client(await rest.post(path, body)),
  'developer.revoke': async ({ id }, rest) => client(await rest.post(`${path}/${seg(id)}/revoke`, {})),
})
