import { describe, expect, it } from 'vitest'
import type { Row } from '@/models/sessions'
import { forkAnswer, forkPoints, sendBackText } from './branching'

const rows: Row[] = [
  { kind: 'user', key: 'u1', text: 'Fix the login\nand more', images: [] },
  { kind: 'text', key: 't1', text: 'Fixed.' },
  { kind: 'end', key: 'e1', seq: 4, status: 'completed', at: '2026-12-01T10:00:00Z' },
  { kind: 'user', key: 'u2', text: 'a'.repeat(60), images: [] },
  { kind: 'text', key: 't2', text: 'Done too.' },
  { kind: 'end', key: 'e2', seq: 9, status: 'completed', at: '2026-12-03T10:00:00Z' },
]

describe('branching out of a session', () => {
  it('offers the turns, the latest first, with the message that began each', () => {
    expect(forkPoints(rows)).toEqual([
      { seq: 9, label: 'The latest turn', text: `${'a'.repeat(47)}…` },
      { seq: 4, label: 'After turn 1', text: 'Fix the login' },
    ])
    expect(forkPoints([])).toEqual([])
  })

  it('takes only what the fork itself answered', () => {
    expect(forkAnswer(rows, Date.parse('2026-12-02T00:00:00Z'))).toBe('Done too.')
    expect(forkAnswer(rows, Date.parse('2026-12-04T00:00:00Z'))).toBe('')
  })

  it('writes the message for the source', () => {
    const fork = { id: 'cs_2', title: 'Try [another] way' }
    expect(sendBackText(fork, null, 'Done.')).toBe('Result from the fork [Try another way](session:cs_2):\n\nDone.')
    expect(sendBackText(fork, { path: '/w/x', branch: 'b', base: 'main' }, 'Done.')).toContain('git -C /w/x diff main')
    expect(sendBackText(fork, { branch: 'b', base: 'main', removed: true }, 'Done.')).toContain('removed. Its branch `b`')
  })
})
