import { defineRest } from '../api'
import type { Audience } from '../pages'
import { blockedBy, choices } from '../pages/calls'
import { bool, list, num, obj, seg, str, strings } from '../read'
import type { Reader, SessionSharing, ShareVersion } from '../share'

const AUDIENCES: readonly string[] = ['org', 'teams', 'people', 'external', 'public']
/** An audience that this app does not know counts as everyone: never say that fewer people can open it than can. */
const audienceOf = (value: unknown): Audience => (AUDIENCES.includes(str(value)) ? (str(value) as Audience) : 'public')
const session = (id: string) => `/v1/chat/sessions/${seg(id)}`
const artifact = (id: string) => `/v1/artifacts/${seg(id)}`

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
  'share.readers': async ({ id }, rest) => {
    const answer = obj(await rest.get(`${artifact(id)}/access`))
    return {
      opens: num(answer.opens) ?? 0,
      reports: num(answer.reports) ?? 0,
      people: list(answer.people).flatMap((one): Reader[] => {
        const status = str(one.status)
        if (status !== 'granted' && status !== 'requested' && status !== 'denied') return []
        return [{ email: str(one.email), status, opens: num(one.opens) ?? 0, lastOpenedAt: str(one.lastOpenedAt), requestedAt: str(one.requestedAt), message: str(one.message) }]
      }),
    }
  },
  'share.answer': async ({ id, email, answer }, rest) => void (await rest.post(`${artifact(id)}/access`, { [answer]: [email] })),
})
