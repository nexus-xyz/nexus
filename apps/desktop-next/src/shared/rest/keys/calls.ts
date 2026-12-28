import { defineRest } from '../api'
import { list, obj, seg, str } from '../read'
import type { Token } from '../keys'

const token = (one: Record<string, unknown>): Token => ({
  id: str(one.id),
  kind: str(one.kind) || 'api',
  prefix: str(one.prefix),
  label: str(one.label).trim(),
  createdAt: str(one.createdAt),
  expiresAt: str(one.expiresAt),
  current: one.current === true,
})

export default defineRest<'keys'>({
  'keys.list': async (_p, rest) =>
    list(await rest.get('/v1/auth/tokens'), 'tokens', 'data')
      .map(token)
      .filter((one) => one.id),
  'keys.create': async ({ label }, rest) => {
    const answer = obj(await rest.post('/v1/auth/tokens', { label }))
    const secret = str(answer.token)
    if (!secret) throw new Error("Couldn't create the key. Try again.")
    return { token: token(answer), secret }
  },
  'keys.revoke': async ({ id }, rest) => void (await rest.delete(`/v1/auth/tokens/${seg(id)}`)),
})
