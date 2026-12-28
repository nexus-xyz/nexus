import { defineRest } from './api'

// The organizations a person can switch to. `watchAccount` lists the ones that the current token reaches, so the
// switcher needs this.

export interface OrgChoice {
  id: string
  name: string
  /** The person's own space, not an organization with others in it. */
  personal: boolean
  slug?: string
  /** The person's role there (`owner`, `admin`, `member`), when Gateway says. */
  role?: string
  logo?: string
}

declare module './api' {
  interface RestApi {
    'orgs.list': { params: void; result: OrgChoice[] }
  }
}

type Row = { id?: string; slug?: string; name?: string; kind?: string; role?: string; imageUrl?: string }

export default defineRest<'orgs'>({
  'orgs.list': async (_params, rest) => {
    const { orgs = [] } = await rest.get<{ orgs?: Row[] }>('/v1/orgs')
    return orgs
      .flatMap(({ id, slug, name, kind, role, imageUrl }): OrgChoice[] => (id ? [{ id, name: name?.trim() || 'Organization', personal: kind === 'personal', slug, role, logo: imageUrl }] : []))
      .sort((a, b) => Number(b.personal) - Number(a.personal) || a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }))
  },
})
