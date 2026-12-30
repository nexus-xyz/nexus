import { defineRest } from '../api'
import type { CompanyPage } from '../company'
import { list, obj, seg, str } from '../read'

function page(value: unknown): CompanyPage {
  const data = obj(value)
  if (typeof data.public !== 'boolean' || !Array.isArray(data.links)) throw new Error('Public pages are unavailable.')
  return {
    public: data.public, shown: data.shown === true, title: str(data.title),
    links: list(data.links).map((link) => ({ label: str(link.label), url: str(link.url) })),
    showActivity: data.showActivity !== false, showMembers: data.showMembers !== false, membersCap: data.membersCap === 'private' ? 'private' : 'any',
  }
}

export default defineRest<'company'>({
  'company.page': (_, rest) => rest.get('/v1/orgs/page').then(page).catch(() => null),
  'company.update': async (change, rest) => page(await rest.patch('/v1/orgs/page', change)),
  'company.address': async ({ handle }, rest) => {
    const saved = str(obj(await rest.patch('/v1/orgs/profile', { slug: handle })).slug)
    if (!saved || saved !== handle) throw new Error('Check the page address.')
    return saved
  },
  'company.lock': async ({ setting, value }, rest) => {
    const path = `/v1/orgs/settings/personal-locks/${seg(setting)}`
    if (value === null) await rest.delete(path)
    else await rest.put(path, { value })
  },
})
