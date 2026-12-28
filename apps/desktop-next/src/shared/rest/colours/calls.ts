import { defineRest } from '../api'
import { obj, str } from '../read'
import type { Choices } from '../colours'

const path = '/v1/theme'
function choices(value: unknown): Choices {
  const data = obj(value)
  if (typeof data.version !== 'number' || !Number.isSafeInteger(data.version) || !str(data.selected) || !Array.isArray(data.imported))
    throw new Error('Refresh to check your themes.')
  return { selected: str(data.selected), version: data.version, imported: data.imported }
}
export default defineRest<'colours'>({
  'colours.read': (_, rest) => rest.get(path).then(choices).catch(() => null),
  'colours.save': async ({ selected, imported, version }, rest) =>
    choices(await rest.put(path, { selected, imported }, { 'if-match': `"${version}"` })),
  'colours.publish': async (item, rest) => {
    const saved = obj(await rest.post('/v1/profile/items', { ...item, visibility: 'public', kind: 'theme' }))
    if (saved.slug !== item.slug) throw new Error('Check your published themes.')
    return { handle: str(saved.handle), slug: item.slug }
  },
})
