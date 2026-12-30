import { describe, expect, it } from 'vitest'
import { scrollForTab, tabsFit } from './tabScroll'

describe('the scrolled place of the open tab', () => {
  it('leaves a row that fits where it is', () => {
    expect(scrollForTab({ left: 455, width: 61, view: 518, max: 0 })).toBe(0)
  })
  it('keeps the first tab at the start', () => {
    expect(scrollForTab({ left: 2, width: 63, view: 430, max: 88 })).toBe(0)
  })
  it('brings the last tab to the end', () => {
    expect(scrollForTab({ left: 455, width: 61, view: 430, max: 88 })).toBe(88)
  })
  it('centers a tab in the middle', () => {
    expect(scrollForTab({ left: 230, width: 60, view: 430, max: 300 })).toBe(45)
  })
  it('does nothing before the row has a width', () => {
    expect(scrollForTab({ left: 2, width: 63, view: 0, max: 88 })).toBe(0)
  })
})

describe('whether all tabs fit', () => {
  it('fits the same width, with a whole pixel of slack', () => {
    expect(tabsFit(518, 518)).toBe(true)
    expect(tabsFit(519, 518)).toBe(true)
    expect(tabsFit(520, 518)).toBe(false)
  })
  it('has nothing to fade before the row has a width', () => {
    expect(tabsFit(518, 0)).toBe(true)
  })
})
