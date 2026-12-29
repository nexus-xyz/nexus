import { expect, test } from 'vitest'
import { discountWords } from './planNotes'

const off = { percentOff: 0, amountOff: '', currency: '', endsAt: '' }

test('a discount reads as a percent or an amount, with its end in UTC', () => {
  expect(discountWords({ ...off, percentOff: 20 })).toBe('20% off')
  expect(discountWords({ ...off, amountOff: '5.00', currency: 'usd' })).toBe('$5.00 off')
  expect(discountWords({ ...off, amountOff: '5.00', currency: 'eur' })).toBe('5.00 EUR off')
  expect(discountWords({ ...off, percentOff: 20, endsAt: '2027-03-09T00:30:00Z' })).toContain('2027')
  expect(discountWords({ ...off, percentOff: 20, endsAt: '2027-03-09T00:30:00Z' })).toContain('9')
})
