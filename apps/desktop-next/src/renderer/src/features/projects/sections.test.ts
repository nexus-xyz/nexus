import { describe, expect, it } from 'vitest'
import { sectionGroups, sectionOf } from './sections'

describe('project sections', () => {
  it('groups the list, and leaves This computer out without a background service', () => {
    expect(sectionGroups(true).map(({ name }) => name)).toEqual(['Project', 'Cloud machines', 'Agents', 'Local'])
    const shown = sectionGroups(false).flatMap(({ sections }) => sections.map(({ id }) => id))
    expect(shown).not.toContain('here')
    expect(shown).not.toContain('trust')
    expect(sectionGroups(true).find(({ name }) => name === 'Agents')?.sections.map(({ label }) => label)).toEqual(['Instructions', 'Memory', 'Trust'])
  })

  it('opens the first page for an unknown or hidden tab', () => {
    expect(sectionOf('secrets', false).id).toBe('secrets')
    expect(sectionOf('nothing', true).id).toBe('general')
    expect(sectionOf('here', false).id).toBe('general')
    expect(sectionOf(undefined, true).label).toBe('Overview')
  })
})
