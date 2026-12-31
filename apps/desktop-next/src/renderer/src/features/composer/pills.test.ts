import { describe, expect, it } from 'vitest'
import { kept, pillFor, pillsOf, rawBetween, rawOf, restored, snapped, stepped, takenAt } from './pills'

const RAW = 'Do it as in [Add a dark theme](session:cs_dark), see @src/auth/login.ts.'
const { shown, pills } = pillsOf(RAW)

describe('the pills of the message box', () => {
  it('shows names, and gives the message back', () => {
    expect(shown).toBe('Do it as in @Add a dark theme, see @login.ts.')
    expect(pills.map(({ at, shown: words }) => [at, words])).toEqual([
      [12, '@Add a dark theme'],
      [35, '@login.ts'],
    ])
    expect(rawOf(shown, pills)).toBe(RAW)
  })

  it('moves with an edit before it, and turns to text when the edit is inside it', () => {
    const before = `Now ${shown}`
    const moved = kept(shown, before, pills)
    expect(rawOf(before, moved)).toBe(`Now ${RAW}`)
    const inside = shown.replace('dark theme', 'darker theme')
    expect(rawOf(inside, kept(shown, inside, pills))).toBe('Do it as in @Add a darker theme, see @src/auth/login.ts.')
  })

  it('comes back when undo brings its words back', () => {
    const cut = shown.replace('@login.ts', '')
    const gone = pills.filter((pill) => !kept(shown, cut, pills).includes(pill))
    expect(restored(shown, gone)).toEqual([pills[1]])
    expect(restored(cut, gone)).toEqual([])
  })

  it('lets the caret step over a pill, and snaps a caret or a selection that cuts into one', () => {
    expect(stepped(pills, 12, true)).toBe(29)
    expect(stepped(pills, 29, false)).toBe(12)
    expect(stepped(pills, 5, true)).toBe(6)
    expect(snapped(pills, 14, 14)).toEqual([12, 12])
    expect(snapped(pills, 27, 27)).toEqual([29, 29])
    expect(snapped(pills, 3, 15)).toEqual([3, 29])
    // Shift+Left from the end of a selection that holds the pill lets go of it.
    expect(snapped(pills, 3, 28, [3, 29])).toEqual([3, 12])
  })

  it('takes a pill whole with one Backspace at its end, or Delete at its start', () => {
    expect(takenAt(pills, 29, true)).toBe(pills[0])
    expect(takenAt(pills, 12, false)).toBe(pills[0])
    expect(takenAt(pills, 12, true)).toBeUndefined()
  })

  it('copies pills as the message says them', () => {
    expect(rawBetween(shown, pills, 6, 30)).toBe('as in [Add a dark theme](session:cs_dark),')
    expect(rawBetween(shown, pills, 0, 5)).toBe('Do it')
  })

  it('makes a pill of a picked mention, and none of other words', () => {
    expect(pillFor('[Fix it](session:cs_1)', 4)).toMatchObject({ at: 4, shown: '@Fix it' })
    expect(pillFor('@src/', 0)).toMatchObject({ shown: '@src/' })
    expect(pillFor('/compact', 0)).toBeUndefined()
  })
})
