import { expect, it, vi } from 'vitest'

// How reads of a pull request from different places come together: the newest wins.

vi.stubGlobal('localStorage', { getItem: () => null, setItem() {}, removeItem() {} })
const { mergeFacts } = await import('./pullFacts')

const url = 'https://github.com/o/r/pull/7'
const open = { number: 7, state: 'open', failed: true, conflicts: true, at: 100 }

it('an older read, such as an engine push on its way, does not take back a newer one', () => {
  expect(mergeFacts({ [url]: { ...open, state: 'merged', at: 200 } }, { [url]: open })).toBeUndefined()
  expect(mergeFacts({ [url]: open }, { [url]: { ...open, state: 'merged', failed: false, at: 200 } })?.[url]?.state).toBe('merged')
})

it('a read of the state only keeps what was wrong, and never reopens a merged one', () => {
  expect(mergeFacts({ [url]: open }, { [url]: { number: 7, state: 'open', at: 150, only: 'state' } })?.[url]).toEqual({ ...open, at: 150 })
  expect(mergeFacts({ [url]: { ...open, state: 'merged' } }, { [url]: { number: 7, state: 'open', at: 150, only: 'state' } })).toBeUndefined()
})

it('keeps the last answer on conflicts while the host works them out again', () => {
  expect(mergeFacts({ [url]: open }, { [url]: { number: 7, state: 'open', at: 150 } })?.[url]?.conflicts).toBe(true)
})
