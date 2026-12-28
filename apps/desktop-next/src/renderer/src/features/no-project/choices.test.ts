import { describe, expect, it } from 'vitest'
import { sentWith } from './choices'

const offered = { defaultTeam: 'core', webSearch: true, settings: true }

describe('what a new session sends', () => {
  it('takes the default team, and the model may search the web where the organization has it', () => {
    expect(sentWith(offered)).toEqual({ team: 'core', webSearch: true })
    expect(sentWith({ ...offered, webSearch: false }).webSearch).toBe(false)
    expect(sentWith({ webSearch: true, settings: true })).toEqual({ webSearch: true })
  })
  it('sends neither to a server that does not take them', () => {
    expect(sentWith({ ...offered, settings: false })).toEqual({})
  })
})
