import { describe, expect, it } from 'vitest'
import { usd } from './format'
import { everyDay, monthsWithSpend, span } from './usageDays'

// The website's month boundaries and cents as this app has them.
const now = new Date('2026-12-25T15:00:00Z')

describe('the days of a range', () => {
  it('counts this month from its 1st, against the same days of the month before', () => {
    expect(span('month', now)).toEqual({ from: '2026-12-01', to: '2026-12-25', previous: { from: '2026-11-01', to: '2026-11-25' } })
    // A shorter month before has no 31st.
    expect(span('month', new Date('2026-03-30T15:00:00Z')).previous).toEqual({ from: '2026-02-01', to: '2026-02-28' })
  })
  it('counts an earlier month whole, against the whole month before it', () => {
    expect(span('2026-03', now)).toEqual({ from: '2026-03-01', to: '2026-03-31', previous: { from: '2026-02-01', to: '2026-02-28' } })
    expect(span('2026-01', now).previous).toEqual({ from: '2025-12-01', to: '2025-12-31' })
  })
  it('counts days up to today, against as many before', () => {
    expect(span('30d', now)).toEqual({ from: '2026-11-26', to: '2026-12-25', previous: { from: '2026-10-27', to: '2026-11-25' } })
  })
  it('compares chosen days with as many before them', () => {
    expect(span('2026-12-01..2026-12-09', now)).toEqual({ from: '2026-12-01', to: '2026-12-09', previous: { from: '2026-11-22', to: '2026-11-30' } })
    expect(span('2026-12-09..2026-12-09', now).previous).toEqual({ from: '2026-12-08', to: '2026-12-08' })
  })
  it('offers the earlier months that something was spent in', () => {
    const days = ['2026-10-02', '2026-11-05', '2026-12-10', '2026-09-01'].map((date) => ({ date, spentUsd: date.startsWith('2026-09') ? 0 : 1 }))
    expect(monthsWithSpend(days, now)).toEqual(['2026-11', '2026-10'])
  })
})

it('rounds a half cent up, as the website does', () => {
  expect(usd(12.245)).toBe('$12.25')
  expect(usd(1234.5)).toBe('$1,234.50')
  expect(usd(-0.015)).toBe('-$0.02')
  expect(usd(-0.0042)).toBe('-$0.004200')
  expect(usd(0.0042)).toBe('$0.004200')
  expect(usd(0.00999999)).toBe('$0.00999999')
  expect(usd(50)).toBe('$50.00')
})

it('a day without a call is a day of nothing', () => {
  expect(everyDay('2026-11-29', '2026-12-01', [{ date: '2026-11-30', spentUsd: 2 }])).toEqual([
    { date: '2026-11-29', value: 0 },
    { date: '2026-11-30', value: 2 },
    { date: '2026-12-01', value: 0 },
  ])
})
