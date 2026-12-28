import { describe, expect, it } from 'vitest'
import { limitProblem, purchaseProblem, topupProblem } from './billingRules'

describe('amounts Gateway takes', () => {
  it('bounds a purchase, a top-up and a limit', () => {
    expect(purchaseProblem('40.50', 10)).toBe('')
    expect(purchaseProblem('5', 10)).toBe('A purchase is at least $10.')
    expect(purchaseProblem('10001', 10)).toBe('A purchase is at most $10,000.')
    expect(topupProblem('10', '50', 10)).toBe('')
    expect(topupProblem('0', '50', 10)).toBe('The amount that starts a top-up is above $0 and at most $10,000.')
    expect(topupProblem('10', '600', 10)).toBe('A top-up adds from $10 to $500.')
    expect(limitProblem('200')).toBe('')
    expect(limitProblem('0.50')).toBe('The limit is at least $1.')
    expect(limitProblem('150', 100)).toBe('The limit is at most $100.')
    expect(limitProblem('1,000')).toBe('Type the limit in dollars, such as 25 or 500.')
  })
})
