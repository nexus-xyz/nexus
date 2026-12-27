import { describe, expect, it } from 'vitest'
import type { Rest } from './api'
import providers, { type ProviderList } from './providers'

const answers = (failing: string[]): Rest => {
  const get = async (path: string) => {
    if (failing.includes(path)) throw new Error('Gateway is down')
    if (path === '/v1/providers') return { data: [{ id: 'openai', name: 'OpenAI', models: 2, byok: true, key: 'none' }, { id: 'nexus', byok: false }] }
    return { providers: [] }
  }
  return { get } as unknown as Rest
}
const read = (failing: string[] = []) => providers['providers.list']!(undefined, answers(failing)) as Promise<ProviderList>

describe('providers', () => {
  it('says what it could not read, and guesses nothing about it', async () => {
    const got = await read(['/v1/keys/providers', '/v1/policies/organization'])
    expect(got.keysError).toBe('Gateway is down')
    expect(got.policyError).toBe('Gateway is down')
    // No `enabled` from Gateway: no switch, not "On".
    expect(got.providers.map((p) => [p.key, p.enabled])).toEqual([['none', undefined], ['nexus', undefined]])
  })

  it('fails as a whole without the providers', async () => {
    await expect(read(['/v1/providers'])).rejects.toThrow('Gateway is down')
  })
})
