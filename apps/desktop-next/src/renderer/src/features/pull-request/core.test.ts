import type { PullRequestPage } from '@shared/nexus-kit/protocol/types'
import { expect, test } from 'vitest'
import { pullOf } from './core'
import { sendsItself } from './gh'

const page: PullRequestPage = {
  pullRequest: {
    url: 'https://github.com/acme/web/pull/9',
    codeHost: 'github',
    number: 9,
    title: 'Fix the login',
    state: 'open',
    branch: 'feat',
    base: 'main',
    review: 'changesRequested',
    conflicts: false,
    checks: [
      { name: 'tests', state: 'passed', required: true },
      { name: 'preview', state: 'pending' },
      { name: 'new kind', state: 'dreaming' },
    ],
    reviews: [
      { id: 'r1', author: 'ada', state: 'changesRequested', body: 'Add a test.' },
      { id: 'r2', author: 'bo', state: 'pending', body: 'Not sent yet.' },
    ],
  },
  head: 'c0ffee1',
  comments: [],
  threads: [{ id: 'th_1', path: null, line: null, resolved: true, outdated: false, canReply: true, canResolve: true, comments: [{ id: 'c1', author: 'ada', body: 'Why?' }] }],
  merge: { how: 'now', blocked: [], methods: ['squash', 'rebase'], method: 'rebase' },
}

test('a page of the protocol is the pull request that the views show', () => {
  const pull = pullOf(page)
  expect(pull).toMatchObject({ number: 9, state: 'open', head: 'feat', base: 'main', decision: 'CHANGES_REQUESTED', conflicts: false, unknown: false })
  // A check in a state from a later version is not taken as passed.
  expect(pull.checks.map(({ state }) => state)).toEqual(['passed', 'running', 'running'])
  expect(pull.reviews).toHaveLength(1)
  expect(pull.talk).toMatchObject({ offer: { head: 'c0ffee1', action: 'merge', method: 'rebase', queued: false }, required: ['tests'], threads: [{ path: undefined, canUnresolve: true }] })
})

test('nothing merges in a way that this app does not know', () => {
  const later = pullOf({ ...page, merge: { ...page.merge, how: 'tomorrow' } }).talk!.offer
  expect(later).toMatchObject({ action: undefined, blocked: ['Merge it on GitHub.'] })
  expect(pullOf({ ...page, merge: { ...page.merge, methods: ['octopus'] } }).talk!.offer.action).toBeUndefined()
  expect(pullOf({ ...page, merge: { blocked: ['It needs a review.'], methods: ['squash'] } }).talk!.offer).toMatchObject({ action: undefined, blocked: ['It needs a review.'] })
})

test('no review goes to the agent by itself: nothing says who wrote it', () => {
  const pull = pullOf(page)
  expect(sendsItself(pull, { checks: [], reviews: pull.reviews })).toMatchObject({ message: undefined, held: [{ author: 'ada' }] })
})
