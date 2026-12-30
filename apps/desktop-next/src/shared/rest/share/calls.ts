import { defineRest } from '../api'
import type { Audience } from '../pages'
import { blockedBy, choices } from '../pages/calls'
import { bool, list, num, obj, query, seg, str, strings, type Obj } from '../read'
import type { OutsideShare, SessionSharing, ShareVersion } from '../share'
import { readersOf } from './readers'

const AUDIENCES: readonly string[] = ['org', 'teams', 'people', 'external', 'public']
/** An audience that this app does not know counts as everyone: never say that fewer people can open it than can. */
const audienceOf = (value: unknown): Audience => (AUDIENCES.includes(str(value)) ? (str(value) as Audience) : 'public')
const session = (id: string) => `/v1/chat/sessions/${seg(id)}`
const artifact = (id: string) => `/v1/artifacts/${seg(id)}`

const outsideShare = (one: Obj): OutsideShare => {
  const [author, audience] = [obj(one.author), obj(one.audience)]
  return {
    id: str(one.id),
    title: str(one.title) || 'Untitled',
    by: str(author.name) || str(author.email) || 'Someone',
    team: str(one.team),
    public: audience.kind === 'public',
    people: strings(audience.people),
    active: one.status === 'active',
    opens: num(one.opens) ?? 0,
    requests: num(one.requests) ?? 0,
    reports: num(one.reports) ?? 0,
    code: bool(one.includeCode),
    at: str(one.createdAt),
    expiresAt: str(one.expiresAt),
  }
}
/** The most that Gateway ends in one call. */
const MOST = 100

export default defineRest<'share'>({
  'share.read': async ({ session: id }, rest) => {
    const [answer, settings, me, teams, people] = await Promise.all([
      rest.get(session(id)),
      rest.shared('/v1/orgs/settings'),
      rest.shared('/v1/tenants/me'),
      // A personal organization has neither.
      rest.get('/v1/teams').catch(() => ({})),
      rest.get('/v1/orgs/members').catch(() => ({})),
    ])
    const [chat, rules, tenant] = [obj(answer), obj(settings), obj(obj(me).tenant)]
    if (!str(chat.visibility)) throw new Error("This server can't share sessions.")
    const sharing = obj(chat.sharing)
    const shared = str(chat.visibility) === 'shared'
    // Said to be shared, and not how: that must not look like "only you".
    if (shared && !str(sharing.artifactId)) throw new Error('The server did not say who can open it.')
    const audience = obj(sharing.audience)
    const messages = num(chat.messageCount) ?? list(chat.messages).length
    // Only for "newer messages": without it the rest still holds.
    const copy = shared ? num(obj(await rest.get(artifact(str(sharing.artifactId))).catch(() => ({}))).messageCount) : undefined
    const rule = obj(rules['artifacts.external.expiry'])
    const result: SessionSharing = {
      messages,
      versions: list(chat.artifacts)
        .map((one): ShareVersion => ({ id: str(one.id), version: num(one.version) ?? 0, active: one.status === 'active', audience: audienceOf(one.audience), at: str(one.revokedAt) || str(one.createdAt) }))
        .sort((a, b) => b.version - a.version),
      ...(copy !== undefined && { newer: Math.max(0, messages - copy) }),
      me: str(obj(obj(me).user).email),
      org: str(tenant.kind) === 'personal' ? '' : str(tenant.name) || 'your organization',
      blocked: blockedBy(rules, str(obj(me).role)),
      expiry: { maxDays: num(rule.maxDays), required: rule.required === true },
      domains: strings(obj(rules['artifacts.external.domains']).allow),
      deniedDomains: strings(obj(rules['artifacts.external.domains']).deny),
      outsideMayContinue: rules['artifacts.external.continue'] !== false,
      teams: choices(teams, 'teams', 'slug'),
      people: choices(people, 'members', 'email'),
    }
    if (shared)
      result.now = {
        id: str(sharing.artifactId),
        version: num(sharing.version) ?? 0,
        audience: audienceOf(audience.kind),
        teams: strings(audience.teams),
        people: strings(audience.people),
        link: str(sharing.publicUrl) || str(sharing.viewerUrl) || str(sharing.url),
        expiresAt: str(sharing.expiresAt),
        allowContinue: bool(sharing.allowContinue),
      }
    return result
  },
  'share.set': async ({ session: id, ask }, rest) => void (await rest.post(`${session(id)}/share`, ask)),
  'share.stop': async ({ session: id }, rest) => void (await rest.delete(`${session(id)}/share`)),
  'share.end': async ({ id }, rest) => void (await rest.delete(artifact(id))),
  'share.readers': async ({ id }, rest) => readersOf(await rest.get(`${artifact(id)}/access`)),
  'share.answer': async ({ id, email, answer }, rest) => void (await rest.post(`${artifact(id)}/access`, { [answer]: [email] })),
  'share.outside': async (filters, rest) => {
    const answer = obj(await rest.get(`/v1/artifacts/external${query({ ...filters, limit: 50 })}`))
    const totals = obj(answer.totals)
    return { shares: list(answer.artifacts).map(outsideShare), named: num(totals.named) ?? 0, public: num(totals.public) ?? 0, next: str(answer.nextCursor) }
  },
  'share.endAll': async ({ ids }, rest) => {
    let ended = 0
    for (let at = 0; at < ids.length; at += MOST) ended += list(obj(await rest.post('/v1/artifacts/revoke', { ids: ids.slice(at, at + MOST) })).revoked).length
    return { ended }
  },
})
