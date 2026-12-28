import { defineRest, type Rest } from './api'

// The skills a person can call with "/": their own, and the organization's library.

export interface Skill {
  name: string
  description: string
  /** `yours`, `organization` or `team`. */
  from: 'yours' | 'organization' | 'team'
}

declare module './api' {
  interface RestApi {
    'skills.list': { params: void; result: Skill[] }
  }
}

type Row = { name?: string; description?: string; scope?: string }
const read = async (rest: Rest, path: string) => (await rest.get<{ skills?: Row[] }>(path)).skills ?? []

export default defineRest<'skills'>({
  'skills.list': async (_params, rest) => {
    const [own, library] = await Promise.allSettled([read(rest, '/v1/skills'), read(rest, '/v1/skill-library')])
    if (own.status === 'rejected' && library.status === 'rejected') throw own.reason
    const rows = (result: typeof own, from: (row: Row) => Skill['from']) =>
      result.status === 'fulfilled' ? result.value.flatMap((row) => (row.name ? [{ name: row.name, description: row.description ?? '', from: from(row) }] : [])) : []
    const skills = [...rows(own, () => 'yours'), ...rows(library, (row) => (row.scope === 'team' ? 'team' : 'organization'))]
    return skills.filter((skill, at) => skills.findIndex(({ name }) => name === skill.name) === at)
  },
})
