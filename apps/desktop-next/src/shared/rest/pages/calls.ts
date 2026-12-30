import { Gateway } from '../../gateway'
import { defineRest } from '../api'
import type { Audience, Choice, PagePin, Sharing } from '../pages'
import { bool, list, num, obj, query, seg, str, strings, type Obj } from '../read'
import { readersOf } from '../share/readers'

/** Which audiences the organization's rules turn off for `role`, in the desktop app's words. `pages`: links for everyone to a page have a rule of their own. */
export function blockedBy(settings: Obj, role: string, pages = false): Sharing['blocked'] {
  const mode = str(settings['artifacts.external']) || 'public'
  const admin = role === 'owner' || role === 'admin'
  const outside = (kind: 'external' | 'public') => {
    if (mode === 'off') return 'Your organization has turned off sharing outside it.'
    if (kind === 'public' && mode !== 'public') return 'Your organization has turned off public links. You can share with specific people.'
    if (settings['artifacts.external.who'] === 'admins' && !admin) return 'Only owners and admins can share outside your organization.'
    if (pages && kind === 'public' && settings['artifacts.pages.public'] === false) return 'Your organization has turned off public links for pages.'
    return undefined
  }
  return { external: outside('external'), public: outside('public') }
}

export const choices = (answer: unknown, key: string, idKey: string): Choice[] =>
  list(obj(answer)[key]).flatMap((row) => (str(row[idKey]) ? [{ id: str(row[idKey]), label: str(row.name) || str(row.email) || str(row[idKey]) }] : []))

/** Making a PowerPoint of a large deck takes a while. */
const EXPORT_TIME = 120_000
/** Gateway names the boards it left out in a header, as percent-encoded JSON. */
export function leftOut(header: string | null): string[] {
  try {
    return list(JSON.parse(decodeURIComponent(header ?? '')) as unknown).flatMap(({ board }) => (str(board) ? [str(board)] : []))
  } catch {
    return []
  }
}
const sessionIn = (answer: Obj): string => {
  const id = str(obj(answer.session).id)
  if (!id) throw new Error("Nexus didn't open a session for it. Try again.")
  return id
}

const comments = (id: string) => `/v1/pages/${seg(id)}/comments`

