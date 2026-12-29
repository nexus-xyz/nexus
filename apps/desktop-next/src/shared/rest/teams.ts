import { defineLater } from './api'

// The organization's teams (nexus-client org_teams.rs; the answers as GPUI's teams/model.rs reads them).

export interface Team {
  id: string
  slug: string
  name: string
  level: string
  depth: number
  /** Everyone in the team and the teams under it, once each, pending included. */
  people: number
  /** Joined people and waiting invitations of the team itself, without the teams under it. */
  members: number
  pending: number
  leads: string[]
}
export interface TeamMember {
  userId: string
  email: string
  name: string
  lead: boolean
  isDefault: boolean
}
export interface PendingPerson {
  id: string
  email: string
  team: string
  lead: boolean
  home: boolean
  createdAt: string
}
export interface TeamDetail {
  slug: string
  name: string
  level: string
  description: string
  parent: string
  createdAt: string
  /** Empty when the person is not in it. */
  myRole: string
  isDefault: boolean
  members: TeamMember[]
  pending: PendingPerson[]
  path: { slug: string; name: string }[]
  children: { slug: string; name: string; level: string; members: number; pending: number; childCount: number }[]
}
/** What a team may spend in a day, a week or a month. */
export interface TeamBudget {
  limitUsd: number
  spentUsd: number
  /** Held for calls in progress. */
  reservedUsd: number
  period: 'day' | 'week' | 'month'
  resetsAt: string
}
export interface TeamBudgets {
  teams: { slug: string; name: string; budget: TeamBudget }[]
  /** Whether this person may set and change them, as the server says it. */
  canManage: boolean
  /** The teams with none. */
  unset: { slug: string; name: string }[]
  /** Names of the teams whose budget couldn't be read. */
  failed: string[]
}
export interface Added {
  pending: boolean
  who: string
  isDefault: boolean
}
export interface TeamChanges {
  name?: string
  slug?: string
  description?: string | null
  level?: string | null
  parent?: string | null
}

declare module './api' {
  interface RestApi {
    'teams.tree': { params: void; result: Team[] }
    'teams.get': { params: { slug: string }; result: TeamDetail }
    'teams.create': { params: { slug: string; name: string; description?: string; parent?: string; level?: string }; result: void }
    /** Only what changed; null empties a field. Answers the slug, which may be new. */
    'teams.update': { params: { slug: string; changes: TeamChanges }; result: { slug: string } }
    'teams.delete': { params: { slug: string; cascade: boolean }; result: void }
    'teams.addMember': { params: { slug: string; userId?: string; email?: string; role: 'member' | 'lead'; home?: boolean }; result: Added }
    'teams.removeMember': { params: { slug: string; userId: string }; result: void }
    /** People added to teams before they joined. */
    'teams.pending': { params: void; result: PendingPerson[] }
    'teams.cancelPending': { params: { id?: string; email?: string }; result: void }
    'teams.setDefault': { params: { slug: string }; result: void }
    /** Every team, with its budget or without one. */
    'teams.budgets': { params: void; result: TeamBudgets }
    /** A team's calls stop at this amount. `usd` is a decimal dollar string. */
    'teams.setBudget': { params: { slug: string; usd: string; period: TeamBudget['period'] }; result: void }
    'teams.spend': { params: { slug: string }; result: { spentUsd: number | null; calls: number; people: Record<string, number> } }
  }
}

export default defineLater<'teams'>(
  { 'teams.tree': true, 'teams.get': true, 'teams.create': true, 'teams.update': true, 'teams.delete': true, 'teams.addMember': true, 'teams.removeMember': true, 'teams.pending': true, 'teams.cancelPending': true, 'teams.setDefault': true, 'teams.budgets': true, 'teams.setBudget': true, 'teams.spend': true },
  // Only the pages of an organization need these.
  async () => (await import('./teams/calls')).default,
)
