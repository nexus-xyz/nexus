import { createDecipheriv, createHmac, createPublicKey, diffieHellman, generateKeyPairSync, type KeyObject } from 'node:crypto'
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'
import { Gateway } from '@shared/gateway'

// A person connects Claude once. Each cloud session of theirs then runs on it, with no new sign-in, and after a disconnect
// nothing of it is left. The server here carries what it is given, and each machine has a key of its own, as in Nexus.

const home = mkdtempSync(join(tmpdir(), 'nexus-once-'))
for (const name of ['HOME', 'APPDATA', 'XDG_CONFIG_HOME', 'NEXUS_DESKTOP_DATA_DIR']) vi.stubEnv(name, home)
afterAll(() => rmSync(home, { recursive: true, force: true }))
const said: string[] = []
vi.mock('../log', () => ({ log: (...words: unknown[]) => said.push(JSON.stringify(words)), toMain: () => {} }))
const { Plans } = await import('./index')
const { memoryKeychain } = await import('./keychain')
const { PlanToken } = await import('@shared/planToken')
const { configDir } = await import('../paths')

const SECRET = ['sk-ant', 'oat01', 'test'.repeat(12)].join('-')
const soon = (what: () => unknown) => vi.waitFor(what, 15_000)
const quiet = () => new Promise((resolve) => setTimeout(resolve, 60))

/** What a machine's host does with `sealed` (nexus-client's e2e.rs), written with node's own functions. */
function opened(machine: string, own: { privateKey: KeyObject; publicKey: KeyObject }, sealed: string): string {
  const mac = (key: Buffer, ...data: (Buffer | string)[]) => createHmac('sha256', key).update(Buffer.concat(data.map((one) => Buffer.from(one as never)))).digest()
  const all = Buffer.from(sealed, 'base64url')
  const enc = all.subarray(0, 32)
  const dh = diffieHellman({ privateKey: own.privateKey, publicKey: createPublicKey({ key: { kty: 'OKP', crv: 'X25519', x: enc.toString('base64url') }, format: 'jwk' }) })
  const [kem, suite, none] = [Buffer.from('KEM\x00\x20', 'latin1'), Buffer.from('HPKE\x00\x20\x00\x01\x00\x02', 'latin1'), Buffer.alloc(0)]
  const expand = (id: Buffer, prk: Buffer, label: string, info: Buffer, size: number) => mac(prk, Buffer.from([0, size]), 'HPKE-v1', id, label, info, Buffer.from([1])).subarray(0, size)
  const agreed = expand(kem, mac(none, 'HPKE-v1', kem, 'eae_prk', dh), 'shared_secret', Buffer.concat([enc, Buffer.from(publicOf(own), 'base64url')]), 32)
  const field = (text: string) => Buffer.concat([Buffer.from([0, text.length]), Buffer.from(text)])
  const context = Buffer.concat([Buffer.from([0]), mac(none, 'HPKE-v1', suite, 'psk_id_hash'), mac(none, 'HPKE-v1', suite, 'info_hash', field('nexus-plan-login-v1'), field(machine))])
  const secret = mac(agreed, 'HPKE-v1', suite, 'secret')
  const cipher = createDecipheriv('aes-256-gcm', expand(suite, secret, 'key', context, 32), expand(suite, secret, 'base_nonce', context, 12))
  cipher.setAuthTag(all.subarray(-16))
  return Buffer.concat([cipher.update(all.subarray(32, -16)), cipher.final()]).toString()
}
const publicOf = ({ publicKey }: { publicKey: KeyObject }) => publicKey.export({ format: 'jwk' }).x!

