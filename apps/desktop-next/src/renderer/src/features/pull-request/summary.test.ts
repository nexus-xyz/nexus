import { expect, it } from 'vitest'
import type { PullRequestFacts } from '@shared/nexus-kit/protocol/types'
import { excerptOf, summaryOf } from './summary'

const pull = (change: Partial<PullRequestFacts> = {}): PullRequestFacts => ({ url: 'https://github.com/acme/web/pull/42', codeHost: 'github', number: 42, title: 'Sample', state: 'open', checks: [], reviews: [], ...change })
const review = (author: string, state: string, body = '') => ({ id: author, author, state, body })
const check = (name: string, state: string) => ({ name, state })

it('says where it stands, with changes requested before an approval', () => {
  const summary = summaryOf(pull({ reviews: [review('ana', 'approved'), review('bo', 'changesRequested', 'Rename it.')] }))
  expect(summary.headline).toBe('Changes requested')
  expect(summary.reference).toBe('#42')
  expect(summary.reviews.map((one) => [one.author, one.said])).toEqual([
    ['bo', 'requested changes'],
    ['ana', 'approved'],
  ])
  expect(summaryOf(pull({ state: 'merged' })).headline).toBe('Merged')
  expect(summaryOf(pull({ state: 'draft' })).headline).toBe('Draft')
  expect(summaryOf(pull({ review: 'approved' })).headline).toBe('Approved')
  expect(summaryOf(pull({ codeHost: 'gitlab' })).reference).toBe('!42')
})

it('counts its checks and names the first failed ones', () => {
  const checks = ['a', 'b', 'c', 'd'].map((name) => check(name, 'failed')).concat([check('e', 'passed'), check('f', 'pending')])
  expect(summaryOf(pull({ checks })).checks).toEqual({ line: '4 failed · 1 passed · 1 running', failed: ['a', 'b', 'c', '+1 more'] })
  expect(summaryOf(pull({ checks, state: 'merged' })).checks).toBeUndefined()
  expect(summaryOf(pull()).checks).toBeUndefined()
})

it('notes a conflict, and a review it still waits for', () => {
  expect(summaryOf(pull({ conflicts: true, review: 'required' })).notes).toEqual(['Conflicts with its base branch', 'Waiting for a review'])
  expect(summaryOf(pull({ review: 'required', reviews: [review('ana', 'approved')] })).notes).toEqual([])
  expect(summaryOf(pull({ state: 'draft', conflicts: true, review: 'required' })).notes).toEqual(['Conflicts with its base branch'])
  expect(summaryOf(pull({ state: 'closed', conflicts: true })).notes).toEqual([])
})

it('reads a review as one line of plain text, with its code marked', () => {
  expect(excerptOf('## Title\n\nThe copy in `Trust.tsx` says **workspace**; see [the doc](https://x).\n\n- one\n- two')).toBe('Title The copy in `Trust.tsx` says workspace; see the doc. one two')
  expect(excerptOf('a'.repeat(400))).toHaveLength(280)
})
