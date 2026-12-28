// The team forms' rules (GPUI teams/model.rs).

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
