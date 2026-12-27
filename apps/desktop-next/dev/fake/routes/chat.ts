import { part, Refused, type Routes } from '../routes'
import type { World } from '../world'
import { readChat } from './reads'

interface Share {
  id: string
  version: number
  status: 'active' | 'revoked'
  audience: { kind: string; teams?: string[]; people?: string[] }
  allowContinue: boolean
  messageCount: number
  createdAt: string
  revokedAt?: string
  expiresAt?: string
  opens?: number
  reports?: number
  people?: { email: string; status: string; opens: number; requestedAt?: string; message?: string }[]
}
const all = (world: World) => part(world, 'chatShares', (): Record<string, Share[]> => ({}))
const outside = ({ kind }: Share['audience']) => kind === 'external' || kind === 'public'
const chatOf = (world: World, id = '') => {
  const found = world.cloud?.sessions?.find(({ row }) => row.id === id && row.kind === 'chat')
  if (!found) throw new Refused(404, 'chat_session_not_found', 'No such session.')
  return found
}
const said = (events: readonly Record<string, unknown>[]) => events.filter(({ kind }) => kind === 'user' || kind === 'text')
const countOf = (world: World, id: string) => said(chatOf(world, id).events ?? []).length
const end = (share: Share) => share.status === 'active' && Object.assign(share, { status: 'revoked', revokedAt: new Date().toISOString() })
/** One version, of any session. */
export const chatShare = (world: World, id = '') => Object.values(all(world)).flat().find((one) => one.id === id)
export const endChatShare = (world: World, id = '') => {
  const found = chatShare(world, id)
  if (found) end(found)
}
const outsideShare = (world: World, id?: string) => {
  const found = chatShare(world, id)
  if (!found || !outside(found.audience)) throw new Refused(404, 'artifact_not_found', 'No such artifact.')
  return found
}
const access = ({ id, audience, status, opens = 0, reports = 0, people = [] }: Share) => ({ id, audience: audience.kind, status, opens, reports, people })

export default {
  'POST /v1/chat/sessions/:session/suggest': () => ({ suggestion: 'Add a test for that' }),
  'GET /v1/chat/sessions/:session': ({ world, params }) => {
    const id = params.session!
    const read = readChat(world, id)
    if (read) return read
    const { row, events = [] } = chatOf(world, id)
    const versions = all(world)[id] ?? []
    const now = versions.findLast(({ status }) => status === 'active')
    return {
      id,
      title: row.title,
      messageCount: countOf(world, id),
      // The ids of messages are Gateway's own (`chm_1` is the first): the core protocol has others.
      messages: said(events).map(({ kind, text }, at) => ({ id: `chm_${at + 1}`, role: kind === 'user' ? 'user' : 'assistant', content: String(text) })),
      visibility: now ? 'shared' : 'private',
      artifacts: versions.map(({ audience, ...one }) => ({ ...one, audience: audience.kind })),
      ...(now && {
        sharing: { artifactId: now.id, version: now.version, audience: { teams: [], people: [], ...now.audience }, allowContinue: now.allowContinue, expiresAt: now.expiresAt, url: `/artifacts/${now.id}`, viewerUrl: `https://nexus.example/a/${now.id}`, ...(now.audience.kind === 'public' && { publicUrl: `https://nexus.example/a/tok_${now.id}` }) },
      }),
    }
  },
  // Gateway's own rules, so that the app cannot pass here with what it refuses.
  'POST /v1/chat/sessions/:session/share': ({ world, params, body }) => {
    const id = params.session!
    const { audience, teams, people, allowContinue = false, expiresIn, expiresAt, replace = false, ...other } = body as Record<string, unknown>
    const bad = (why: string) => new Refused(400, 'invalid_request', why)
    const no = (code: string, why: string) => new Refused(403, code, why)
    if (Object.keys(other).length) throw bad(`Not a field: ${Object.keys(other).join(', ')}.`)
    if (typeof allowContinue !== 'boolean' || typeof replace !== 'boolean') throw bad('allowContinue and replace must be true or false')
    if (!['org', 'teams', 'people', 'external', 'public'].includes(audience as string)) throw bad('Choose who can open it.')
    if (audience === 'teams' && !(teams as string[] | undefined)?.length) throw bad('Choose at least one team.')
    if ((audience === 'people' || audience === 'external') && !(people as string[] | undefined)?.length) throw bad('Choose at least one person.')
    if (audience !== 'public' && (expiresIn || expiresAt)) throw bad('only public links expire; revoke other artifacts when they should stop opening')
    const rules = (world.rest?.orgSettings ?? {}) as Record<string, unknown>
    const mode = rules['artifacts.external'] ?? 'public'
    if (outside({ kind: audience as string }) && mode === 'off') throw no('external_sharing_off', 'Your organization has turned off sharing outside it.')
    if (audience === 'public' && mode !== 'public') throw no('public_links_off', 'Your organization has turned off public links.')
    const { allow = [] } = (rules['artifacts.external.domains'] ?? {}) as { allow?: string[] }
    const stranger = audience === 'external' && allow.length && (people as string[]).find((one) => !allow.includes(one.split('@')[1]!))
    if (stranger) throw no('external_domain_not_allowed', `Your organization does not allow sharing with ${stranger}.`)
    const { maxDays = 30, required = false } = (rules['artifacts.external.expiry'] ?? {}) as { maxDays?: number | null; required?: boolean }
    const days = expiresAt ? (Date.parse(expiresAt as string) - Date.now()) / 86_400_000 : expiresIn ? Number((expiresIn as string).slice(0, -1)) : undefined
    if (audience === 'public' && (days === undefined ? required || maxDays : days <= 0 || (maxDays && days > maxDays))) throw bad('A public link needs an expiry within your organization’s maximum.')
    if (countOf(world, id) === 0) throw new Refused(400, 'chat_session_empty', 'this session has no messages yet, so there is nothing to share')
    const versions = (all(world)[id] ??= [])
    if (replace) versions.forEach(end)
    const made: Share = { id: `art_${id}_${versions.length + 1}`, version: versions.length + 1, status: 'active', audience: { kind: audience as string, teams: teams as string[], people: people as string[] }, allowContinue, messageCount: countOf(world, id), createdAt: new Date().toISOString(), expiresAt: days === undefined ? undefined : new Date(Date.now() + days * 86_400_000).toISOString() }
    if (audience === 'external') made.people = (people as string[]).map((email) => ({ email, status: 'granted', opens: 0 }))
    versions.push(made)
    return { id: made.id, version: made.version }
  },
  'DELETE /v1/chat/sessions/:session/share': ({ world, params }) => {
    chatOf(world, params.session)
    all(world)[params.session!]?.forEach(end)
    return { sessionId: params.session, visibility: 'private', revoked: [] }
  },
  'GET /v1/artifacts/:id/access': ({ world, params }) => access(outsideShare(world, params.id)),
  'POST /v1/artifacts/:id/access': ({ world, params, body }) => {
    const share = outsideShare(world, params.id)
    const WORDS = { grant: 'granted', deny: 'denied', remove: 'removed' } as const
    for (const [word, emails] of Object.entries(body as Record<string, string[]>)) {
      const status = WORDS[word as keyof typeof WORDS]
      if (!status) throw new Refused(400, 'invalid_request', 'Send grant, deny or remove.')
      for (const person of share.people ?? []) if (emails.includes(person.email)) person.status = status
    }
    return access(share)
  },
} satisfies Routes
