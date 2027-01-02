import { describe, expect, it } from 'vitest'
import { readDraft } from '../drafts'
import { type Route, useNavigation } from '../navigation'
import { addComment, commentsOf, promptText, rangeLabel, removeComments } from './comments'
import { useBotPlace } from './place'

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

  it("goes into a bot's message box as text while its page looks into the session", () => {
    useNavigation.setState({ route: { name: 'bot', params: { bot: 'b1' } } as Route })
    useBotPlace.setState({ bot: 'b1', session: 'b-session' })
    addComment('b-session', 'a.ts', [{ sign: '+', text: 'x', new: 2 }], 'Why?')
    expect(commentsOf('b-session')).toEqual([])
    expect(readDraft('bot:b1')).toBe('In `a.ts`, line 2:\n\n```diff\n+x\n```\n\nWhy?')
  })
})
