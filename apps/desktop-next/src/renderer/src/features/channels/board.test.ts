import { describe, expect, it } from 'vitest'
import { boardUrl } from '@shared/rest/board'
import { readMessage } from '@shared/rest/board/calls'
import { parseFrame } from '@shared/rest/board/frame'
import { mentionAt, readable, roomName } from './text'
import { byPriority, heard, markRead, muteKey, ringing } from './unread'

const event = (cursor: string, channel: string, by: string, type = 'message.posted') => ({ cursor, type, message: readMessage({ id: cursor, channel, by: { actor: by }, text: 'Hi' }) })

describe('channels', () => {
  it('marks only a new message of someone else, away from the screen, and keeps its place', () => {
    const marks = heard({ paths: [] }, [event('1', 'help', 'me'), event('2', 'help', 'ada', 'reaction.added'), event('3', 'help', 'ada')], 'me', 'help')
    expect(marks).toEqual({ cursor: '3', paths: [] })
    expect(heard(marks, [event('4', 'help', 'ada')], 'me', 'general')).toEqual({ cursor: '4', paths: ['help'] })
  })

  it('shows a mention as a handle, never inside code and never as markup', () => {
    const handle = (actor: string) => ({ 'nexus:user:1': 'ana', 'nexus:user:2': '<img>' })[actor]
    expect(readable('Hi @[nexus:user:1], @[nexus:user:2] `@[nexus:user:1]`', handle)).toBe('Hi @ana, @member `@[nexus:user:1]`')
  })

  it('names a direct message by the others, and finds the mention being typed', () => {
    const people = [{ actor: 'nexus:user:a', name: 'Ana', handle: 'ana' }]
    expect(roomName({ path: 'dm/x', members: ['a', 'me'] }, 'nexus:user:me', people)).toBe('Ana')
    expect(mentionAt('hey @an', 7)).toEqual({ from: 4, typed: 'an' })
    expect(mentionAt('a@an', 4)).toBeUndefined()
  })

  it('sends the token only to the organization’s own board', () => {
    expect(boardUrl('https://api.example.com', 'o1', 'https://board.example.com/w/o1')).toBe('https://board.example.com/w/o1')
    for (const bad of ['http://board.example.com/w/o1', 'https://board.example.com/w/o2', 'https://a@board.example.com/w/o1', 'https://board.example.com/w/o1?x=1']) {
      expect(boardUrl('https://api.example.com', 'o1', bad)).toBeUndefined()
    }
    expect(boardUrl('https://api.example.com', 'o1', undefined)).toBeUndefined()
    expect(boardUrl('http://127.0.0.1:1/w/channels@a', 'o1', undefined)).toBe('http://127.0.0.1:1/w/channels@a/board')
  })

  it('reads one frame of the event stream', () => {
    expect(parseFrame(': ping\nid: c2\nevent: board\ndata: {"a":\ndata: 1}')).toEqual({ id: 'c2', event: 'board', data: '{"a":\n1}' })
  })
})

it('rings for a direct message and for a mention, once it is new, and never for one’s own', async () => {
  const now = Date.parse('2026-12-24T12:00:00Z')
  const posted = (id: string, channel: string, by: string, text: string, ago = 0) => ({ cursor: id, type: 'message.posted', message: readMessage({ id, channel, by: { actor: by }, text, createdAt: new Date(now - ago).toISOString() }) })
  const events = [posted('1', 'dm/x', 'ada', 'Hi'), posted('2', 'help', 'ada', 'Hi all'), posted('3', 'help', 'ada', 'Hi @[me]'), posted('4', 'dm/x', 'me', 'Yo'), posted('5', 'dm/x', 'ada', 'Old', 600_000)]
  expect(ringing(events, 'me', now).map(({ id }) => id)).toEqual(['1', '3'])
  expect(heard({ paths: [] }, events.slice(1, 3), 'me', undefined).mentions).toEqual(['help'])
})

it('a thread mute lets a direct mention through, but a channel mute takes precedence', () => {
  const reply = event('r1', 'general', 'ana')
  reply.message.re = 'root'
  reply.message.createdAt = new Date().toISOString()
  const one = { [muteKey('general', 'root')]: true } as const
  const all = { ...one, [muteKey('general')]: true } as const
  expect(heard({ paths: [] }, [reply], 'me', undefined, one).paths).toEqual([])
  reply.message.text = 'Hi @[me]'
  expect(heard({ paths: [] }, [reply], 'me', undefined, one).mentions).toEqual(['general'])
  expect(ringing([reply], 'me', Date.now(), one)).toEqual([reply.message])
  expect(heard({ paths: [] }, [reply], 'me', undefined, all).paths).toEqual([])
  expect(ringing([reply], 'me', Date.now(), all)).toEqual([])
})
it('prioritizes mentions and direct messages and preserves the event cursor when marking read', () => {
  const marks = { cursor: 'c8', paths: ['release', 'dm/ana', 'team', 'others'], mentions: ['team'] }
  expect(byPriority(marks)).toEqual(['dm/ana', 'team', 'release', 'others'])
  expect(markRead(marks, 'team')).toEqual({ cursor: 'c8', paths: ['release', 'dm/ana', 'others'], mentions: [] })
  expect(markRead(marks)).toEqual({ cursor: 'c8', paths: [], mentions: [] })
})
