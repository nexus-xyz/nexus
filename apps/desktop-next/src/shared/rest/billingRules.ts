// What Gateway takes for an amount, in GPUI's words (nexus-desktop-pages billing/model.rs). The fake refuses with the same.

export const MAX_LIMIT_USD = 100_000

export const isAmount = (text: string) => /^\d+(\.\d{1,2})?$/.test(text)
const dollars = (value: number) => `$${value.toLocaleString('en-US', { maximumFractionDigits: 2 })}`

export function purchaseProblem(amount: string, min: number): string {
  if (!isAmount(amount)) return 'Type an amount in dollars, such as 50 or 40.50.'
  if (Number(amount) < min) return `A purchase is at least ${dollars(min)}.`
  return Number(amount) > 10_000 ? 'A purchase is at most $10,000.' : ''
}

export function topupProblem(below: string, add: string, min: number): string {
  if (!isAmount(below) || !isAmount(add)) return 'Type both amounts in dollars, such as 10 and 50.'
  if (Number(below) <= 0 || Number(below) > 10_000) return 'The amount that starts a top-up is above $0 and at most $10,000.'
  return Number(add) < min || Number(add) > 500 ? `A top-up adds from ${dollars(min)} to $500.` : ''
}

export function limitProblem(limit: string, max = MAX_LIMIT_USD): string {
  if (!isAmount(limit)) return 'Type the limit in dollars, such as 25 or 500.'
  if (Number(limit) < 1) return 'The limit is at least $1.'
  return Number(limit) > max ? `The limit is at most ${dollars(max)}.` : ''
}