it('Claude is connected once, runs every cloud session after that, and a disconnect leaves nothing', async () => {
  const machines = new Map<string, { id: string; own: ReturnType<typeof pair>; login?: string }>()
  const pair = () => generateKeyPairSync('x25519')
  const start = (session: string) => machines.set(session, { id: `cm_${session}`, own: pair() })
  const asked: string[] = []
  let away = true
  vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
    const { pathname } = new URL(url)
    asked.push(`${init.method} ${pathname} ${String(init.body ?? '')}`)
    const answer = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status })
    if (pathname === '/v1/cloud/machines') return answer({ machines: [...machines].map(([sessionId, { id }]) => ({ id, sessionId, state: 'ready', hostOnline: true, provider: 'boat' })) })
    if (pathname === '/v1/plan-logins/device' && init.method === 'DELETE') {
      if (away) return answer({ error: { code: 'not_configured', message: 'no' } }, 503)
      // Gateway's `gone_from_device`: each machine of the person's sessions on it ends its agent and drops the login.
      for (const one of machines.values()) delete one.login
      return new Response(null, { status: 204 })
    }
    if (pathname === '/v1/plan-logins') return answer({ makers: [{ maker: 'claude', offer: 'on' }], logins: [] })
    const [, session, machine] = /^\/v1\/sessions\/(\w+)\/plan-login(\/machine)?$/.exec(pathname) ?? []
    const one = session && machines.get(session)
    if (!one) return answer({ error: { code: 'not_found', message: 'no' } }, 404)
    if (!machine) return answer({ loginId: 'device', canChange: false })
    if (init.method === 'GET') return answer({ machine: one.id, key: publicOf(one.own), wanted: !one.login })
    one.login = opened(one.id, one.own, (JSON.parse(String(init.body)) as { sealed: string }).sealed)
    return answer({})
  })
  const base = 'https://a.test'
  const keys = memoryKeychain()
  const views: PlansView[] = []
  const approve = vi.fn(() => ({ ended: Promise.resolve({ kind: 'approved' as const, token: PlanToken.of(SECRET)! }), cancel() {} }))
  const auth = { account: { gateway: base, user: 'u_ana', org: 'acme' }, gateway: new Gateway({ base, token: 'nexus-token', client: 'test' }) }
  const plans = new Plans(auth as never, (view) => views.push(structuredClone(view)), { keys, program: async () => '/claude', approve, every: 5 })
  await plans.settle()

  await plans.approve({ agent: 'claude', account: '', email: 'ana@acme.test', plan: 'Claude Max' })
  await soon(() => expect(plans.view.approvals).toHaveLength(1))
  const { id } = plans.view.approvals[0]!
  for (const session of ['one', 'two']) {
    start(session)
    await plans.runs(session, id)
    await soon(() => expect(machines.get(session)!.login).toBe(SECRET))
  }
  expect(approve).toHaveBeenCalledTimes(1)
  // The two seals differ, and neither machine opens the other's.
  const [first, second] = asked.flatMap((line) => /"sealed":"([^"]+)"/.exec(line)?.[1] ?? [])
  expect(first).not.toBe(second)
  expect(() => opened('cm_two', machines.get('two')!.own, first!)).toThrow()

  // Not told yet: the token is gone from here, and the plan stays in the list to disconnect once more.
  await expect(plans.forget(id)).rejects.toThrow()
  expect(await keys.get(id)).toBeUndefined()
  expect(plans.view.approvals).toHaveLength(1)
  away = false
  await plans.forget(id)
  expect([...machines.values()].map(({ login }) => login)).toEqual([undefined, undefined])
  expect(await keys.get(id)).toBeUndefined()
  expect(plans.view.approvals).toEqual([])
  // A session that starts, or wakes, gets nothing any more.
  start('three')
  for (const session of ['one', 'three']) await plans.give(session, true)
  await quiet()
  expect([...machines.values()].map(({ login }) => login)).toEqual([undefined, undefined, undefined])
  const file = join(configDir(), 'plans.json')
  expect(JSON.stringify([asked, views, said]) + (existsSync(file) ? readFileSync(file, 'utf8') : '')).not.toMatch(/sk-ant|oat01/)
})
