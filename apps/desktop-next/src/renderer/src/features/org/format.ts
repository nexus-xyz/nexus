/** Spend below a cent keeps the precision of the calls that make it up. */
// As the website says it: in en-US, and to the nearest cent with a half going up, also when a float holds a hair less.
const dollars = new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' })
const cents = (n: number) => (Math.sign(n) * Math.round(Math.round(Math.abs(n) * 1_000_000) / 10_000)) / 100
export const usd = (n: number) => (n > 0 && n < 0.01 ? `$${n.toFixed(6)}` : dollars.format(cents(n)))
/** Tokens: exact below a million, short above it. */
export const tokens = (n: number) => (n < 1_000_000 ? count(n) : new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 }).format(n))
export const day = (at: string) => (at ? new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' }) : '')
/** A date with no time, such as `2027-01-01`: the person's own zone would name the day before. */
export const utcDay = (date: string) => new Date(date).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' })
/** The day a budget starts over. Budgets count in UTC: the person's own zone would name the day before, or today. */
export const resetDay = (at: string) => (at ? new Date(at).toLocaleDateString(undefined, { day: 'numeric', month: 'short', timeZone: 'UTC' }) : '')
export const when = (at: string) => (at ? new Date(at).toLocaleString(undefined, { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' }) : '')
/** A dollar amount as typed, such as `8` or `12.50`. */
export const isUsd = (text: string) => /^\d{1,7}(\.\d{1,2})?$/.test(text.trim()) && Number(text) > 0
export const count = (n: number) => new Intl.NumberFormat().format(n)
