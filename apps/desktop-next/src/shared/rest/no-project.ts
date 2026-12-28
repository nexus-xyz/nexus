import { defineRest } from './api'
import { bool, list, obj, seg, str } from './read'

// What Gateway offers a cloud session with no project beside the core protocol: a next message to suggest, and what a new one may choose.

export interface CloudChoices {
  /** The teams of the person, where a session's spend may go. */
  teams: { slug: string; name: string }[]
  /** Where it goes when a message names none. */
  defaultTeam?: string
  /** The organization offers web search (GPUI: `web_search_offered`). */
  webSearch: boolean
}

declare module './api' {
  interface RestApi {
    /** The first line of a message, and how many later messages have it too: the core protocol does not tell a message's id. Null: no such message, or one with no words. */
    'noProject.message': { params: { session: string; message: string }; result: { line: string; later: number } | null }
    'noProject.suggest': { params: { session: string }; result: string | null }
    'noProject.choices': { params: void; result: CloudChoices }
  }
}

const plain = (text: string) => text.replace(/\s+/g, ' ').trim()

export default defineRest<'noProject'>({
  'noProject.message': async ({ session, message }, rest) => {
    const messages = list(await rest.get(`/v1/chat/sessions/${seg(session)}`), 'messages')
    const at = messages.findIndex(({ id }) => id === message)
    const line = plain(str(messages[at]?.content).trim().split('\n')[0]!).slice(0, 300)
    return line ? { line, later: messages.slice(at + 1).filter(({ content }) => plain(str(content)).includes(line)).length } : null
  },
  'noProject.suggest': async ({ session }, rest) => (await rest.post<{ suggestion?: string | null }>(`/v1/chat/sessions/${encodeURIComponent(session)}/suggest`, {})).suggestion ?? null,
  'noProject.choices': async (_params, rest) => {
    const [me, settings] = await Promise.all([rest.shared('/v1/tenants/me').then(obj), rest.shared('/v1/orgs/settings').then(obj)])
    const domains = obj(settings['webSearch.domains'])
    // Gateway cannot keep a domain list or zero data retention yet, so no search runs with either.
    const held = bool(settings['webSearch.requireZdr']) || list(domains, 'allow').length > 0 || list(domains, 'deny').length > 0
    return {
      teams: list(me, 'teams').flatMap((team) => (str(team.slug) ? [{ slug: str(team.slug), name: str(team.name) || str(team.slug) }] : [])),
      defaultTeam: str(obj(me.team).slug) || undefined,
      webSearch: str(settings['webSearch.engine']) === 'borrowed' && !held,
    }
  },
})
