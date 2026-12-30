import { describe, expect, it } from 'vitest'
import { liveOf, passes } from './presence'
import { buyBody, resultWords } from './seats'

const at = (online: boolean, activity?: { kind: string; count?: number }) => ({ id: 'a', online, activity })

describe('who is online', () => {
  it('says what each person is doing', () => {
    expect(liveOf(at(true, { kind: 'agents', count: 3 }), false, true)).toEqual({ status: 'active', text: 'Running 3 agents', running: true })
    expect(liveOf(at(true, { kind: 'idle' }), false, true).text).toBe('Idle')
    expect(liveOf(at(false, { kind: 'chatting' }), false, true).text).toBe('Offline')
    expect(liveOf(undefined, false, true).status).toBe('offline')
  })
  it('hides only your own row, which then leaves the online count', () => {
    const own = liveOf(at(true), true, false)
    expect(own.text).toBe('Hidden from teammates')
    expect(passes('online', own)).toBe(false)
    expect(passes('online', liveOf(at(true), false, false))).toBe(true)
  })
})

describe('seats', () => {
  it('says who joins, then the seats, with the cost last', () => {
    const need = { needed: 1, canBuy: true, perSeatUsd: '20', amountDueUsd: '12.40', interval: 'month' }
    expect(buyBody(['a@b.co', 'c@d.co'], 'member', need)).toBe('2 people join as members. That needs 1 more seat: $12.40 today, then $20 a month.')
    expect(buyBody(['ana@acme.com'], 'admin', { ...need, needed: 2 })).toBe('ana@acme.com joins as an admin. That needs 2 more seats: $12.40 today, then $20 a month for each.')
    expect(buyBody(['ana@acme.com'], 'member', { ...need, amountDueUsd: '', perSeatUsd: '' })).toBe('ana@acme.com joins as a member. That needs 1 more seat: a prorated amount today.')
    expect(buyBody(['ana@acme.com'], 'member', { ...need, amountDueUsd: '0.00' })).toBe('ana@acme.com joins as a member. That needs 1 more seat: $20 a month.')
  })
  it('says what happened to an email', () => {
    expect(['sent', 'already_invited', 'failed'].map(resultWords)).toEqual(['Invitation sent', 'Already invited', 'Not sent'])
  })
})
