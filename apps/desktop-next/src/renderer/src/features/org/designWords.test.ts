import { afterEach, describe, expect, it, vi } from 'vitest'
import { canDraw, themeName, themesOf } from './designWords'

const one = (selector: string) => ({ name: '--a', value: '1', selector, kind: 'other' as const })
afterEach(() => vi.unstubAllGlobals())

describe('a design system', () => {
  it('puts the usual theme first and names the others', () => {
    expect(themesOf([one('.dark'), one(':root'), one('.dark')])).toEqual([':root', '.dark'])
    expect([':root', '.dark', '[data-theme="light"]', "[data-theme='sea']"].map(themeName)).toEqual(['Default', 'Dark', 'Light', 'Sea'])
  })

  it('never draws a color that is a name of this app', () => {
    vi.stubGlobal('CSS', { supports: () => true })
    expect([canDraw('#fff'), canDraw('var(--primary)')]).toEqual([true, false])
  })
})
