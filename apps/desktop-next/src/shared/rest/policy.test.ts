import { describe, expect, it } from 'vitest'
import type { Rest } from './api'
import policy from './policy'

describe('the model list', () => {
  it("reads each model's context size from Gateway's context_window", async () => {
    const rest = { get: async () => ({ data: [{ id: 'anthropic/a', context_window: 200000 }, { id: 'openai/b' }] }) } as unknown as Rest
    const models = (await policy['policy.models']!(undefined, rest)) as { context: number }[]
    expect(models.map((m) => m.context)).toEqual([200000, 0])
  })
})
