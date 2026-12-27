import { defineRest } from '../api'
import { list, num, obj, seg, str, strings } from '../read'
import type { ProviderKey, Serving } from '../providers'

export default defineRest<'providers'>({
  'providers.list': async (_p, rest) => {
    const failed = (error: unknown) => ({ error: (error as Error).message || 'No answer' })
    const [providers, keys, policy] = await Promise.all([
      rest.get('/v1/providers'),
      rest.get('/v1/keys/providers').then((value) => ({ value, error: '' }), failed),
      rest.get('/v1/policies/organization').then(() => ({ error: '' }), failed),
    ])
    // A team's or a person's key has a scope; only the organization's own shows here.
    const stored = 'value' in keys ? list(obj(keys.value).providers).filter((k) => !k.scope) : []
    return {
      keysError: keys.error,
      policyError: policy.error,
      providers: list(providers, 'data').flatMap((p) => {
        const id = str(p.id)
        if (!id) return []
        const own = stored.find((k) => str(k.provider) === id)
        const state: ProviderKey = p.byok !== true ? 'nexus' : str(own?.state) === 'disabled' ? 'disabled' : str(p.key) === 'valid' ? 'own' : str(p.key) === 'rejected' ? 'rejected' : 'none'
        return [{ id, name: str(p.name) || id, active: str(p.status) === 'active', models: num(p.models) ?? 0, key: state, keyLast4: str(own?.last4), keyNotice: str(own?.notice), enabled: typeof p.enabled === 'boolean' ? p.enabled : undefined }]
      }),
    }
  },
  'providers.serving': async (_p, rest) =>
    list(await rest.get('/v1/providers'), 'data').flatMap((p): Serving[] => {
      const id = str(p.id)
      if (!id) return []
      const rates = p.rates ? obj(p.rates) : undefined
      const write = obj(rates?.cacheWrite)
      const [fiveMinutes, oneHour] = [num(write.fiveMinutes), num(write.oneHour)]
      return [
        {
          id,
          name: str(p.name) || id,
          state: p.serving === 'decisions' ? 'decisions' : p.status === 'active' ? 'active' : 'later',
          host: str(p.apiHost),
          cacheRead: rates && (num(rates.cacheReadShare) ?? null),
          cacheWrite: write.rule === 'model_rate' ? 'model' : write.rule === 'multipliers' && fiveMinutes !== undefined && oneHour !== undefined ? { fiveMinutes, oneHour } : undefined,
          searchUsd: rates && (num(rates.webSearchUsd) ?? null),
        },
      ]
    }),
  'providers.enable': async ({ id, on }, rest) => {
    const rule = obj(obj(await rest.get('/v1/policies/organization')).rule)
    const providers = obj(rule.providers)
    const [allow, deny] = [strings(providers.allow), strings(providers.deny).filter((one) => one !== id)]
    const next: Record<string, unknown> = {}
    // An allow-list is only added to: emptying it would allow every provider.
    if (allow.length) next.allow = on ? [...new Set([...allow, id])] : allow
    if (!on) deny.push(id)
    if (deny.length) next.deny = deny
    await rest.put('/v1/policies/organization', { ...rule, providers: next })
  },
  'providers.setKey': async ({ id, key, replace }, rest) => void (await rest.post(replace ? `/v1/keys/providers/${seg(id)}/replace` : '/v1/keys/providers', replace ? { key } : { provider: id, key })),
  'providers.removeKey': async ({ id }, rest) => void (await rest.post(`/v1/keys/providers/${seg(id)}/remove`, {})),
})
