import { describe, expect, it } from 'vitest'
import { addComment, commentsOf, commentText, promptText, rangeLabel, removeComments } from './comments'

describe('diff comments', () => {
  it('names lines by the new file, or the old when only removed ones are picked', () => {
    expect(rangeLabel([{ sign: ' ', text: 'a', old: 1, new: 3 }, { sign: '+', text: 'b', new: 4 }])).toBe('lines 3-4')
    expect(rangeLabel([{ sign: '-', text: 'a', old: 7 }])).toBe('removed line 7')
  })

  it('goes ahead of the typed text, in a fence the quote cannot close', () => {
    addComment('s', 'a.ts', [{ sign: '+', text: '```', new: 1 }], ' Why? ')
    expect(promptText(commentsOf('s'), 'Thanks')).toBe('In `a.ts`, line 1:\n\n````diff\n+```\n````\n\nWhy?\n\nThanks')
    removeComments('s', commentsOf('s').map(({ id }) => id))
    expect(commentsOf('s')).toEqual([])
    expect(promptText([], ' x ')).toBe(' x ')
  })

  it('is the same words in a box with no chips, and nothing when empty', () => {
    const lines = [{ sign: '+' as const, text: 'x', new: 2 }]
    addComment('t', 'a.ts', lines, 'Why?')
    expect(commentText('a.ts', lines, ' Why? ')).toBe(promptText(commentsOf('t'), ''))
    expect(commentText('a.ts', lines, '  ')).toBe('')
  })
})
