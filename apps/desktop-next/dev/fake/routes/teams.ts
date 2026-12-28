import { part, Refused, type Routes } from '../routes'

const DAY = '2026-01-05T00:00:00Z'
const make = () => [
  { slug: 'platform', name: 'Platform', level: 'department', description: 'Runs the pipes.', parent: '', members: [{ userId: 'u_ana', email: 'ana@example.com', name: 'Ana Lima', role: 'lead', isDefault: true }] },
  { slug: 'core', name: 'Core', level: 'team', description: '', parent: 'platform', members: [{ userId: 'u_sam', email: 'sam@example.com', name: 'Sam Example', role: 'member', isDefault: false }] },
]
type Team = ReturnType<typeof make>[number]
type Pending = { id: string; teamId: string; team: string; email: string; role: string; home: boolean; createdAt: string }
const waiting = (): Pending[] => [{ id: 'p_1', teamId: 'team_platform', team: 'platform', email: 'new@example.com', role: 'member', home: true, createdAt: '2026-12-20T00:00:00Z' }]
const PEOPLE: Record<string, { userId: string; email: string; name: string }> = {
  'sam@example.com': { userId: 'u_sam', email: 'sam@example.com', name: 'Sam Example' },
  'ana@example.com': { userId: 'u_ana', email: 'ana@example.com', name: 'Ana Lima' },
  'kim@example.com': { userId: 'u_kim', email: 'kim@example.com', name: 'Kim Park' },
}
const LABEL = /^[a-z0-9][a-z0-9-]*$/

const one = (all: Team[], slug: string) => {
  const found = all.find((t) => t.slug === slug)
  if (!found) throw new Refused(404, 'team_not_found', 'No such team.')
  return found
}
const under = (all: Team[], slug: string): Team[] => all.filter((t) => t.parent === slug).flatMap((t) => [t, ...under(all, t.slug)])
const path = (all: Team[], team: Team): Team[] => (team.parent ? [...path(all, one(all, team.parent)), one(all, team.parent)] : [])
const head = (all: Team[], team: Team, pending: Pending[]) => {
  const mine = team.members.find((m) => m.userId === 'u_sam')
  const inside = [team, ...under(all, team.slug)]
  return {
    id: `team_${team.slug}`,
    slug: team.slug,
    name: team.name,
    level: team.level,
    parent: team.parent,
    createdAt: DAY,
    members: team.members.length,
    pending: pending.filter((p) => p.team === team.slug).length,
    headcount: new Set([...inside.flatMap((t) => t.members.map((m) => m.email)), ...pending.filter((p) => inside.some((t) => t.slug === p.team)).map((p) => p.email)]).size,
    childCount: all.filter((t) => t.parent === team.slug).length,
    myRole: mine?.role,
    isDefault: mine?.isDefault ?? false,
  }
}
const node = (all: Team[], team: Team, pending: Pending[]): object => ({
  ...head(all, team, pending),
  leads: team.members.filter((m) => m.role === 'lead'),
  children: all.filter((c) => c.parent === team.slug).map((c) => node(all, c, pending)),
})

