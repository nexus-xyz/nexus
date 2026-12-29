import { describe, expect, it } from 'vitest'
import { findTeams, needsTeamSearch, opensToAll, orderedTeams, SEARCH_FROM, teamChoices, teamSummary, toggleTeam } from './connectorTeams'

const teams = [
  { slug: 'platform', name: 'Platform' },
  { slug: 'core', name: 'Core' },
]
const choices = teamChoices(teams, [])

describe('the team picker', () => {
  it('lists the teams by name, and a saved team that is gone under its id', () => {
    expect(teamChoices(teams, ['old-team', 'core'])).toEqual([
      { slug: 'core', name: 'Core', missing: false },
      { slug: 'platform', name: 'Platform', missing: false },
      { slug: 'old-team', name: 'old-team', missing: true },
    ])
  })
  it('searches names and ids, with every word', () => {
    expect(findTeams(choices, 'pla').map((one) => one.name)).toEqual(['Platform'])
    expect(findTeams(choices, 'core plat')).toEqual([])
    expect(findTeams(teamChoices(teams, ['old-team']), 'old').map((one) => one.slug)).toEqual(['old-team'])
    expect(findTeams(choices, '  ')).toEqual(choices)
  })
  it('adds and removes slugs, sorted and once each', () => {
    expect(toggleTeam([], 'platform')).toEqual(['platform'])
    expect(toggleTeam(['platform'], 'core')).toEqual(['core', 'platform'])
    expect(toggleTeam(['platform', 'core'], 'platform')).toEqual(['core'])
    expect(orderedTeams(['b', 'a', 'b'])).toEqual(['a', 'b'])
  })
  it('says All teams when none are chosen, and shows a gone team by id', () => {
    expect(teamSummary([], teams)).toBe('All teams')
    expect(teamSummary(['platform', 'core'], teams)).toBe('Core, Platform')
    expect(teamSummary(['core', 'old-team'], teams)).toBe('Core, old-team')
  })
  it('knows when taking the last team away opens it to everyone', () => {
    expect(opensToAll(['core'], 'available', [])).toBe(true)
    expect(opensToAll(['core', 'platform'], 'available', ['core'])).toBe(false)
    expect(opensToAll([], 'enabled_for_all', [])).toBe(false)
    expect(opensToAll(['core'], 'disabled', [])).toBe(false)
  })
  it('offers a search when there are many teams', () => {
    expect(needsTeamSearch(SEARCH_FROM - 1)).toBe(false)
    expect(needsTeamSearch(SEARCH_FROM)).toBe(true)
  })
})
