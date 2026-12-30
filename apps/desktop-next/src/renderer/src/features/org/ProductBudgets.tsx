import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Loaded, Note, Section } from '@/features/settings'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import { resetDay, usd } from './format'
import { PER, SetBudget } from './SetBudget'

/** A budget for each part of Nexus, over everyone's calls to it. Hidden when there are none. */
export function ProductBudgets() {
  const products = useQuery({ queryKey: ['usage', 'product-budgets'], queryFn: () => call('products.budgets') })
  const [editing, setEditing] = useState<string | null>(null)
  if (products.data && !products.data.products.length && !products.data.failed.length) return null
  return (
    <Section title="Product budgets" anchor="product-budgets" foot="On top of the organization and per person budgets. The tightest one stops a call.">
      <Loaded query={products} what="the product budgets" rows={2}>
        {({ products, failed }) => (
          <>
            {products.map(({ product, capability, name, canManage, budget }) => {
              const key = `${product}/${capability}`
              const left = budget && budget.limitUsd - budget.spentUsd - budget.reservedUsd
              return (
                <div key={key} className="flex flex-col gap-2 py-3">
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
                    <span className="text-base leading-5 text-foreground">{name}</span>
                    {budget && left! <= 0 && <Badge tone="danger">Used up{budget.resetsAt && ` until ${resetDay(budget.resetsAt)}`}</Badge>}
                    {budget && left! > 0 && left! <= budget.limitUsd * 0.2 && <Badge tone="warning">Almost used up</Badge>}
                    <span className="ml-auto flex items-center gap-2">
                      <span className="text-sm text-muted-foreground tabular-nums">{budget ? `${usd(budget.spentUsd)} of ${usd(budget.limitUsd)} ${PER[budget.period]}` : 'No budget'}</span>
                      {canManage && editing !== key && (
                        <Button size="sm" aria-label={budget ? `Change the budget of ${name}` : `Set a budget for ${name}`} onClick={() => setEditing(key)}>
                          {budget ? 'Change' : 'Set'}
                        </Button>
                      )}
                    </span>
                  </div>
                  {editing === key && (
                    <SetBudget
                      name={name}
                      budget={budget ?? undefined}
                      who={`everyone's calls to ${name} reach it`}
                      queryKey={['usage', 'product-budgets']}
                      save={(amount, period) => call('products.setBudget', { product, capability, usd: amount, period })}
                      remove={budget ? () => call('products.setBudget', { product, capability, usd: null }) : undefined}
                      close={() => setEditing(null)}
                    />
                  )}
                </div>
              )
            })}
            {failed.length > 0 && <Note tone="warning">Couldn't load the budget of {failed.join(', ')}.</Note>}
          </>
        )}
      </Loaded>
    </Section>
  )
}
