import { GatewayError } from '../../gateway'
import { serverItem } from '../../publishServer'
import { defineRest } from '../api'
import type { Published } from '../published'
import { list, num, obj, seg, str } from '../read'

const item = (value: unknown): Published => {
  const one = obj(value)
  return { handle: str(one.handle), slug: str(one.slug), kind: str(one.kind), title: str(one.title) || str(one.slug), unlisted: one.visibility === 'unlisted', installs: num(one.installs), version: num(one.version) }
}

export default defineRest<'published'>({
  'published.list': async (_, rest) => {
    try {
      return list(await rest.get('/v1/profile/items'), 'items').map(item).filter((one) => one.slug).sort((a, b) => (b.installs ?? 0) - (a.installs ?? 0))
    } catch (error) {
      if (error instanceof GatewayError && error.status === 404) return null
      throw error
    }
  },
  'published.server': async ({ form, update }, rest) => {
    const made = serverItem(form)
    if ('problems' in made) throw new Error(Object.values(made.problems)[0])
    const body = { title: form.title.trim(), summary: form.summary.trim(), visibility: form.unlisted ? 'unlisted' : 'public', manifest: made.manifest }
    try {
      return item(await (update ? rest.patch(`/v1/profile/items/${seg(form.slug)}`, body) : rest.post('/v1/profile/items', { kind: 'mcp', slug: form.slug, ...body })))
    } catch (error) {
      if (error instanceof GatewayError && error.status === 409) throw new Error('You already published something at this address.', { cause: error })
      if (error instanceof GatewayError && error.code === 'person_required') throw new Error('Sign in with your own account to publish.', { cause: error })
      throw error
    }
  },
})
