import { expect, test } from 'vitest'
import type { PageComment } from '@shared/rest/pages'
import { hasNone, openOnes, refusal, threadsOf } from './threads'

const comment = (id: string, more: Partial<PageComment> = {}): PageComment => ({ id, threadId: '', author: 'Ana', mine: false, body: id, quote: '', version: 1, resolved: false, at: '', ...more })
const pin = { board: 'A', x: 0, y: 0 }

test('replies go under their thread, and one without a thread is left out', () => {
  const all = threadsOf([comment('a'), comment('b'), comment('r', { threadId: 'a' }), comment('lost', { threadId: 'gone' })])
  expect(all.map(({ root, replies }) => [root.id, replies.map(({ id }) => id)])).toEqual([['a', ['r']], ['b', []]])
})

test('pins count among the pinned threads only, resolved ones too', () => {
  const all = threadsOf([comment('a'), comment('b', { pin, resolved: true }), comment('c', { pin })])
  expect(all.map(({ n }) => n)).toEqual([undefined, 1, 2])
  expect(openOnes(all).map(({ root }) => root.id)).toEqual(['a', 'c'])
})

test("an older app's Ask Nexus mark does not show", () => {
  expect(threadsOf([comment('a'), comment('m', { threadId: 'a', chat: 'cs_1' })])[0]!.replies).toEqual([])
})

test('refusals say what to do, and a page without comments has no list', () => {
  const error = (code: string, status = 403) => Object.assign(new Error('raw'), { code, status })
  expect(refusal(error('page_comment_limit'))).toMatch(/1,000 comments/)
  expect(refusal(error('page_comment_forbidden'))).toBe("Only its author or the page's owner can change that.")
  expect(refusal(error('else'))).toBe('raw')
  expect(hasNone(error('pages_off'))).toBe(true)
  expect(hasNone(error('x', 404))).toBe(true)
  expect(hasNone(error('unavailable', 503))).toBe(false)
})
