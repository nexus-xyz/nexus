import { defineLater } from './api'

// A budget for each part of Nexus (nexus-kit core-client.ts `productBudget`).

export interface ProductBudget {
  product: string
  capability: string
  name: string
  canManage: boolean
  budget: { limitUsd: number; spentUsd: number; reservedUsd: number; period: 'day' | 'week' | 'month'; resetsAt: string } | null
}
export interface ProductBudgets {
  products: ProductBudget[]
  /** Those whose budget did not load. */
  failed: string[]
}

declare module './api' {
  interface RestApi {
    'products.budgets': { params: void; result: ProductBudgets }
    /** `usd: null` removes the budget. */
    'products.setBudget': { params: { product: string; capability: string; usd: string | null; period?: 'day' | 'week' | 'month' }; result: void }
  }
}

export default defineLater<'products'>(
  { 'products.budgets': true, 'products.setBudget': true },
  // Only the Budgets page needs these.
  async () => (await import('./products/calls')).default,
)
