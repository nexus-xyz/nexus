import { expect, it } from 'vitest'
import { GatewayError } from './gateway'
import { OWN_CLOUD, readLogins, refusalOf } from './planLogins'
import devices from './rest/planDevices'
import { ownPage } from './webUrl'
import { Reconnect } from './nexus-kit/protocol/client/reconnect'

const read = (answer: unknown) => readLogins({ shared: async () => answer } as never)
const claude = { id: 'pln_1', maker: 'claude', label: 'ana@acme.test', state: 'ready' }

it('an organization with its own machines keeps logins, and an offer it does not know is none', async () => {
  const own = await read({ makers: [{ maker: 'claude', offer: 'own_cloud' }, { maker: 'chatgpt', offer: 'something_new' }], logins: [claude] })
  expect(own.offers).toEqual({ claude: 'own_cloud', codex: 'off' })
  expect(own.logins[0]).not.toHaveProperty('idle')
  expect(refusalOf(new GatewayError('no', 403, 'plan_login_own_cloud', null), 'claude')).toBe(OWN_CLOUD)
})
it('says where this device is allowed only while it is not', async () => {
  expect((await read({ makers: [], logins: [], confirmUrl: 'https://nexus.test/device' })).confirm).toBe('https://nexus.test/device')
  expect(await read({ makers: [], logins: [], confirmUrl: null })).not.toHaveProperty('confirm')
})
it('opens only a page of the own site, over https', () => {
  const site = 'https://nexus.test'
  expect(ownPage('https://nexus.test/device?org=a', site)).toBe('https://nexus.test/device?org=a')
  for (const other of ['http://nexus.test/device', 'https://nexus.test.evil.test/', 'https://evil.test/https://nexus.test', 'https://ana:x@nexus.test/', 'javascript:alert(1)', 'nonsense']) expect(ownPage(other, site)).toBeUndefined()
  expect(ownPage('http://evil.test/', 'http://evil.test')).toBeUndefined()
  expect(ownPage('http://localhost:3000/device', 'http://localhost:3000')).toBeDefined()
})
it('lists the allowed devices, which one asks, and every session on a plan', async () => {
  const answer = { devices: [{ id: 'tok_1', name: 'Mac', app: null, thisDevice: true, askedFrom: null, allowedAt: '2026-12-20T09:00:00Z', sessions: [{ id: 'cs_1', title: null }] }, { id: 'tok_2', allowedAt: null, sessions: [] }, { id: 'tok_3', thisDevice: false, allowedAt: '2026-12-20T09:00:00Z' }], sessions: [{ id: 'cs_1', title: null }, { id: 'cs_2', title: 'Docs' }] }
  const list = (value: unknown) => devices['planDevices.list']!(undefined, { get: async () => value } as never)
  expect(await list(answer)).toEqual({
    devices: [{ id: 'tok_1', name: 'Mac', app: undefined, here: true, allowedAt: '2026-12-20T09:00:00Z', sessions: [{ id: 'cs_1', title: undefined }] }, { id: 'tok_3', allowedAt: '2026-12-20T09:00:00Z', sessions: [] }],
    sessions: [{ id: 'cs_1', title: undefined }, { id: 'cs_2', title: 'Docs' }],
  })
  // A server from before them.
  expect(await list({ devices: [] })).toEqual({ devices: [], sessions: [] })
})
it('stops the sessions with a device, or alone, and says where a device is allowed', async () => {
  const sent: unknown[] = []
  const rest = { post: async (...args: unknown[]) => (sent.push(args), { stopped: ['cs_2'], failed: ['cs_1'] }) } as never
  expect(await devices['planDevices.remove']!({ id: 'tok/1', stopSessions: true }, rest)).toEqual({ stopped: ['cs_2'], failed: ['cs_1'] })
  expect(await devices['planDevices.stopSessions']!(undefined, rest)).toEqual({ stopped: ['cs_2'], failed: ['cs_1'] })
  expect(sent).toEqual([['/v1/plan-logins/devices/tok%2F1/remove', { stopSessions: true }], ['/v1/plan-logins/stop-sessions', {}]])
  const refused = { post: async () => Promise.reject(new GatewayError('server words', 403, 'plan_login_confirm_device', null)) } as never
  await expect(devices['planDevices.stopSessions']!(undefined, refused)).rejects.toMatchObject({ code: 'plan_login_confirm_device', message: expect.stringContaining('Allow this device in Nexus') })
})
it('a connection that the server closes with 1013 comes back, each time later', () => {
  const again = new Reconnect()
  const waits = Array.from({ length: 5 }, () => {
    again.accepted()
    again.wasUp(10)
    return again.after({ code: 1013 }, 1)!
  })
  expect(waits[0]).toBeGreaterThan(0)
  for (let at = 1; at < waits.length; at++) expect(waits[at]! > waits[at - 1]! || waits[at] === waits.at(-1)).toBe(true)
})
