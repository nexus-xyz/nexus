import { describe, expect, it } from 'vitest'
import { anyOf, patternOf } from './find'

const count = (text: string, query: string, options = {}) => [...text.matchAll(patternOf(query, options)!)].length

describe('what find looks for', () => {
  it('takes the words as typed, in either case', () => {
    expect(count('A.b a.B aXb', 'a.b')).toBe(2)
  })
  it('matches case, a whole word, or an expression when asked', () => {
    expect(count('Test test tests', 'test', { cased: true })).toBe(2)
    expect(count('test tests contest', 'test', { word: true })).toBe(1)
    expect(count('ação açaí', 'aç\\p{L}+', { regex: true })).toBe(2)
  })
  it('finds nothing with an expression that is not one yet', () => {
    expect(patternOf('(', { regex: true })).toBeUndefined()
  })
  it('marks any word of a search over all sessions, as typed', () => {
    expect([...'The a.b price, not aXb'.matchAll(anyOf(' a.b  PRICE ')!)].map(([one]) => one)).toEqual(['a.b', 'price'])
    expect(anyOf('  ')).toBeUndefined()
  })
})
