import { describe, expect, it } from 'vitest'
import type { Plan, Trial } from '@shared/rest/billing'
import { choicesOf, chosenWords, leftWords, metersOf, mustChoose, planName, warning } from './freeUsage'

const now = Date.parse('2027-02-20T12:00:00Z')
const trial = (more: Partial<Trial> = {}): Trial => ({ plan: 'teams_plus', seats: 10, startsAt: '2026-12-01T12:00:00Z', endsAt: '2027-03-01T12:00:00Z', hasCard: false, choice: '', ...more })
const plans: Plan[] = [{ key: 'teams_plus', name: 'Teams Plus', perSeat: true, minSeats: 1, includedHours: 40, prices: [{ interval: 'month', amountUsd: '5.00', includedUsd: '2.00' }] }]

describe('the free period', () => {
  it('counts started days, and the last one is today', () => {
    expect(leftWords(trial(), now)).toBe('9 days left')
    expect(leftWords(trial({ endsAt: '2027-02-20T12:30:00Z' }), now)).toBe('Ends today')
    expect(leftWords(trial({ endsAt: '2027-02-21T11:00:00Z' }), now)).toBe('1 day left')
  })
  it('asks for the plan in its last week, until one is chosen', () => {
    expect(mustChoose(trial(), now)).toBe(false)
    expect(mustChoose(trial(), Date.parse('2027-02-23T12:00:00Z'))).toBe(true)
    expect(mustChoose(trial({ choice: 'free' }), Date.parse('2027-02-23T12:00:00Z'))).toBe(false)
    expect(mustChoose(trial(), Date.parse('2027-03-02T12:00:00Z'))).toBe(false)
  })
  it('warns only while no card pays past what is included', () => {
    const meters = metersOf({ ai: { used: 17, included: 20 }, cloud: { used: 400, included: 400 } })
    expect(meters.map((one) => one.text)).toEqual(['$17.00 of $20.00', '400 of 400 hours'])
    expect(warning(trial(), meters)).toBe('Cloud hours are used up and stopped. Your own keys keep working.')
    expect(warning(trial(), meters.slice(0, 1))).toBe("You've used 85% of what's included.")
    expect(warning(trial({ hasCard: true }), meters)).toBeUndefined()
  })
  it('says the whole price before the person says yes', () => {
    const [keep, move, free] = choicesOf(trial(), plans)
    expect(keep).toMatchObject({ action: 'Keep Teams Plus', totalUsd: 50, per: 'a month · $5.00 × 10 seats', aiUsd: 2, hours: 40 })
    expect(keep!.confirm).toContain('$50.00 a month. It starts on')
    expect(keep!.confirm).toContain('nothing is charged before')
    expect(move).toMatchObject({ key: 'teams_pro', action: 'Move to Teams Pro', totalUsd: undefined, per: 'Billed per seat each month, 10 seats' })
    expect(free!.confirm).toBeUndefined()
    expect(chosenWords(trial({ choice: 'teams_plus' }), plans)).toMatch(/: Teams Plus, \$50\.00 a month$/)
  })
  it('names a plan that the list does not have', () => expect(planName('teams_max_v4', [])).toBe('Teams Max'))
})
