import type { Availability, ChatPolicy, ChatWrite } from './connections'
import { bool, list, obj, str } from './read'

// Who may use a connector, and what Nexus may change with it, as they are read before a save. The page may show an odd
// answer, but nothing is saved over one (GPUI: connectors/access_review.rs and policy.rs).

const LEVELS = ['disabled', 'available', 'enabled_for_all']
const unsure = () => new Error('The access list came back incomplete. Refresh before you change it.')

/** One rule. A list of teams that cannot be read is refused: without teams, everyone could use the connector. */
export function ruleOf(raw: unknown): Availability {
  const r = obj(raw)
  const teams = r.teams === null ? [] : r.teams
  if (!str(r.name) || !LEVELS.includes(str(r.availability)) || !Array.isArray(teams) || !teams.every((team) => typeof team === 'string' && team && team.trim() === team)) throw unsure()
  return { name: str(r.name), availability: str(r.availability), teams: [...new Set(teams as string[])].sort(), byDefault: bool(r.default), offered: r.offered !== false, version: str(r.version) || undefined }
}

export function rulesOf(answer: unknown): Availability[] {
  const all = obj(answer).connectors
  if (!Array.isArray(all)) throw unsure()
  const rules = all.map(ruleOf)
  if (new Set(rules.map((r) => r.name)).size !== rules.length) throw unsure()
  return rules
}

export const sameRule = (a: Availability, b: Availability) => a.name === b.name && a.availability === b.availability && a.teams.join() === b.teams.join() && a.version === b.version

/** The teams that were typed, by short name. Null: something there is no short name. Nothing typed is every team, so a
 *  lone comma may not pass for that. */
export function teamsOf(text: string): string[] | null {
  const teams = [...new Set(text.split(/[,\s]+/).filter(Boolean))].sort()
  if (!teams.length) return text.trim() ? null : []
  return teams.every((team) => /^[a-z0-9-]+$/.test(team)) ? teams : null
}

const pair = (w: ChatWrite) => JSON.stringify([w.connector, w.operation])
const clean = (value: unknown) => {
  const name = str(value)
  return !!name && name.trim() === name && !/\p{Cc}/u.test(name)
}

/** What Nexus may change in sessions. All of it goes back with a save, so one line that cannot be read stops it. */
export function chatPolicyOf(answer: unknown): ChatPolicy {
  const a = obj(answer)
  const writes = list(a.operations).map((o) => ({ connector: str(o.connector), operation: str(o.operation) }))
  if (typeof a.enabled !== 'boolean' || !Array.isArray(a.operations) || writes.length !== a.operations.length || !writes.every((w) => clean(w.connector) && clean(w.operation)) || new Set(writes.map(pair)).size !== writes.length)
    throw new Error('The write permissions came back incomplete. Refresh before you change it.')
  return { enabled: a.enabled, writes }
}

export const samePolicy = (a: ChatPolicy, b: ChatPolicy) => a.enabled === b.enabled && a.writes.map(pair).sort().join() === b.writes.map(pair).sort().join()
