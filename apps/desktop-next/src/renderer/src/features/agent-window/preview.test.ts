import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { chosenPalette } from '@/features/appearance'
import { contrast } from '@/lib/themeRules'
import { PreviewCard, secondsLeft } from './InterfacePreview'
import { check, discard, forget, keep, propose, read, showing, undo, WAIT_MS } from './preview'
import { useShown } from './shown'

const night = { dark: { main: '#101014', text: '#e6e6e6' } }
const idOf = (answer: ReturnType<typeof propose>) => answer.change_id!

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  forget()
  chosenPalette.put('current', undefined)
  vi.useRealTimers()
})

describe('a proposed interface', () => {
  it('shows at once, and goes back by itself after 30 seconds', () => {
    const id = idOf(propose(night, 'Calmer at night.'))
    expect(showing()).toEqual(night)
    expect(useShown.getState().shown).toEqual({ id, why: 'Calmer at night.', until: Date.now() + WAIT_MS })
    vi.advanceTimersByTime(WAIT_MS - 1)
    expect(showing()).toEqual(night)
    vi.advanceTimersByTime(1)
    expect(showing()).toBeUndefined()
    expect(useShown.getState().shown).toBeNull()
    expect(read()).toEqual({ worn: null, pending: false })
  })

  it('stays when the person keeps it, also after the 30 seconds', () => {
    const id = idOf(propose(night, 'Calmer.'))
    expect(keep(id)).toBe(true)
    expect(useShown.getState().shown).toBeNull()
    vi.advanceTimersByTime(WAIT_MS * 2)
    expect(showing()).toEqual(night)
    expect(read()).toEqual({ worn: night, pending: false })
    expect(keep(id)).toBe(false)
  })

  it('goes back at once when the person discards it, and its timer then changes nothing', () => {
    const first = idOf(propose(night, 'Calmer.'))
    keep(first)
    const id = idOf(propose({ light: { primary: '#0047ab' } }, 'Bluer.'))
    expect(showing()).toEqual({ ...night, light: { primary: '#0047ab' } })
    expect(discard(id)).toBe(true)
    expect(showing()).toEqual(night)
    vi.advanceTimersByTime(WAIT_MS)
    expect(showing()).toEqual(night)
    expect(discard(id)).toBe(false)
  })

  it('takes the place of one that waits: that one goes back, and only the new one counts down', () => {
    const old = idOf(propose(night, 'Calmer.'))
    vi.advanceTimersByTime(20_000)
    const id = idOf(propose({ light: { primary: '#0047ab' } }, 'Bluer.'))
    expect(showing()).toEqual({ light: { primary: '#0047ab' } })
    expect(keep(old)).toBe(false)
    vi.advanceTimersByTime(20_000)
    expect(useShown.getState().shown?.id).toBe(id)
    vi.advanceTimersByTime(10_000)
    expect(showing()).toBeUndefined()
  })

  it('is taken back by the agent’s undo only while the window wears it', () => {
    const waiting = idOf(propose(night, 'Calmer.'))
    expect(undo(waiting)).toBe(true)
    expect(read().pending).toBe(false)
    const first = idOf(propose(night, 'Calmer.'))
    keep(first)
    const second = idOf(propose({ light: { primary: '#0047ab' } }, 'Bluer.'))
    keep(second)
    expect(undo(first)).toBe(false)
    expect(undo(second)).toBe(true)
    expect(showing()).toEqual(night)
    expect(undo(first)).toBe(true)
    expect(showing()).toBeUndefined()
    expect(undo(first)).toBe(false)
  })

  it('gives way when the person chooses other colours themselves', () => {
    keep(idOf(propose(night, 'Calmer.')))
    propose({ light: { primary: '#0047ab' } }, 'Bluer.')
    chosenPalette.put('current', { version: 1, name: 'Sea', dark: { 'nx-bg': '#002b36' } })
    expect(showing()).toBeUndefined()
    expect(useShown.getState().shown).toBeNull()
    expect(read()).toEqual({ worn: { dark: { main: '#002b36' } }, pending: false })
  })
})

describe('the theme rules', () => {
  it('pass a change of known tokens and readable colours', () => {
    expect(check(night)).toEqual([])
    expect(check({ light: { hover: '#00000014' } })).toEqual([])
  })

  it('refuse all of a change for one thing wrong, with the codes of the rules', () => {
    const codes = (change: unknown) => check(change).map(({ code, at }) => [code, at])
    expect(codes(null)).toEqual([['not_object', '']])
    expect(codes({ colours: {} })).toEqual([['unknown_field', 'colours']])
    expect(codes({})).toEqual([['no_mode', '']])
    expect(codes({ dark: {} })).toEqual([['empty_mode', 'dark']])
    expect(codes({ dark: 'black' })).toEqual([['not_object', 'dark']])
    expect(codes({ dark: { 'nx-bg': '#000000', main: 'black', text: '#fff' } })).toEqual([['unknown_token', 'dark.nx-bg'], ['bad_colour', 'dark.main'], ['bad_colour', 'dark.text']])
    expect(codes({ light: { text: '#000000ff' } })).toEqual([['translucent_text', 'light.text']])
    expect(codes({ light: { text: '#cccccc' } })[0]).toEqual(['low_contrast', expect.stringMatching(/^light\.text on main \(1\.\d\d:1\)$/)])
    expect(codes({ dark: { main: '#101014' }, layout: { focus: { tool: 'browser' } } })).toEqual([['unsupported', 'layout']])
    for (const one of check({ dark: {} })) expect(one.message).toBeTruthy()
  })

  it('measure contrast as WCAG does', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21)
    expect(contrast('#777777', '#ffffff')).toBeCloseTo(4.48, 2)
  })
})

describe('the card', () => {
  it('says what the agent wants, how long it waits, and offers Keep and Discard', () => {
    const html = renderToStaticMarkup(createElement(PreviewCard, { why: 'Calmer at night.', seconds: 30, onKeep() {}, onDiscard() {} }))
    expect(html).toContain('aria-label="Interface preview"')
    expect(html).toContain('Calmer at night.')
    expect(html).toContain('Goes back in 30 s')
    expect(html.indexOf('Discard')).toBeLessThan(html.indexOf('Keep'))
  })

  it('counts whole seconds down to nought', () => {
    expect(secondsLeft(30_000, 0)).toBe(30)
    expect(secondsLeft(30_000, 100)).toBe(30)
    expect(secondsLeft(30_000, 29_001)).toBe(1)
    expect(secondsLeft(30_000, 31_000)).toBe(0)
  })
})
