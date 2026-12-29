import { expect, test } from 'vitest'
import { changesOf, meet } from './edit'

const opened = { name: 'Triage', job: 'Sort issues.', projects: ['pr_a', 'pr_b'], trust: 'ask_first' as const, audience: 'private' as const }

test('only what was changed is sent, so that where a bot runs stays', () => {
  expect(changesOf(opened, { ...opened, projects: ['pr_b', 'pr_a'] })).toEqual({})
  expect(changesOf(opened, { ...opened, job: ' Label issues. ' })).toEqual({ job: 'Label issues.' })
})

test('sharing a bot sends only that', () => {
  expect(changesOf(opened, { ...opened, audience: 'projects' })).toEqual({ audience: 'projects' })
})

test('a field that two people changed is said, and what was typed stays', () => {
  const met = meet(opened, { ...opened, job: 'Mine.' }, { ...opened, job: 'Theirs.' })
  expect(met.clash).toEqual(['job'])
  expect(met.typed.job).toBe('Mine.')
})

test('what somebody else changed alone is taken over, not undone', () => {
  const now = { ...opened, name: 'Sorter' }
  const met = meet(opened, { ...opened, job: 'Mine.' }, now)
  expect(met.clash).toEqual([])
  expect(changesOf(now, met.typed)).toEqual({ job: 'Mine.' })
})
