import { expect, test } from 'vitest'
import { reviewLink, reviewNumber } from './reviewLink'

test('a review is named by the link of a pull or merge request only', () => {
  expect(reviewNumber('https://github.com/acme/app/pull/12')).toBe('#12')
  expect(reviewNumber(' https://gitlab.com/a/b/-/merge_requests/7/ ')).toBe('!7')
  expect(reviewNumber('https://github.com/acme/app/pull/12/files?diff=split#diff-1')).toBe('#12')
  expect(reviewNumber('https://gitlab.com/a/b/-/merge_requests/7#note_9')).toBe('!7')
  expect(reviewNumber('https://github.com/acme/app/pull/12abc')).toBeUndefined()
  expect(reviewNumber('https://github.com/acme/app/issues/12?next=/pull/24')).toBeUndefined()
  expect(reviewNumber('12')).toBeUndefined()
  expect(reviewNumber('https://github.com/acme/app/issues/12')).toBeUndefined()
})

test('the review gets the request URL without the tab, query or comment', () => {
  const pull = 'https://github.com/acme/app/pull/12'
  for (const suffix of ['/files?diff=split#comment', '?q=/pull/34', '#issuecomment-1', '/']) {
    expect(reviewLink(pull + suffix)?.url).toBe(pull)
  }
  const merge = 'https://gitlab.com/team/group/app/-/merge_requests/34'
  expect(reviewLink(merge + '/diffs')?.url).toBe(merge)
})
