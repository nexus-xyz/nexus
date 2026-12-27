import { expect, test } from 'vitest'
import { parsePull } from './gh'
import { newsSince, troubles } from './news'

const pull = (more: object) => parsePull(JSON.stringify({ number: 12, title: 'x', url: 'u', state: 'OPEN', headRefOid: 'a', statusCheckRollup: [], ...more }))
const failed = pull({ statusCheckRollup: [{ name: 'lint', status: 'COMPLETED', conclusion: 'FAILURE' }], mergeable: 'CONFLICTING' })

test('the first read tells nothing, and each trouble is told once', () => {
  expect(newsSince(undefined, troubles(failed))).toEqual([])
  expect(newsSince([], troubles(failed)).map((one) => one.words)).toEqual(['Check failed: lint', 'The branch has merge conflicts'])
  expect(newsSince(troubles(failed).map((one) => one.key), troubles(failed))).toEqual([])
})

test('a merged pull request has no troubles', () => {
  expect(troubles(pull({ state: 'MERGED', mergeable: 'CONFLICTING' }))).toEqual([])
})
