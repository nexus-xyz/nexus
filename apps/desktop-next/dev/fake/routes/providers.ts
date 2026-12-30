import { part, Refused, type Routes } from '../routes'

type Stored = { provider: string; last4: string; state: string; scope?: string; notice?: string }
const keys = (): Stored[] => [{ provider: 'openai', last4: 'x9Qp', state: 'valid' }]
const PROVIDERS = [
  { id: 'anthropic', name: 'Anthropic', models: 6, byok: true },
  { id: 'openai', name: 'OpenAI', models: 12, byok: true },
  { id: 'google', name: 'Google', models: 5, byok: true },
]
const perModel = { cacheReadShare: null, cacheWrite: { rule: 'model_rate' }, webSearchUsd: null }
const RATES: Record<string, object> = {
  anthropic: { rates: { cacheReadShare: 0.1, cacheWrite: { rule: 'multipliers', fiveMinutes: 1.25, oneHour: 2 }, webSearchUsd: '0.010000' }, apiHost: 'api.anthropic.com', serving: 'model_api' },
  openai: { rates: { cacheReadShare: 0.1, cacheWrite: { rule: 'model_rate' }, webSearchUsd: '0.010000' }, apiHost: 'api.openai.com', serving: 'model_api' },
  google: { rates: perModel, apiHost: 'generativelanguage.googleapis.com', serving: 'model_api' },
}
const providerOf = (body: unknown) => (body as { provider?: string }).provider
const secret = (body: unknown) => {
  const { key } = body as { key?: string }
  if (!key || key.length < 8) throw new Refused(422, 'bad_key', 'That does not look like an API key.')
  return key
}

export default {
  'GET /v1/providers': ({ world }) => {
    const stored = part(world, 'providerKeys', keys)
    const rule = (world.rest?.policy as { organization?: { providers?: { deny?: string[] } } } | undefined)?.organization?.providers?.deny ?? []
    return { data: PROVIDERS.map((p) => ({ ...p, ...RATES[p.id], status: p.id === 'google' ? 'inactive' : 'active', key: stored.find((k) => k.provider === p.id && k.state !== 'disabled')?.state ?? 'none', enabled: !rule.includes(p.id) })) }
  },
  'GET /v1/keys/providers': ({ world }) => ({ providers: part(world, 'providerKeys', keys) }),
  'POST /v1/keys/providers': ({ world, body }) => {
    const provider = providerOf(body)
    if (!PROVIDERS.some((p) => p.id === provider)) throw new Refused(422, 'bad_provider', 'No such provider.')
    const key = secret(body)
    const all = part(world, 'providerKeys', keys)
    const saved = { provider: provider!, last4: key.slice(-4), state: 'valid' }
    const at = all.findIndex((k) => k.provider === provider && !k.scope)
    if (at < 0) all.push(saved)
    else all[at] = saved
    return { providerKey: saved }
  },
  'POST /v1/keys/providers/:id/replace': ({ world, params, body }) => {
    const key = secret(body)
    const found = part(world, 'providerKeys', keys).find((k) => k.provider === params.id)
    if (!found) throw new Refused(404, 'not_found', 'There is no key to replace.')
    Object.assign(found, { last4: key.slice(-4), state: 'valid' })
    return { providerKey: found }
  },
  'POST /v1/keys/providers/:id/remove': ({ world, params }) => {
    const all = part(world, 'providerKeys', keys)
    const at = all.findIndex((k) => k.provider === params.id)
    if (at < 0) throw new Refused(404, 'not_found', 'There is no key to remove.')
    all.splice(at, 1)
  },
} satisfies Routes
