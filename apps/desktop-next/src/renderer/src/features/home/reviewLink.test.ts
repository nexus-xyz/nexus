import { expect, test } from 'vitest'
import { reviewNumber } from './reviewLink'

test('a review is named by the link of a pull or merge request only', () => {
  expect(reviewNumber('https://github.com/acme/app/pull/12')).toBe('#12')
  expect(reviewNumber(' https://gitlab.com/a/b/-/merge_requests/7/ ')).toBe('!7')
  expect(reviewNumber('12')).toBeUndefined()
  expect(reviewNumber('https://github.com/acme/app/issues/12')).toBeUndefined()
})
