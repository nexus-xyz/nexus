import type { Team } from '@shared/rest/teams'

/** A team in the picker: the organization's own, or a saved id that is no longer in the list. */
export interface TeamChoice {
  slug: string
  name: string
  missing: boolean
}

/** A search stands over the list from this many choices. */
export const SEARCH_FROM = 6

/** Chosen slugs, once each, in one order. */
export const orderedTeams = (slugs: readonly string[]): string[] => [...new Set(slugs)].sort()

/** The organization's teams by name, then saved teams that are not in the list by id. */
export function teamChoices(teams: readonly Pick<Team, 'slug' | 'name'>[], saved: readonly string[]): TeamChoice[] {
  const known = new Set(teams.map(({ slug }) => slug))
  const byName = (a: TeamChoice, b: TeamChoice) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }) || a.slug.localeCompare(b.slug)
  const present = teams.map(({ slug, name }): TeamChoice => ({ slug, name: name || slug, missing: false })).sort(byName)
  const gone = orderedTeams(saved)
    .filter((slug) => !known.has(slug))
    .map((slug): TeamChoice => ({ slug, name: slug, missing: true }))
  return [...present, ...gone]
}

/** The choices whose name or id holds every word typed. */
export function findTeams(all: readonly TeamChoice[], search: string): TeamChoice[] {
  const words = search.trim().toLowerCase().split(/\s+/).filter(Boolean)
  if (!words.length) return [...all]
  return all.filter((one) => words.every((word) => `${one.name} ${one.slug}`.toLowerCase().includes(word)))
}

export const needsTeamSearch = (count: number): boolean => count >= SEARCH_FROM

/** The slugs to save, with one more or one fewer. */
export const toggleTeam = (saved: readonly string[], slug: string): string[] => orderedTeams(saved.includes(slug) ? saved.filter((one) => one !== slug) : [...saved, slug])

/** "All teams", or the chosen names. A team that is gone is shown by its id. */
export function teamSummary(saved: readonly string[], teams: readonly Pick<Team, 'slug' | 'name'>[]): string {
  if (!saved.length) return 'All teams'
  const names = new Map(teams.map(({ slug, name }) => [slug, name || slug]))
  return orderedTeams(saved)
    .map((slug) => names.get(slug) ?? slug)
    .join(', ')
}

/** No team chosen is every team. So taking the last one away gives more people access, and the question says so. */
export const opensToAll = (before: readonly string[], availability: string, after: readonly string[]): boolean => availability !== 'disabled' && before.length > 0 && !after.length
