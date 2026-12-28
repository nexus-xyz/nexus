import { expect, it } from 'vitest'
import { GatewayError } from '../gateway'
import type { Rest } from './api'
import org from './org'
import { lockOf } from './org/calls'

const locks = (...personalLocks: unknown[]) => ({ personalLocks })
const lockedBy = { userId: 'u_ana', name: ' Ana Souza ' }

it('reads which personal setting an organization locked, and who did', () => {
  expect(lockOf(locks({ setting: 'personalMemory', value: true, lockedBy }, { setting: 'localSessions', value: false, lockedBy }), 'localSessions')).toEqual({ by: 'Ana Souza', on: false })
  expect(lockOf(locks({ setting: 'localSessions', lockedBy }), 'localSessions')).toEqual({ by: 'Ana Souza' })
})
it('knows no lock without a name, or from a server that sends none', () => {
  for (const settings of [{}, null, { personalLocks: {} }, locks({ setting: 'localSessions', value: false }), locks({ setting: 'other', value: false, lockedBy })]) expect(lockOf(settings, 'localSessions')).toBeUndefined()
})

const install = (post: () => Promise<unknown>) => {
  const sent: unknown[] = []
  const rest = { post: (...all: unknown[]) => (sent.push(all), post()), get: async () => ({ configured: true, installUrl: 'https://github.example/old' }) }
  return { sent, answer: org['org.installGithub']!(undefined, rest as unknown as Rest) }
}

it('starts one trip to GitHub that ends in the app', async () => {
  const { sent, answer } = install(async () => ({ installUrl: 'https://github.example/new', connectsAccount: true }))
  expect(await answer).toEqual({ url: 'https://github.example/new', connects: true })
  expect(sent).toEqual([['/v1/github/installations/start', { return: 'app' }]])
})

it('takes the older link where Gateway has no such path, and any other refusal stays one', async () => {
  for (const status of [404, 405]) expect(await install(() => Promise.reject(new GatewayError('no', status, null, null))).answer).toEqual({ url: 'https://github.example/old', connects: false })
  await expect(install(() => Promise.reject(new GatewayError('Only owners and admins', 403, 'role_required', null))).answer).rejects.toThrow('Only owners and admins')
})

it('separates unavailable billing permissions from an empty list and changes one admin', async () => {
  const paths: string[] = []
  const rest = { get: async () => ({ managers: [] }), put: async (path: string) => paths.push(path), delete: async (path: string) => paths.push(path) } as unknown as Rest
  expect(await org['org.managers']!(undefined, rest)).toEqual([])
  expect(await org['org.managers']!(undefined, { get: async () => { throw new Error() } } as unknown as Rest)).toBeNull()
  for (const allow of [true, false]) await org['org.manager']!({ user: 'ana', allow }, rest)
  expect(paths).toEqual(['/v1/billing/managers/ana', '/v1/billing/managers/ana'])
})

it('distinguishes a forced off switch from a member choice', async () => {
  const company = (await import('./company')).default
  const sent: unknown[] = []
  const rest = { put: async (path: string, body: unknown) => sent.push([path, body]), delete: async (path: string) => sent.push([path]) } as unknown as Rest
  for (const value of [false, null]) await company['company.lock']!({ setting: 'personalMemory', value }, rest)
  const path = '/v1/orgs/settings/personal-locks/personalMemory'
  expect(sent).toEqual([[path, { value: false }], [path]])
})
