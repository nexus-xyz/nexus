import { defineRest } from '../api'
import { bool, list, num, obj, seg, str } from '../read'
import type { ProductBudget } from '../products'

const path = (product: string, capability: string) => `/v1/budgets/products/${seg(product)}/${seg(capability)}`

export default defineRest<'products'>({
  'products.budgets': async (_p, rest) => {
    const modules = list(await rest.get('/v1/modules'), 'modules').map((m) => ({ product: str(obj(m.product).slug), capability: str(obj(m.capability).slug), name: str(obj(m.capability).name) || str(obj(m.capability).slug) }))
    const answers = await Promise.allSettled(
      modules.map(async (m): Promise<ProductBudget> => {
        const answer = obj(await rest.get(path(m.product, m.capability)))
        const cap = obj(answer.cap)
        const limitUsd = num(cap.limitUsd) ?? num(cap.monthlyUsd)
        const budget = limitUsd === undefined ? null : { limitUsd, spentUsd: num(cap.spentUsd) ?? 0, reservedUsd: num(cap.reservedUsd) ?? 0, period: cap.every === 'day' ? ('day' as const) : cap.every === 'week' ? ('week' as const) : ('month' as const), resetsAt: str(cap.resetsAt) }
        return { ...m, canManage: bool(answer.canManage), budget }
      }),
    )
    return {
      products: answers.flatMap((a) => (a.status === 'fulfilled' ? [a.value] : [])),
      failed: modules.filter((_, i) => answers[i]!.status === 'rejected').map((m) => m.name),
    }
  },
  'products.setBudget': async ({ product, capability, usd, period }, rest) => void (await rest.put(path(product, capability), usd === null ? { limitUsd: null } : { limitUsd: usd, every: period })),
})
