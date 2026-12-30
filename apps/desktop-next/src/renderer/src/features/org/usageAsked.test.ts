import { describe, expect, it } from 'vitest'
import { askedOf } from './usageAsked'

const today = '2026-12-25'
const usage = (params: Record<string, string>) => askedOf(params, 'usage', today)
const calls = (params: Record<string, string>) => askedOf(params, 'usage-calls', today)

describe('what an address asks of Usage', () => {
  it('is nothing without a name it knows, so the page keeps the days the person chose', () => {
    expect(usage({})).toBeUndefined()
    expect(usage({ notice: 'Linked' })).toBeUndefined()
  })
  it('takes the days in each way the website wrote them', () => {
    expect(usage({ month: '2026-11' })).toEqual({ range: '2026-11' })
    expect(usage({ month: '2026-12' })).toEqual({ range: 'month' })
    expect(usage({ days: '30' })).toEqual({ range: '30d' })
    expect(usage({ from: '2026-12-01', to: '2026-12-09' })).toEqual({ range: '2026-12-01..2026-12-09' })
    // One end alone is up to today, and ends the wrong way round are turned.
    expect(usage({ from: '2026-12-20' })).toEqual({ range: '2026-12-20..2026-12-25' })
    expect(usage({ from: '2026-12-09', to: '2026-12-01' })).toEqual({ range: '2026-12-01..2026-12-09' })
    for (const [name, wrong] of [['month', '2026-13'], ['days', '12'], ['from', 'yesterday']] as const) expect(usage({ [name]: wrong })).toEqual({})
  })
  it('opens a team at the teams under it, and every team where the depth was given', () => {
    expect(usage({ under: 'web', by: 'team' })).toEqual({ by: 'team', team: 'web' })
    expect(usage({ under: 'web' })).toEqual({ by: 'team', team: 'web' })
    expect(usage({ by: 'team', depth: 'all' })).toEqual({ by: 'teams' })
    expect(usage({ by: 'team', depth: '1' })).toEqual({ by: 'team' })
    expect(usage({ by: 'nonsense' })).toEqual({})
  })
  it('holds to one’s own calls only for `me`', () => {
    expect(usage({ person: 'me' })).toEqual({ mine: true })
    expect(usage({ person: 'u_ana' })).toEqual({})
  })
  it('gives Calls every filter, one day apart from a range, and the one call to open', () => {
    expect(calls({ status: 'failed', provider: 'openai', from: '2026-12-01', to: '2026-12-09' })).toEqual({ range: '2026-12-01..2026-12-09', filters: { status: 'failed', provider: 'openai' }, runs: false })
    expect(calls({ from: '2026-12-09', to: '2026-12-09' })).toEqual({ filters: { day: '2026-12-09' }, runs: false })
    expect(calls({ view: 'sessions', agent: 'codex' })).toEqual({ filters: { agent: 'codex' }, runs: true })
    expect(calls({ call: 'call_9' })).toEqual({ filters: {}, runs: false, call: 'call_9' })
  })
})
