import { defineRest } from '../api'
import { bool, list, num, obj, query, seg, str, type Obj } from '../read'
import type { Team, TeamBudget, TeamBudgets, PendingPerson } from '../teams'

const walk = (nodes: unknown, depth: number): Team[] =>
  list(nodes)
    .sort((a, b) => str(a.name).localeCompare(str(b.name)))
    .flatMap((node) => [
      {
        id: str(node.id),
        slug: str(node.slug),
        name: str(node.name) || str(node.slug),
        level: str(node.level),
        depth,
        people: num(node.headcount) ?? num(node.members) ?? 0,
        members: num(node.members) ?? 0,
        pending: num(node.pending) ?? 0,
        leads: list(node.leads).map((lead) => str(lead.name) || str(lead.email) || str(lead.userId) || 'Someone'),
      },
      ...walk(node.children, depth + 1),
    ])

const waiting = (row: Obj): PendingPerson => ({ id: str(row.id), email: str(row.email), team: str(row.team), lead: str(row.role) === 'lead', home: bool(row.home), createdAt: str(row.createdAt) })
const usd = (row: Obj) => num(row.spentUsdDecimal) ?? num(row.spentUsd)

/** Undefined: the answer has a limit but no window that can be read. Null: no budget. */
function budgetOf(answer: unknown): TeamBudget | null | undefined {
  const b = obj(obj(answer).budget)
  const limitUsd = num(b.limitUsd)
  if (limitUsd === undefined) return null
  if ((b.period !== 'day' && b.period !== 'week' && b.period !== 'month') || !Date.parse(str(b.resetsAt))) return undefined
  return { limitUsd, spentUsd: num(b.spentUsd) ?? 0, reservedUsd: num(b.reservedUsd) ?? 0, period: b.period, resetsAt: str(b.resetsAt) }
}
/** How many budgets are read at once: each adds up what the team spent. */
const AT_ONCE = 4

export default defineRest<'teams'>({
  'teams.tree': async (_p, rest) => walk(obj(await rest.get('/v1/teams?tree=1')).tree, 0),
  'teams.get': async ({ slug }, rest) => {
    const team = obj(await rest.get(`/v1/teams/${seg(slug)}`))
    return {
      slug: str(team.slug) || slug,
      name: str(team.name) || slug,
      level: str(team.level),
      description: str(team.description),
      parent: str(team.parent),
      createdAt: str(team.createdAt),
      myRole: str(team.myRole),
      isDefault: bool(team.isDefault),
      members: list(team.memberList).map((one) => ({ userId: str(one.userId), email: str(one.email), name: str(one.name), lead: str(one.role) === 'lead', isDefault: bool(one.isDefault) })),
      pending: list(team.pendingList).map(waiting),
      path: list(team.path).map((step) => ({ slug: str(step.slug), name: str(step.name) || str(step.slug) })),
      children: list(team.children).map((child) => ({ slug: str(child.slug), name: str(child.name) || str(child.slug), level: str(child.level), members: num(child.members) ?? 0, pending: num(child.pending) ?? 0, childCount: num(child.childCount) ?? 0 })),
    }
  },
  'teams.create': async (body, rest) => void (await rest.post('/v1/teams', body)),
  'teams.update': async ({ slug, changes }, rest) => ({ slug: str(obj(await rest.patch(`/v1/teams/${seg(slug)}`, changes)).slug) || changes.slug || slug }),
  'teams.delete': async ({ slug, cascade }, rest) => void (await rest.delete(`/v1/teams/${seg(slug)}${cascade ? '?cascade=1' : ''}`)),
  'teams.addMember': async ({ slug, ...body }, rest) => {
    const answer = obj(await rest.post(`/v1/teams/${seg(slug)}/members`, body))
    const member = obj(answer.member)
    const pending = bool(answer.pending)
    return { pending, who: pending ? str(obj(answer.entry).email) || 'They' : str(member.email) || str(member.userId) || 'them', isDefault: bool(member.isDefault) }
  },
  'teams.removeMember': async ({ slug, userId }, rest) => void (await rest.delete(`/v1/teams/${seg(slug)}/members/${seg(userId)}`)),
  'teams.pending': async (_p, rest) => list(await rest.get('/v1/teams/pending'), 'pending').map(waiting),
  'teams.cancelPending': async (which, rest) => void (await rest.delete(`/v1/teams/pending${query(which)}`)),
  'teams.setDefault': async ({ slug }, rest) => void (await rest.put('/v1/people/me/default-team', { team: slug })),
  'teams.budgets': async (_p, rest) => {
    const all = list(await rest.get('/v1/teams'), 'teams').map((team) => ({ slug: str(team.slug), name: str(team.name) || str(team.slug) }))
    const read: { slug: string; name: string; budget?: TeamBudget | null }[] = []
    let refused: unknown
    let next = 0
    let canManage = false
    const reader = async () => {
      while (next < all.length) {
        const at = next++
        const team = all[at]!
        const budget = await rest.get(`/v1/teams/${seg(team.slug)}/budget`).then(
          (answer) => {
            canManage ||= bool(obj(answer).canManage)
            return budgetOf(answer)
          },
          (error: unknown) => void (refused = error),
        )
        read[at] = { ...team, budget }
      }
    }
    await Promise.all(Array.from({ length: AT_ONCE }, reader))
    if (refused && read.every((one) => one.budget === undefined)) throw refused
    return { canManage, teams: read.filter((one): one is TeamBudgets['teams'][number] => !!one.budget), unset: read.filter((one) => one.budget === null).map(({ slug, name }) => ({ slug, name })), failed: read.filter((one) => one.budget === undefined).map((one) => one.name) }
  },
  'teams.setBudget': async ({ slug, usd, period }, rest) => void (await rest.put(`/v1/teams/${seg(slug)}/budget`, { amountUsdDecimal: usd, period, mode: 'hard_stop' })),
  'teams.spend': async ({ slug }, rest) => {
    const answer = obj(await rest.get(`/v1/analytics/usage${query({ team: slug, groupBy: 'person' })}`))
    const totals = obj(answer.totals)
    return { spentUsd: usd(totals) ?? null, calls: num(totals.calls) ?? 0, people: Object.fromEntries(list(answer.groups).flatMap((group) => (usd(group) === undefined ? [] : [[str(group.key), usd(group)!]]))) }
  },
})
