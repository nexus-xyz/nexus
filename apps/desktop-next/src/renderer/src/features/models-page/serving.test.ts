import { expect, it } from 'vitest'
import type { Rest } from '@shared/rest/api'
import providers, { type Serving } from '@shared/rest/providers'
import { charges, inOrder } from './serving'

const read = (data: object[]) => providers['providers.serving']!(undefined, { get: async () => ({ data }) } as unknown as Rest) as Promise<Serving[]>

it('says what each one charges, and never guesses', async () => {
  const all = await read([
    { id: 'typesafe', name: 'TypeSafe', status: 'active', serving: 'decisions' },
    { id: 'anthropic', name: 'Anthropic', status: 'active', serving: 'model_api', apiHost: 'api.anthropic.com', rates: { cacheReadShare: 0.1, cacheWrite: { rule: 'multipliers', fiveMinutes: 1.25, oneHour: 2 }, webSearchUsd: '0.010000' } },
    { id: 'google', name: 'Google', status: 'inactive', rates: { cacheReadShare: null, cacheWrite: { rule: 'model_rate' }, webSearchUsd: null } },
    { id: 'odd', status: 'active', rates: { cacheReadShare: 0.1, cacheWrite: { rule: 'tiered' }, webSearchUsd: null } },
  ])
  const shown = inOrder(all).map((one) => [one.name, one.state, ...charges(one).map(([, value, note]) => `${value} ${note}`)])
  expect(shown).toEqual([
    ['Anthropic', 'active', "10% Of the model's input price", '1.25× / 2× Of the input price, for 5 minutes / 1 hour', '$10 For 1,000 searches'],
    ['Google', 'later', '– Each model has its own price', '– Each model has its own price', '– Not offered'],
    ['odd', 'active', "10% Of the model's input price", '– Not published', '– Not offered'],
    ['TypeSafe', 'decisions', '– Not published', '– Not published', '– Not published'],
  ])
})
