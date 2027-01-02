import { expect, it, vi } from 'vitest'

// The sidebar row's mark of a session's pull requests.

vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} })
const { markOf } = await import('./mark')
const { factOf } = await import('./fact')
const { parsePull } = await import('./gh')

const a = 'https://github.com/o/r/pull/7'
const b = 'https://github.com/o/r/pull/8'

it('shows a merged one as merged, with nothing wrong, though a check failed before', () => {
  expect(markOf([a], { [a]: { number: 7, state: 'merged', failed: true, at: 1 } })).toEqual({ state: 'merged', trouble: '', words: '1 pull request: #7 merged' })
})

it('shows the one that needs the person: a broken open one before a merged one, and one nobody read before a merged one', () => {
  const facts = { [a]: { number: 7, state: 'merged', at: 1 }, [b]: { number: 8, state: 'open', changes: true, at: 1 } }
  expect(markOf([a, b], facts)).toEqual({ state: 'open', trouble: 'changes requested', words: '2 pull requests: #7 merged, #8 open: changes requested' })
  expect(markOf([a, b], { [a]: facts[a]! })?.state).toBe('')
})

it('shows no trouble once the person stopped watching', () => {
  expect(markOf([a], { [a]: { number: 7, state: 'open', conflicts: true, at: 1 } }, true)?.trouble).toBe('')
})

it('reads conflicts that the host still works out as unknown', () => {
  const pull = parsePull(JSON.stringify({ number: 7, state: 'OPEN', url: a, headRefOid: 'x', mergeable: 'UNKNOWN', statusCheckRollup: [{ name: 'lint', conclusion: 'FAILURE' }] }))
  expect(factOf(pull, 5)).toMatchObject({ state: 'open', failed: true, conflicts: undefined })
})
