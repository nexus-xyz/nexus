import { expect, it, vi } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest, RestApi } from './api'
import handlers from './apps/calls'

const call = <M extends keyof RestApi>(name: M, params: RestApi[M]['params'], some: object) => handlers[name]!(params, some as unknown as Rest) as Promise<RestApi[M]['result']>
const refuse = (status: number, code: string) => vi.fn(() => Promise.reject(new GatewayError('No.', status, code, null)))

it('reads an app, and never an address that is not https', async () => {
  const answer = { apps: [{ id: 'app_1', name: 'docs', url: 'https://docs.example', state: 'READY', monthlyCapUsd: '10', monthSpendUsd: '1.5', cost30d: '2.25', pausedReason: null }, { id: 'app_2', name: 'odd', url: 'javascript:alert(1)' }, { name: 'no id' }] }
  const apps = await call('apps.list', undefined, { get: () => Promise.resolve(answer) })
  expect(apps?.map(({ id, url, cap, spent, cost30d, paused }) => ({ id, url, cap, spent, cost30d, paused }))).toEqual([
    { id: 'app_1', url: 'https://docs.example', cap: 10, spent: 1.5, cost30d: 2.25, paused: '' },
    { id: 'app_2', url: '', cap: 0, spent: 0, cost30d: undefined, paused: '' },
  ])
})
it('tells apps that are off, and one that is gone, from a failure', async () => {
  expect(await call('apps.list', undefined, { get: refuse(404, 'apps_off') })).toBeNull()
  expect(await call('apps.get', { id: 'app_1' }, { get: refuse(404, 'not_found') })).toBeNull()
  await expect(call('apps.list', undefined, { get: refuse(503, 'apps_unavailable') })).rejects.toThrow('No.')
})
it('says who may set a high cap', async () => {
  await expect(call('apps.setCap', { id: 'app_1', usd: '50' }, { put: refuse(403, 'role_required') })).rejects.toThrow('Ask an owner or admin')
})
it('gives a link to claim only when it is one', async () => {
  const claim = (claimUrl: string) => call('apps.claim', { id: 'app_1' }, { post: () => Promise.resolve({ claimUrl, expiresAt: '2026-12-30T00:00:00Z' }) })
  expect((await claim('https://vercel.com/claim-deployment?code=x')).url).toContain('code=x')
  await expect(claim('')).rejects.toThrow('no link')
})
