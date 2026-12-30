import { describe, expect, it } from 'vitest'
import type { AfterTheFact } from '@shared/rest/billing'
import { chargeNotice, isOff, noReceipts, payAsYouGo, payAsYouGoAsk, phaseOf } from './charge'

const after = (more: Partial<AfterTheFact>): AfterTheFact => ({ enabled: true, limitUsd: 200, monthSpentUsd: 12, phase: '', failed: '', pending: false, unpaidUsd: 12, chargeUsd: 0, thresholdUsd: 50, leftUsd: 188, refusedUsd: null, ...more })
const say = (more: Partial<AfterTheFact>) => chargeNotice(after(more), 0.5)

describe('why a payment failed', () => {
  it('names the amount and the reason, and what still works', () => {
    expect(say({ phase: 'failed', failed: 'declined' })).toEqual({ title: "The last charge of $12.00 didn't go through: the card was declined.", body: 'Models that the card pays for are paused until a charge goes through. Credits and your own keys still work.', action: 'fix', stops: true })
    expect(say({ phase: 'needs_confirmation', failed: 'authentication_required' })).toMatchObject({ action: 'confirm', stops: true })
    expect(say({ phase: 'disputed', failed: 'disputed' })).toMatchObject({ action: 'another', stops: true })
  })
  it.each(['retrying', 'needs_confirmation', 'disputed'])('distinguishes card payments from credits while %s', (phase) => {
    const body = say({ phase })?.body
    expect(body).toMatch(/models that the card pays for (are|stay) paused/i)
    expect(body).toContain('Credits and your own keys still work.')
  })
  it('leaves out a reason it does not know, and an amount under a cent', () => {
    expect(say({ phase: 'failed', failed: 'moon_phase', unpaidUsd: 0.001 })?.title).toBe("The last charge didn't go through.")
  })
  it('stops nothing once pay as you go is off', () => {
    expect(say({ enabled: false, phase: 'failed', failed: 'declined' })).toMatchObject({ title: "The final charge of $12.00 didn't go through: the card was declined.", body: 'Nothing else runs on the card.', stops: false })
    expect(say({ enabled: false, phase: 'off_owing' })?.title).toBe('A final charge of $12.00 runs once open calls end.')
    expect(say({ enabled: false, phase: 'off_owing', unpaidUsd: 0.2 })?.title).toContain('Less than $0.50')
  })
  it('is calm while a charge runs, and silent when all is well', () => {
    expect(say({ phase: 'charging', chargeUsd: 10.4 })).toEqual({ title: 'A charge of $10.40 is going through.', stops: false })
    expect(say({ phase: 'on' })).toBeUndefined()
    expect(say({ phase: 'closed', failed: 'declined' })).toBeUndefined()
  })
  it('reads an older server that names no phase', () => {
    expect(phaseOf(after({ failed: 'declined', pending: true }))).toBe('retrying')
    expect(phaseOf(after({ failed: 'declined' }))).toBe('failed')
    expect(phaseOf(after({ enabled: false }))).toBe('off_owing')
  })
  it('says what waits when there is no receipt yet', () => {
    expect(noReceipts(after({ phase: 'on' }))).toBe('No payments yet. $12.00 of usage is unpaid. Nexus charges the card when it reaches $50.00.')
    expect(noReceipts(null)).toBe('No payments yet. Credits you buy and charges for usage show here.')
  })
})

it('says how often pay as you go charges before it is turned on, and while it is on', () => {
  expect(payAsYouGoAsk(after({ enabled: false }), 'your Visa ending 4242')).toBe('Credits pay first. After them, Nexus charges your Visa ending 4242 each time $50.00 is unpaid, at most $200.00 a month. At the limit, AI that Nexus runs stops until next month or a higher limit.')
  expect(payAsYouGo(after({}))).toBe('$12.00 used of $200.00 this month. The card is charged each time $50.00 is unpaid.')
  // An older server does not say how much starts a charge.
  expect(payAsYouGo(after({ thresholdUsd: 0 }))).toBe('$12.00 used of $200.00 this month. The card is charged as you use it.')
})
it('knows a server without payments from one that failed', () => {
  expect([{ status: 404 }, { status: 503, code: 'not_configured' }].map(isOff)).toEqual([true, true])
  expect([{ status: 503, code: 'unavailable' }, { status: 403 }, new Error('offline'), null, undefined].map(isOff)).toEqual([false, false, false, false, false])
})
