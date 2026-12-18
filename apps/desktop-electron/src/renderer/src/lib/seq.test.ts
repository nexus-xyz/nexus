import { expect, it } from 'vitest'
import { contiguousSeq } from './seq'
import type { StoredEvent } from './types'

const ev = (seq: number): StoredEvent => ({ threadId: 't', seq, at: 0, event: { kind: 'notice', text: '' } })

it('stops at the first gap so the catch-up read fills it', () => {
  expect(contiguousSeq([ev(5), ev(6), ev(7), ev(10)])).toBe(7)
  expect(contiguousSeq([])).toBe(0)
})
