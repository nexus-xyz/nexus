import { describe, expect, it } from 'vitest'
import { sentWith } from './choices'

const offered = { teams: [{ slug: 'core', name: 'Core' }], defaultTeam: 'core', webSearch: true, settings: true }

describe('what a new session sends', () => {
  it('takes the default team and searches the web where the organization offers it', () => {
    expect(sentWith({}, offered)).toEqual({ team: 'core', webSearch: true })
  })
  it('never searches when the organization does not offer it, or the person turned it off', () => {
    expect(sentWith({ webSearch: true }, { ...offered, webSearch: false }).webSearch).toBe(false)
    expect(sentWith({ webSearch: false }, offered).webSearch).toBe(false)
  })
  it('sends neither to a server that does not take them', () => {
    expect(sentWith({ team: 'core' }, { ...offered, settings: false })).toEqual({})
  })
})
