import { describe, expect, it } from 'vitest'
import { compose, Dictated } from './words'

it('puts words at the caret, with a space only where one is needed', () => {
  expect(compose('', 'Fix it.', '')).toEqual({ text: 'Fix it.', caret: 7 })
  expect(compose('Please', 'fix it', 'now')).toEqual({ text: 'Please fix it now', caret: 13 })
  expect(compose('Please ', 'fix it', '\nnow')).toEqual({ text: 'Please fix it\nnow', caret: 13 })
  expect(compose('a', '', 'b')).toEqual({ text: 'ab', caret: 1 })
})

describe('a dictation', () => {
  it('shows the words as they come, and keeps each turn that ended', () => {
    const one = new Dictated('Hi. Bye.', 4)
    expect(one.heard('fix the', false, 'Hi. Bye.', 4)?.text).toBe('Hi. fix the Bye.')
    expect(one.heard('Fix the test.', true, 'Hi. fix the Bye.', 11)?.text).toBe('Hi. Fix the test. Bye.')
    expect(one.heard('then', false, 'Hi. Fix the test. Bye.', 17)).toEqual({ text: 'Hi. Fix the test. then Bye.', caret: 22 })
    // The same words again change nothing.
    expect(one.heard('then', false, 'Hi. Fix the test. then Bye.', 22)).toBeUndefined()
  })

  it('goes on around what the person types meanwhile', () => {
    const one = new Dictated('', 0)
    one.heard('fix the', false, '', 0)
    expect(one.heard('fix the test', false, 'Now: fix the', 5)?.text).toBe('Now: fix the test')
    expect(one.heard('Fix the test.', true, 'Now: fix the test please', 24)?.text).toBe('Now: Fix the test. please')
  })

  it('leaves words that the person changed, and goes on at the caret with the next turn', () => {
    const one = new Dictated('', 0)
    one.heard('fix the test', false, '', 0)
    expect(one.heard('fix the test now', false, 'fix a test', 10)).toBeUndefined()
    expect(one.heard('Fix the test now.', true, 'fix a test', 10)).toBeUndefined()
    expect(one.heard('And run it.', true, 'fix a test', 10)?.text).toBe('fix a test And run it.')
  })

  it('adds late words after a stop only to a text that nobody touched', () => {
    const one = new Dictated('', 0)
    one.heard('fix', false, '', 0)
    expect(one.heard('Fix it.', true, 'fix', 3, true)?.text).toBe('Fix it.')
    expect(one.heard('More.', true, 'Fix it. I', 9, true)).toBeUndefined()
  })
})