export default {
  'GET /v1/teams': ({ world }) => {
    const all = part(world, 'teams', make)
    const pending = part(world, 'teamsPending', waiting)
    return { teams: all.map((t) => head(all, t, pending)), tree: all.filter((t) => !t.parent).map((t) => node(all, t, pending)) }
  },
  'GET /v1/teams/pending': ({ world, query }) => {
    const pending = part(world, 'teamsPending', waiting)
    if (query.get('by') !== 'person') return { pending }
    const all = part(world, 'teams', make)
    const emails = [...new Set(pending.map((p) => p.email))]
    return {
      invitations: 'available',
      people: emails.map((email) => {
        const mine = pending.filter((p) => p.email === email)
        return { email, since: mine[0]!.createdAt, home: mine.find((p) => p.home)?.team, teams: mine.map((p) => ({ id: p.teamId, slug: p.team, name: one(all, p.team).name, role: p.role, home: p.home })) }
      }),
    }
  },
  'DELETE /v1/teams/pending': ({ world, query }) => {
    const pending = part(world, 'teamsPending', waiting)
    const id = query.get('id')
    const email = query.get('email')
    if (!id && !email) throw new Refused(400, 'bad_request', 'id or email is required.')
    const left = pending.filter((p) => p.id !== id && p.email !== email)
    if (left.length === pending.length) throw new Refused(404, 'not_found', 'Nothing is pending.')
    const cancelled = pending.filter((p) => !left.includes(p))
    pending.splice(0, pending.length, ...left)
    return { cancelled }
  },
  'GET /v1/teams/:slug': ({ world, params }) => {
    const all = part(world, 'teams', make)
    const pending = part(world, 'teamsPending', waiting)
    const team = one(all, params.slug!)
    return {
      ...head(all, team, pending),
      description: team.description,
      memberList: team.members,
      pendingList: pending.filter((p) => p.team === team.slug),
      path: path(all, team).map((t) => ({ slug: t.slug, name: t.name })),
      children: all.filter((t) => t.parent === team.slug).map((t) => head(all, t, pending)),
    }
  },
  // `rest.teamBudgets`: by slug, what GET answers. `false`: the read fails.
  'GET /v1/teams/:slug/budget': ({ world, params }) => {
    const team = one(part(world, 'teams', make), params.slug!)
    const budget = part(world, 'teamBudgets', () => ({ ...(world.rest?.teamBudgets as Record<string, object | false> | undefined) }))[team.slug]
    if (budget === false) throw new Refused(500, 'internal', 'Something went wrong.')
    return { team: { slug: team.slug, name: team.name }, scope: 'cap', budget: budget ?? null, canManage: true }
  },
  'PUT /v1/teams/:slug/budget': ({ world, params, body }) => {
    const team = one(part(world, 'teams', make), params.slug!)
    const { amountUsdDecimal, period, mode } = body as { amountUsdDecimal: string; period: string; mode: string }
    if (mode !== 'hard_stop') throw new Refused(400, 'mode_not_available', 'Only hard_stop is available.')
    const all = part(world, 'teamBudgets', () => ({ ...(world.rest?.teamBudgets as Record<string, object | false> | undefined) }))
    const was = all[team.slug] as { spentUsd?: number; reservedUsd?: number; resetsAt?: string } | undefined
    all[team.slug] = { limitUsd: Number(amountUsdDecimal), spentUsd: was?.spentUsd ?? 0, reservedUsd: was?.reservedUsd ?? 0, period, resetsAt: was?.resetsAt ?? '2027-01-01T00:00:00Z' }
  },
  'POST /v1/teams': ({ world, body }) => {
    const all = part(world, 'teams', make)
    const { slug, name, description = '', parent = '', level = '' } = body as Partial<Team>
    if (!name || !slug || !LABEL.test(slug) || (level && !LABEL.test(level))) throw new Refused(400, 'bad_request', 'A team needs a name, and a slug of letters, digits and dashes.')
    if (all.some((t) => t.slug === slug)) throw new Refused(409, 'taken', 'A team already has this slug.')
    if (parent) one(all, parent)
    all.push({ slug, name, description, parent, level, members: [] })
    return { slug, name }
  },
  'PATCH /v1/teams/:slug': ({ world, params, body }) => {
    const all = part(world, 'teams', make)
    const team = one(all, params.slug!)
    const changes = body as { name?: string; slug?: string; description?: string | null; level?: string | null; parent?: string | null }
    if (changes.slug && (!LABEL.test(changes.slug) || all.some((t) => t !== team && t.slug === changes.slug))) throw new Refused(409, 'taken', 'A team already has this slug.')
    if (changes.level && !LABEL.test(changes.level)) throw new Refused(400, 'bad_request', 'A level is a short label.')
    if (changes.parent && (changes.parent === team.slug || under(all, team.slug).some((t) => t.slug === changes.parent))) throw new Refused(409, 'cycle', 'A team cannot be moved under itself.')
    if (changes.parent) one(all, changes.parent)
    const was = team.slug
    Object.assign(team, Object.fromEntries(Object.entries(changes).map(([key, value]) => [key, value ?? ''])))
    for (const other of all) if (other.parent === was) other.parent = team.slug
    return { slug: team.slug, name: team.name }
  },
  'DELETE /v1/teams/:slug': ({ world, params, query }) => {
    const all = part(world, 'teams', make)
    const team = one(all, params.slug!)
    const gone = [team, ...under(all, team.slug)]
    if (gone.length > 1 && query.get('cascade') !== '1') throw new Refused(409, 'team_has_children', 'Delete the teams under it first.')
    all.splice(0, all.length, ...all.filter((t) => !gone.includes(t)))
  },
  'POST /v1/teams/:slug/members': ({ world, params, body }) => {
    const all = part(world, 'teams', make)
    const team = one(all, params.slug!)
    const { userId, email, role, home } = body as { userId?: string; email?: string; role?: string; home?: boolean }
    if ((!userId && !email) || (role !== 'member' && role !== 'lead')) throw new Refused(400, 'bad_request', 'A person and a role are required.')
    const known = userId ? Object.values(PEOPLE).find((p) => p.userId === userId) : PEOPLE[email!]
    if (!known) {
      const pending = part(world, 'teamsPending', waiting)
      const entry = { id: `p_${pending.length + 2}`, teamId: `team_${team.slug}`, team: team.slug, email: email ?? userId!, role, home: !!home, createdAt: new Date().toISOString() }
      pending.push(entry)
      return { pending: true, entry }
    }
    const member = { ...known, role, isDefault: !!home || !all.some((t) => t.members.some((m) => m.userId === known.userId)) }
    if (member.isDefault) for (const t of all) for (const m of t.members) if (m.userId === known.userId) m.isDefault = false
    team.members = [...team.members.filter((m) => m.userId !== known.userId), member]
    return { member }
  },
  'DELETE /v1/teams/:slug/members/:id': ({ world, params }) => {
    const team = one(part(world, 'teams', make), params.slug!)
    if (!team.members.some((m) => m.userId === params.id)) throw new Refused(404, 'not_found', 'Not in this team.')
    team.members = team.members.filter((m) => m.userId !== params.id)
  },
  'PUT /v1/people/me/default-team': ({ world, body }) => {
    const all = part(world, 'teams', make)
    const next = one(all, (body as { team: string }).team)
    if (!next.members.some((m) => m.userId === 'u_sam')) throw new Refused(409, 'not_a_member', 'You are not in that team.')
    for (const t of all) for (const m of t.members) if (m.userId === 'u_sam') m.isDefault = t === next
  },
} satisfies Routes
