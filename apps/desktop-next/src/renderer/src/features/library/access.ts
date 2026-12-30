import type { Audience, PageShare, PeopleChange, ShareBody, Sharing } from '@shared/rest/pages'

// Who can open a page, from its links (GPUI page_share_access.rs). Each link has one audience and one role. General
// access is the one link for the organization or for everyone. The others hold the people and the teams. A change says
// which links hold the new access: the ones that already do stay, so their addresses keep working.

export type Role = PageShare['role']
export type General = Extract<Audience, 'org' | 'public'>
export type MemberKind = Exclude<Audience, General>
export interface Member {
  kind: MemberKind
  /** A team's short name, or an email. */
  id: string
  role: Role
}
export interface Access {
  general?: { kind: General; role: Role }
  members: readonly Member[]
  /** The version that readers see. None: always the latest. Editors always write the latest. */
  pin?: number
}

export const ROLE: Record<Role, string> = { view: 'Viewer', edit: 'Editor' }
/** A link for everyone only reads, and people outside never edit. */
export const rolesOf = (kind: Audience): Role[] => (kind === 'public' || kind === 'external' ? ['view'] : ['view', 'edit'])

/** `shares`: the working links, newest first. */
export function readAccess(shares: readonly PageShare[]): Access {
  const members: Member[] = []
  let general: Access['general']
  for (const { audience, role, teams, people } of shares) {
    if (audience === 'org' || audience === 'public') general ??= { kind: audience, role }
    else for (const id of audience === 'teams' ? teams : people) if (!members.some((one) => one.kind === audience && one.id === id)) members.push({ kind: audience, id, role })
  }
  const pin = shares.find(({ role }) => role !== 'edit')?.version
  return { members, ...(general && { general }), ...(pin && { pin }) }
}

/** With a role: they have it from now on. With none: no more access. */
export function withMember(access: Access, kind: MemberKind, id: string, role: Role | undefined): Access {
  const at = access.members.findIndex((one) => one.kind === kind && one.id === id)
  if (!role) return { ...access, members: access.members.filter((_, i) => i !== at) }
  return { ...access, members: at < 0 ? [...access.members, { kind, id, role }] : access.members.map((one, i) => (i === at ? { ...one, role } : one)) }
}

/** When the link for everyone ends: when it does now (`current`), never, or after a time such as `7d`. */
export type Expiry = string

function bodiesOf(access: Access, expiry: Expiry, was: PageShare | undefined): ShareBody[] {
  const { general, members, pin } = access
  const seen = (role: Role) => (pin && role !== 'edit' ? { version: pin } : {})
  const bodies: ShareBody[] = []
  if (general) {
    const ends = general.kind !== 'public' || expiry === 'never' ? {} : expiry === 'current' ? (was?.expiresAt ? { expiresAt: was.expiresAt } : {}) : { expiresIn: expiry }
    bodies.push({ audience: general.kind, role: general.role, ...seen(general.role), ...ends })
  }
  for (const kind of ['teams', 'people', 'external'] as const)
    for (const role of ['view', 'edit'] as const) {
      const who = members.filter((one) => one.kind === kind && one.role === role).map(({ id }) => id).sort()
      if (who.length) bodies.push({ audience: kind, role, [kind === 'teams' ? 'teams' : 'people']: who, ...seen(role) })
    }
  return bodies
}

const same = (a: readonly string[] = [], b: readonly string[] = []) => JSON.stringify([...a].sort()) === JSON.stringify([...b].sort())
/** Whether a link is what `body` would make. A new time to end always makes a new link. */
const holds = (share: PageShare, body: ShareBody) => share.audience === body.audience && share.role === body.role && same(share.teams, body.teams) && same(share.people, body.people) && share.version === (body.version ?? 0) && !body.expiresIn && share.expiresAt === (body.expiresAt ?? '')

