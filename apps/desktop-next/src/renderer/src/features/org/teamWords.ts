// The team forms' rules (GPUI teams/model.rs).

import { namesOf } from '@/lib/names'
import { usd } from './format'

export const slugOf = (name: string) =>
  name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')

const label = (text: string, max: number) => text.length <= max && /^[a-z0-9][a-z0-9-]*$/.test(text)
export const badSlug = (slug: string) => (label(slug, 127) ? '' : 'Use lowercase letters, numbers and dashes for the short name, starting with a letter or number.')
export const badLevel = (level: string) => (!level || label(level, 32) ? '' : 'Use up to 32 lowercase letters, numbers and dashes for the kind.')

/** A team and every team under it, from the flat tree: none of them can be its parent. */
export function subtree(teams: readonly { slug: string; depth: number }[], slug: string): Set<string> {
  const from = teams.findIndex((t) => t.slug === slug)
  const found = new Set(from < 0 ? [] : [slug])
  for (let i = from + 1; from >= 0 && i < teams.length && teams[i]!.depth > teams[from]!.depth; i++) found.add(teams[i]!.slug)
  return found
}

const LONG = 40
const cut = (name: string) => (name.length > LONG ? `${name.slice(0, LONG - 1).trimEnd()}…` : name)

/** "Platform, Core (lead) · Default team: Platform". A team that is gone keeps its short name. Two teams with one name
 *  carry their short name too. Many teams show the first four, then how many more. */
export function pendingTeams(entries: readonly { team: string; lead: boolean; home: boolean }[], teams: readonly { slug: string; name: string }[]) {
  const names = new Map<string, number>()
  for (const team of teams) names.set(team.name, (names.get(team.name) ?? 0) + 1)
  const named = (slug: string) => {
    const team = teams.find((t) => t.slug === slug)
    if (!team) return cut(slug)
    const name = cut(team.name)
    return (names.get(team.name) ?? 0) > 1 ? `${name} (${team.slug})` : name
  }
  const list = namesOf(entries.map((e) => `${named(e.team)}${e.lead ? ' (lead)' : ''}`))
  const home = entries.find((e) => e.home)
  return [list, home && `Default team: ${named(home.team)}`].filter(Boolean).join(' · ')
}

export const addedText = (added: { pending: boolean; who: string; isDefault: boolean }, team: string) =>
  added.pending
    ? `${added.who} isn't in your organization yet: they join ${team} when they sign up with that email.`
    : `Added ${added.who} to ${team}${added.isDefault ? '; it is now their default team' : ''}.`

export const roleLabel = (lead: boolean) => (lead ? 'Lead' : 'Member')

export const defaultTeamLabel = (pending: boolean, isDefault: boolean, home: boolean) =>
  pending ? (home ? 'This team, when they join' : '–') : isDefault ? 'This team' : '–'

export const spendLabel = (spentUsd?: number) => (spentUsd === undefined ? '–' : usd(spentUsd))

export interface MemberFact {
  key: 'role' | 'spent' | 'default'
  label: string
  value: string
}

/** The Role, Spent and Default team columns, under the name when the table is narrow. Facts without a value are left out. */
export const memberFacts = (facts: { lead: boolean; pending: boolean; isDefault: boolean; home: boolean; spentUsd?: number }): MemberFact[] =>
  [
    { key: 'role' as const, label: 'Role', value: roleLabel(facts.lead) },
    { key: 'spent' as const, label: 'Spent, 30 days', value: spendLabel(facts.spentUsd) },
    { key: 'default' as const, label: 'Default team', value: defaultTeamLabel(facts.pending, facts.isDefault, facts.home) },
  ].filter((fact) => fact.value !== '–')
