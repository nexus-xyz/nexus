import { describe, expect, it, vi } from 'vitest'
import { CallError } from '@shared/nexus-kit/protocol/client/errors'

vi.mock('../kept', () => ({ kept: () => ({ put: () => {} }) }))
vi.mock('./leavingStarts', () => ({ byWindow: () => ({ by: 'w', at: 0 }) }))
const { mayRun } = await import('./earlyStop')
const plan = { by: 'plan', args: {} } as never
const rest = (status?: number) => Object.assign(new Error('x'), { status })

describe('whether a start that failed may run all the same', () => {
  it('over REST: with no answer or a broken server it may, and a refusal says that it does not', () => {
    expect([undefined, 0, 502, 422, 403].map((status) => mayRun(plan, rest(status), true))).toEqual([true, true, true, false, false])
  })
  it('a repeat that is refused for what is so now says nothing of the first one', () => {
    expect([401, 403, 429, 422].map((status) => mayRun(plan, rest(status)))).toEqual([true, true, true, false])
  })
  it('a dropped connection is no answer', () => {
    expect(mayRun({ by: 'core', args: {} } as never, Object.assign(Object.create(CallError.prototype) as CallError, { kind: 'closed' }), true)).toBe(true)
  })
})
