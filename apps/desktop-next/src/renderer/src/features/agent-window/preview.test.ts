import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { chosenPalette } from '@/features/appearance'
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

  it('is checked as the window would wear it: over what was kept, not alone', () => {
    // Grey text that reads on Nexus's dark surfaces, then a background each passes alone, and not with the other.
    const greyText = { dark: { text: '#8b8b8b' } }
    const lighterMain = { dark: { main: '#282828' } }
    expect(check(greyText)).toEqual({ colours: greyText })
    expect(check(lighterMain)).toEqual({ colours: lighterMain })
    keep(idOf(propose(greyText, 'Softer text.')))
    expect(propose(lighterMain, 'Lighter.')).toEqual({ shown: false, refusals: [{ code: 'low_contrast', at: expect.stringContaining('text on main'), message: expect.any(String) }] })
    expect(showing()).toEqual(greyText)
    expect(read().pending).toBe(false)
  })

  it('is checked over the person’s own colours too', () => {
    chosenPalette.put('current', { version: 1, name: 'Grey', dark: { 'nx-fg': '#8b8b8b' } })
    expect(propose({ dark: { main: '#282828' } }, 'Lighter.')).toMatchObject({ shown: false, refusals: [{ code: 'low_contrast' }] })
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

describe('the kit’s theme rules for a catalog manifest', () => {
  it('pass a change of known tokens and readable colours, in lower-case hex', () => {
    expect(check(night)).toEqual({ colours: night })
    expect(check({ light: { primary: '#0047AB' } })).toEqual({ colours: { light: { primary: '#0047ab' } } })
  })

  it('refuse all of a change for one thing wrong, with the codes of the rules and words for the agent', () => {
    const code = (change: unknown) => {
      const checked = check(change)
      return 'refusals' in checked ? checked.refusals.map(({ code, message }) => (message ? code : 'no words')) : []
    }
    expect(code(null)).toEqual(['not_object'])
    expect(code({ colours: {} })).toEqual(['unknown_field'])
    expect(code({})).toEqual(['no_mode'])
    expect(code({ dark: {} })).toEqual(['empty_mode'])
    expect(code({ dark: { 'nx-bg': '#000000' } })).toEqual(['unknown_token'])
    expect(code({ dark: { main: 'black' } })).toEqual(['bad_colour'])
    expect(code({ light: { text: '#000000ff' } })).toEqual(['translucent_text'])
    expect(code({ light: { text: '#cccccc' } })).toEqual(['low_contrast'])
  })

  it('refuse a layout, which this app does not arrange from yet, and a broken one as the rules do', () => {
    expect(check({ dark: { main: '#101014' }, layout: { focus: { tool: 'browser' } } })).toEqual({ refusals: [{ code: 'unsupported', at: 'layout', message: expect.any(String) }] })
    expect(check({ dark: { main: '#101014' }, layout: { focus: { tool: 'nowhere' } } })).toMatchObject({ refusals: [{ at: expect.stringMatching(/^layout/) }] })
  })

  it('refuse a background, which the preview does not draw, and a broken one as the rules do', () => {
    const background = { kind: 'pixel-scene', scene: `sha256:${'a1'.repeat(32)}`, mask: `sha256:${'0f'.repeat(32)}`, size: [384, 216], horizon: 0.5, sky: ['#24193f', '#f8bd92'], clouds: 1, wind: 0.5 }
    expect(check({ dark: { main: '#101014' }, background })).toEqual({ refusals: [{ code: 'unsupported', at: 'background', message: expect.any(String) }] })
    expect(check({ dark: { main: '#101014' }, background: { ...background, wind: 2 } })).toMatchObject({ refusals: [{ code: 'bad_motion', at: 'background.wind' }] })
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