/** The links to make and the links to end for this access. People outside come and go on the link that they have (`people`): the others keep theirs. */
export function planOf(shares: readonly PageShare[], access: Access, expiry: Expiry): { create: ShareBody[]; end: string[]; people?: PeopleChange } {
  const left = [...shares]
  let people: PeopleChange | undefined
  const create = bodiesOf(access, expiry, publicLink(shares)).filter((body) => {
    const at = left.findIndex((share) => holds(share, body))
    if (at >= 0) left.splice(at, 1)
    if (at >= 0 || body.audience !== 'external') return at < 0
    const same = left.findIndex((share) => share.audience === 'external' && share.version === (body.version ?? 0))
    if (same < 0) return true
    const [{ id, people: had }] = left.splice(same, 1) as [PageShare]
    const wanted = body.people ?? []
    people = { id, grant: wanted.filter((one) => !had.includes(one)), remove: had.filter((one) => !wanted.includes(one)) }
    return false
  })
  return { create, end: left.map(({ id }) => id), ...(people && { people }) }
}

type Link = Pick<PageShare, 'audience' | 'expiresAt'>
export const publicLink = <One extends Link>(shares: readonly One[]) => shares.find(({ audience }) => audience === 'public')
/** The link to copy: the one that lets the most people in. */
export const linkOf = (shares: readonly PageShare[]): string => (shares.find(({ audience }) => audience === 'org' || audience === 'public') ?? shares[0])?.link ?? ''

/** When a link for everyone may end, within the organization's rule. The first is what a new link gets. */
export function expiries({ expiry: { maxDays, required }, shares }: Pick<Sharing, 'expiry'> & { shares: readonly Link[] }): { value: Expiry; label: string }[] {
  const days = [1, 7, 30, 90, 365].filter((d) => !maxDays || d <= maxDays)
  if (maxDays && !days.includes(maxDays)) days.push(maxDays)
  const now = publicLink(shares)
  const never = !required && !maxDays
  return [
    ...(now?.expiresAt ? [{ value: 'current', label: `On ${new Date(now.expiresAt).toLocaleDateString()}` }] : now && !never && !required ? [{ value: 'current', label: 'Never' }] : []),
    ...(never ? [{ value: 'never', label: 'Never' }] : []),
    ...days.map((d) => ({ value: `${d}d`, label: d === 1 ? 'In 1 day' : `In ${d} days` })),
  ]
}

/** What typed words name: somebody of the organization, a team, or an email of somebody outside it. */
export function whoIs(typed: string, { people, teams }: Pick<Sharing, 'people' | 'teams'>): Pick<Member, 'kind' | 'id'> | undefined {
  const words = typed.trim().toLowerCase()
  const is = ({ id, label }: { id: string; label: string }) => id.toLowerCase() === words || label.toLowerCase() === words
  const person = people.find(is)
  if (person) return { kind: 'people', id: person.id }
  const team = teams.find(is)
  if (team) return { kind: 'teams', id: team.id }
  return /^[^\s@,;]+@[^\s@,;]+$/.test(words) ? { kind: 'external', id: words } : undefined
}

export function suggest(typed: string, { people, teams, me }: Pick<Sharing, 'people' | 'teams' | 'me'>, access: Access): { kind: 'people' | 'teams'; id: string; label: string }[] {
  const words = typed.trim().toLowerCase()
  if (!words) return []
  return [...people.map((one) => ({ kind: 'people' as const, ...one })), ...teams.map((one) => ({ kind: 'teams' as const, ...one }))]
    .filter(({ kind, id, label }) => (id.toLowerCase().includes(words) || label.toLowerCase().includes(words)) && id.toLowerCase() !== me.email.toLowerCase() && !access.members.some((one) => one.kind === kind && one.id === id))
    .slice(0, 5)
}

export const generalName = (kind: General | undefined, org: string) => (kind === 'org' ? `Anyone at ${org}` : kind === 'public' ? 'Anyone with the link' : 'Only people with access')
export const whoOpens = ({ general, members }: Access, org: string) =>
  general?.kind === 'org' ? `Anyone at ${org} can open this link.` : general ? 'Anyone with the link can open it.' : members.length ? 'Only people with access can open this link.' : 'Only you can open it.'
