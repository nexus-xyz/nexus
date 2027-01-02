import { describe, expect, it } from 'vitest'
import { sectionGroups, sectionOf } from './sections'

describe('project sections', () => {
  it('groups the list, and leaves This computer out without a background service', () => {
    expect(sectionGroups(true).map(({ name }) => name)).toEqual(['Project', 'Cloud machines', 'Agents', 'Local'])
    expect(sectionGroups(false).flatMap(({ sections }) => sections.map(({ id }) => id))).not.toContain('here')
  })

  it('opens the first page for an unknown or hidden tab', () => {
    expect(sectionOf('secrets', false).id).toBe('secrets')
    expect(sectionOf('nothing', true).id).toBe('general')
    expect(sectionOf('here', false).id).toBe('general')
    expect(sectionOf(undefined, true).label).toBe('Overview')
  })
})
