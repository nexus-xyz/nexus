import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import type { HostedApp } from '../apps'
import { list, num, obj, seg, str } from '../read'

const https = (value: unknown) => (URL.canParse(str(value)) && new URL(str(value)).protocol === 'https:' ? str(value) : '')
const app = (value: unknown): HostedApp => {
  const one = obj(value)
  return {
    id: str(one.id),
    name: str(one.name),
    url: https(one.url),
    state: str(one.state),
    deployedAt: str(one.deployedAt),
    cost30d: num(one.cost30d),
    costToDate: num(one.costToDate),
    costsAt: str(one.costUpdatedAt),
    cap: num(one.monthlyCapUsd) ?? 0,
    spent: num(one.monthSpendUsd) ?? 0,
    pauseAt: str(one.pauseAt),
    paused: str(one.pausedReason),
    creditPending: one.billingError === 'apps_billing_credit_pending',
  }
}
const none = (error: unknown) => {
  if (error instanceof GatewayError && error.status === 404) return null
  throw error
}

export default defineRest<'apps'>({
  'apps.list': (_, rest) => rest.get('/v1/apps').then((answer) => list(answer, 'apps').map(app).filter((one) => one.id), none),
  'apps.get': ({ id }, rest) => rest.get(`/v1/apps/${seg(id)}`).then(app, none),
  'apps.setCap': async ({ id, usd }, rest) => {
    try {
      return app(await rest.put(`/v1/apps/${seg(id)}/cap`, { monthlyCapUsd: usd }))
    } catch (error) {
      if (error instanceof GatewayError && error.code === 'role_required') throw new Error('Ask an owner or admin to set a cap this high.', { cause: error })
      throw error
    }
  },
  'apps.delete': async ({ id }, rest) => void (await rest.delete(`/v1/apps/${seg(id)}`)),
  'apps.claim': async ({ id }, rest) => {
    const answer = obj(await rest.post(`/v1/apps/${seg(id)}/claim`, {}))
    const url = https(answer.claimUrl)
    if (!url) throw new Error('Vercel sent no link. Try again.')
    return { url, expiresAt: str(answer.expiresAt) }
  },
})
