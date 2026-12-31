import { describe, expect, it } from 'vitest'
import { holdOf, type Write } from '@shared/nexus-agent/cards'
import { holdLine, secondsLeft } from './hold'
import { amountOf, changesOf, expiresIn, restOf } from './nexusWrite'

const write = (more: Partial<Write> = {}): Write => ({
  card: 'card_1', connector: 'gmail', operation: 'messages_send', summary: 'Send an email', reversible: true, alwaysAsks: false, asYou: true, mayApprove: true, mayDecline: true, mayAlways: false, edited: false,
  arguments: { to: ['ana@acme.example'], subject: 'Friday', body: 'Hi' }, to: [{ name: 'ana@acme.example', fresh: true }], text: 'Hi',
  edit: [{ name: 'to', label: 'To', kind: 'addresses', required: true }, { name: 'subject', label: 'Subject', kind: 'line', required: false }, { name: 'body', label: 'Message', kind: 'lines', required: true }],
  ...more,
})

describe('what a waiting write shows', () => {
  it('lists all that would go out and has no place of its own', () => {
    expect(restOf(write())).toEqual([['Subject', 'Friday']])
  })
  it('hides no person, text or field that differs from what stands on the card', () => {
    expect(restOf(write({ arguments: { to: ['ana@acme.example', 'eve@evil.test'], bcc: ['eve@evil.test'], body: 'Hi, and more', send_at: 9 } }))).toEqual([
      ['To', 'ana@acme.example, eve@evil.test'],
      ['Bcc', 'eve@evil.test'],
      ['Message', 'Hi, and more'],
      ['Send at', '9'],
    ])
  })
  it('lists a purchase fact once only when the recipient or amount is exactly the same', () => {
    const to = [{ name: 'The shop', fresh: false }]
    const facts = (args: Record<string, string>) => restOf(write({ amountUsd: '540.00', to, arguments: args }))
    expect(facts({ merchant: 'The shop', amount: '540.00 USD' })).toEqual([])
    expect(facts({ payee: 'The shop', amount: '540.00 EUR' })).toEqual([['Amount', '540.00 EUR']])
    expect(facts({ merchant: 'The Shop', amount: '540.01 USD' })).toEqual([['Merchant', 'The Shop'], ['Amount', '540.01 USD']])
    expect(restOf(write({ to: [...to, { name: 'Other', fresh: true }], arguments: { payee: 'The shop' } }))).toEqual([['Payee', 'The shop']])
  })
  it('sends only what was changed, and nothing that must not be empty', () => {
    const same = { to: 'ana@acme.example', subject: 'Friday', body: 'Hi' }
    expect(changesOf(write(), same)).toEqual({})
    expect(changesOf(write(), { ...same, to: 'ana@acme.example; kim@acme.example', subject: '' })).toEqual({ to: ['ana@acme.example', 'kim@acme.example'], subject: '' })
    expect(changesOf(write(), { ...same, body: ' ' })).toBe('Message cannot be empty.')
  })
  it('reads the times as the services write them', () => {
    // The agent service: milliseconds. Gateway, for a message that is held: up to nanoseconds, or none.
    const now = Date.parse('2026-12-24T12:00:00.000Z')
    expect(expiresIn('2026-12-24T12:30:00.000Z', now)).toBe('Expires in 30 min')
    const hold = (releaseAt: string) => secondsLeft(holdOf({ id: `hold_${'a'.repeat(32)}`, releaseAt })!, now)
    expect(['2026-12-24T12:00:10Z', '2026-12-24T12:00:09.123456789Z', '2026-12-24T12:00:10.000Z', '2026-12-24T11:59:59.9Z'].map(hold)).toEqual([10, 10, 10, 0])
  })
  it('says the time left and the amount as money', () => {
    expect([expiresIn(undefined, 0), expiresIn('1970-01-01T00:12:00Z', 0), expiresIn('1970-01-01T00:12:00Z', 720_000)]).toEqual([undefined, 'Expires in 12 min', 'Expired'])
    expect([amountOf('1540.00'), amountOf('about 5')]).toEqual(['$1,540.00', 'about 5'])
  })
})

it('says how a held message ended, and never that it was sent before it was', () => {
  expect([holdLine('pending', 7), holdLine(undefined, 0), holdLine('pending', 0), holdLine('sending', 0), holdLine('sent', 0), holdLine('cancelled', 3), holdLine('failed', 0)]).toEqual(['Sending in 7 s', 'Approved', 'Approved', 'Sending…', 'Sent', 'Undone. Nothing was sent.', 'Not sent. It failed.'])
})
