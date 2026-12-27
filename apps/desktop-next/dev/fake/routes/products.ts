import { part, Refused, type Routes } from '../routes'

const caps = () => ({ 'robustness/review': { limitUsd: '40.00', every: 'month' } }) as Record<string, { limitUsd: string; every: string } | null>
const answer = (key: string, cap: { limitUsd: string; every: string } | null) => {
  const [product, capability] = key.split('/')
  return { product, capability, canManage: true, cap: cap && { limitUsd: cap.limitUsd, monthlyUsd: cap.limitUsd, every: cap.every, spentUsd: '34.20', reservedUsd: '0.00', resetsAt: '2027-01-01T00:00:00Z' } }
}

export default {
  'GET /v1/modules': () => ({ modules: [{ product: { slug: 'robustness', name: 'Nexus Review' }, capability: { slug: 'review', name: 'Code review' } }, { product: { slug: 'wiki', name: 'Nexus Wiki' }, capability: { slug: 'docs', name: 'Wiki' } }] }),
  'GET /v1/budgets/products/:product/:capability': ({ world, params }) => {
    const key = `${params.product}/${params.capability}`
    return answer(key, part(world, 'productBudgets', caps)[key] ?? null)
  },
  'PUT /v1/budgets/products/:product/:capability': ({ world, params, body }) => {
    const b = body as { limitUsd?: string | null; every?: string }
    if (b.limitUsd !== null && !(Number(b.limitUsd) > 0 && b.every)) throw new Refused(400, 'invalid_request', 'limitUsd and every')
    const key = `${params.product}/${params.capability}`
    const all = part(world, 'productBudgets', caps)
    all[key] = b.limitUsd === null ? null : { limitUsd: b.limitUsd!, every: b.every! }
    return answer(key, all[key]!)
  },
} satisfies Routes
