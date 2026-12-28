import { describe, expect, it } from 'vitest'
import { charsIn, customColumn } from './settings'

describe('a custom conversation width', () => {
  it('takes its share of the room, up to its most characters', () => {
    expect(customColumn(1600, 80, 140)).toBe(1078)
    expect(charsIn(customColumn(1600, 80, 140))).toBe(140)
    expect(customColumn(1600, 50, 140)).toBe(752)
  })
  it('never goes under 88 characters, nor over the room', () => {
    expect(customColumn(1000, 50, 140)).toBe(678)
    expect(customColumn(500, 100, 140)).toBe(452)
  })
})