export default defineRest<'pages'>({
  'pages.page': async ({ id }, rest) => {
    const page = obj(await rest.get(`/v1/pages/${seg(id)}`))
    return { title: str(page.title), format: str(page.format), version: num(page.latestVersion) ?? 1 }
  },
  'pages.sharing': async ({ id }, rest) => {
    const [page, shares, settings, me, teams, people] = await Promise.all([
      rest.get(`/v1/pages/${seg(id)}`),
      rest.get(`/v1/artifacts${query({ scope: 'shared_by_me', session: id, status: 'active', limit: 50 })}`),
      rest.shared('/v1/orgs/settings'),
      rest.shared('/v1/tenants/me'),
      // A personal organization has neither: typing an address outside it still works.
      rest.get('/v1/teams').catch(() => ({})),
      rest.get('/v1/orgs/members').catch(() => ({})),
    ])
    const rule = obj(obj(settings)['artifacts.external.expiry'])
    const [user, tenant] = [obj(obj(me).user), obj(obj(me).tenant)]
    const active = list(obj(shares).artifacts).filter((s) => s.status === 'active')
    // With the rest, so that nothing moves when they come. Without them the person can still change who has access.
    const outside = active.filter((s) => ['external', 'public'].includes(str(obj(s.audience).kind))).map(({ id: share }) => str(share))
    const readers = new Map(await Promise.all(outside.map(async (share) => [share, await rest.get(`/v1/artifacts/${seg(share)}/access`).then(readersOf, () => null)] as const)))
    return {
      me: { name: str(user.name) || str(user.email), email: str(user.email) },
      org: str(tenant.kind) === 'personal' ? '' : str(tenant.name) || 'your organization',
      latestVersion: num(obj(page).latestVersion) ?? 1,
      blocked: blockedBy(obj(settings), str(obj(me).role), true),
      expiry: { maxDays: num(rule.maxDays), required: rule.required === true },
      teams: choices(teams, 'teams', 'slug'),
      people: choices(people, 'members', 'email'),
      shares: active
        .map((s) => {
          const audience = obj(s.audience)
          return {
            id: str(s.id),
            audience: str(audience.kind) as Audience,
            role: s.pageRole === 'edit' ? ('edit' as const) : ('view' as const),
            people: strings(audience.people),
            teams: strings(audience.teams),
            version: num(s.pageVersion) ?? 0,
            link: str(s.publicUrl) || str(s.viewerUrl) || str(s.url),
            expiresAt: str(s.expiresAt),
            ...(readers.has(str(s.id)) && { readers: readers.get(str(s.id)) }),
            at: str(s.createdAt),
          }
        })
        .sort((a, b) => b.at.localeCompare(a.at)),
    }
  },
  'pages.setAccess': async ({ id, create, end, people }, rest) => {
    // The new links first: if one can't be made, or an old one can't be ended, nobody loses access by it.
    for (const body of create) await rest.post(`/v1/pages/${seg(id)}/share`, body)
    if (people) await rest.post(`/v1/artifacts/${seg(people.id)}/access`, { grant: people.grant, remove: people.remove })
    for (const old of end) await rest.delete(`/v1/artifacts/${seg(old)}`)
  },
  'pages.create': async (page, rest) => {
    const id = str(obj(obj(await rest.post('/v1/pages', page)).page).id)
    if (!id) throw new Error("Nexus didn't say where the artifact is. Look for it in Artifacts before you try again.")
    return { id }
  },
  'pages.versions': async ({ id }, rest) =>
    list(obj(await rest.get(`/v1/pages/${seg(id)}`)).versions)
      .map((one) => ({ version: num(one.version) ?? 0, title: str(one.title), at: str(one.createdAt) }))
      .filter(({ version }) => version > 0)
      .sort((a, b) => b.version - a.version),
  'pages.export': async ({ id, format, version, board, scale }, rest) => {
    if (!(rest instanceof Gateway)) throw new Error("This can't be exported here.")
    const { data, headers } = await rest.file(`/v1/pages/${seg(id)}/export${query({ format, board, scale, version })}`, EXPORT_TIME)
    return { data, name: /filename="([^"]+)"/.exec(headers.get('content-disposition') ?? '')?.[1] ?? '', missing: leftOut(headers.get('x-nexus-export-failed')) }
  },
  'pages.remix': async ({ share }, rest) => ({ session: sessionIn(obj(await rest.post(`/v1/artifacts/${seg(share)}/remix`))) }),
  'pages.askBoard': async ({ id, ask, board }, rest) => {
    const answer = obj(await rest.post(`/v1/pages/${seg(id)}/boards/ask`, { ask, board }))
    if (!str(answer.instruction)) throw new Error("Nexus didn't open a session for it. Try again.")
    return { session: sessionIn(answer), instruction: str(answer.instruction) }
  },
  'pages.source': async ({ id, version }, rest) => {
    const answer = await rest.get(`/v1/pages/${seg(id)}/versions/${version}/source`)
    return typeof answer === 'string' ? answer : JSON.stringify(answer, null, 2)
  },
  'pages.comments': async ({ id }, rest) => {
    const answer = obj(await rest.get(comments(id)))
    return {
      owner: bool(answer.owner),
      comments: list(answer.comments).map((c) => ({ id: str(c.id), threadId: str(c.threadId), author: str(c.author) || 'Someone outside your organization', mine: bool(c.mine), body: str(c.body), quote: str(c.quote), ...(c.pin ? { pin: obj(c.pin) as unknown as PagePin } : {}), version: num(c.version) ?? 0, ...(str(c.chatSessionId) && { chat: str(c.chatSessionId) }), resolved: !!str(c.resolvedAt), at: str(c.createdAt) })),
    }
  },
  'pages.comment': async ({ id, body, threadId, version, anchor }, rest) => ({ id: str(obj(await rest.post(comments(id), threadId ? { body, threadId } : { body, ...(version && { version }), ...anchor })).id) }),
  'pages.resolve': async ({ id, comment, resolved }, rest) => void (await rest.patch(`${comments(id)}/${seg(comment)}`, { resolved })),
  'pages.deleteComment': async ({ id, comment }, rest) => void (await rest.delete(`${comments(id)}/${seg(comment)}`)),
})
