import { Refused, type Routes } from '../routes'
import type { World } from '../world'
import { ownersOnly } from './analytics'
import { chatShares } from './chat'
import { pageShares } from './library'

// What goes outside the organization, of sessions and of pages, with Gateway's own rules.

interface Person {
  email: string
  status: string
  opens: number
  lastOpenedAt?: string
  requestedAt?: string
  message?: string
}
interface Outside {
  id: string
  title: string
  status: string
  audience: { kind: string; people?: string[] }
  author?: { name?: string; email?: string }
  team?: string
  createdAt: string
  expiresAt?: string
  opens?: number
  reports?: number
  people?: Person[]
}
const everything = (world: World): Outside[] => {
  // The records themselves: what is changed here is changed everywhere.
  const chats = chatShares(world).map(({ share, title }) => Object.assign(share, { title }) as Outside)
  return [...chats, ...(pageShares(world) as Outside[])].filter(({ audience }) => audience.kind === 'external' || audience.kind === 'public')
}
const readersOf = (one: Outside): Person[] => (one.people ??= (one.audience.people ?? []).map((email) => ({ email, status: 'granted', opens: 0 })))
const opensOf = (one: Outside) => one.opens ?? readersOf(one).reduce((sum, { opens }) => sum + opens, 0)
const oneOf = (world: World, id?: string) => {
  const found = everything(world).find((one) => one.id === id)
  if (!found) throw new Refused(404, 'artifact_not_found', 'No such artifact.')
  return found
}
const access = (one: Outside) => ({ id: one.id, audience: one.audience.kind, status: one.status, opens: opensOf(one), reports: one.reports ?? 0, people: readersOf(one) })
const RIGHT = 'artifacts.manage_external'

export default {
  'GET /v1/artifacts/external': ({ world, query }) => {
    ownersOnly(world, RIGHT)
    const all = everything(world).sort((a, b) => b.createdAt.localeCompare(a.createdAt))
    const [audience, status, author, team, words] = [query.get('audience'), query.get('status') ?? 'active', query.get('author'), query.get('team'), (query.get('q') ?? '').toLowerCase()]
    const found = all.filter((one) => (!audience || one.audience.kind === audience) && (status === 'all' || one.status === status) && (!author || one.author?.email === author) && (!team || one.team === team) && one.title.toLowerCase().includes(words))
    const [from, most] = [Number(query.get('cursor') ?? 0), Number(query.get('limit') ?? 50)]
    const working = all.filter((one) => one.status === 'active')
    const count = (kind: string) => working.filter((one) => one.audience.kind === kind).length
    return {
      artifacts: found.slice(from, from + most).map((one) => ({ ...one, author: one.author ?? { name: 'Sam Example' }, opens: opensOf(one), reports: one.reports ?? 0, readers: readersOf(one).filter((p) => p.status === 'granted').length, requests: readersOf(one).filter((p) => p.status === 'requested').length })),
      totals: { active: working.length, named: count('external'), public: count('public') },
      ...(from + most < found.length && { nextCursor: String(from + most) }),
    }
  },
  'POST /v1/artifacts/revoke': ({ world, body }) => {
    ownersOnly(world, RIGHT)
    const { ids } = body as { ids?: string[] }
    if (!ids?.length || ids.length > 100) throw new Refused(400, 'invalid_request', 'Name 1 to 100 artifacts.')
    const [revoked, skipped]: object[][] = [[], []]
    for (const id of ids) {
      const one = everything(world).find((share) => share.id === id)
      if (one?.status !== 'active') skipped!.push({ id, reason: one ? 'already_revoked' : 'not_found' })
      else revoked!.push(Object.assign(one, { status: 'revoked', revokedAt: new Date().toISOString() }))
    }
    return { revoked, skipped }
  },
  'GET /v1/artifacts/:id/access': ({ world, params }) => access(oneOf(world, params.id)),
  'POST /v1/artifacts/:id/access': ({ world, params, body }) => {
    const one = oneOf(world, params.id)
    const WORDS = { grant: 'granted', deny: 'denied', remove: 'removed' } as const
    if (one.audience.kind !== 'external') throw new Refused(400, 'not_external', 'This link has nobody to add.')
    if (one.status !== 'active') throw new Refused(400, 'artifact_revoked', 'This artifact is revoked.')
    const people = readersOf(one).map((person) => ({ ...person }))
    for (const [word, emails] of Object.entries(body as Record<string, string[]>)) {
      const status = WORDS[word as keyof typeof WORDS]
      if (!status) throw new Refused(400, 'invalid_request', 'Send grant, deny or remove.')
      for (const email of emails) {
        const known = people.find((person) => person.email === email)
        if (known) known.status = status
        else if (status === 'granted') people.push({ email, status, opens: 0 })
      }
    }
    const granted = people.filter(({ status }) => status === 'granted')
    if (granted.length === 0) throw new Refused(400, 'audience_empty', 'An artifact shared with named people keeps at least one. Revoke it to stop sharing.')
    one.people = people
    one.audience.people = granted.map(({ email }) => email)
    return access(one)
  },
} satisfies Routes
