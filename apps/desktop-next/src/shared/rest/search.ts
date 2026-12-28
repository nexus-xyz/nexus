import { defineRest } from './api'
import { list, obj, str } from './read'

/** One result of Gateway's search (nexus-client-core/src/search.rs). */
export interface SearchHit {
  /** The group's name: Sessions, Artifacts, People, Teams, Models. */
  group: string
  /** `session`, `artifact`, `member`, `invitation`, `team`, `model` or `policy`. */
  entity: string
  id: string
  title: string
  subtitle?: string
  /** Of a session: the words around the match, when a message has it and not only the title. */
  snippet?: string
}

declare module './api' {
  interface RestApi {
    /** What matches among sessions, artifacts, people, teams and models: six of each at most. */
    'search.find': { params: { query: string }; result: SearchHit[] }
  }
}

export default defineRest<'search'>({
  'search.find': async ({ query }, rest) => {
    const answer = obj(await rest.get(`/v1/search?q=${encodeURIComponent(query)}&types=chats,artifacts,people,teams,models&limit=6`))
    return list(answer, 'groups').flatMap((group) =>
      list(group, 'results')
        .map((hit) => ({ group: str(group.label), entity: str(hit.entity), id: str(hit.id), title: str(hit.title), subtitle: str(hit.subtitle) || undefined, ...(str(hit.messageId) && { snippet: str(obj(hit.snippet).text) || undefined }) }))
        .filter((hit) => hit.id && hit.title),
    )
  },
})
