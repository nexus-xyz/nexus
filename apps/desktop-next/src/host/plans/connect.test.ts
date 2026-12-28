import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, beforeEach, expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'
import { Gateway } from '@shared/gateway'
import routes from '../../../dev/fake/routes/planLogins'
import { Refused, type Request, type Routes } from '../../../dev/fake/routes'

// ChatGPT's login is with the server, and Claude's stays in this computer's keychain. Against the fake's routes.

const home = mkdtempSync(join(tmpdir(), 'nexus-logins-'))
for (const name of ['HOME', 'APPDATA', 'XDG_CONFIG_HOME', 'NEXUS_DESKTOP_DATA_DIR']) vi.stubEnv(name, home)
afterAll(() => rmSync(home, { recursive: true, force: true }))
const opened: unknown[] = []
vi.mock('../log', () => ({ log: (_: string, message: string) => opened.push(message), toMain: (message: unknown) => opened.push(message) }))
const { Plans } = await import('./index')
const { memoryKeychain } = await import('./keychain')
const { PlanToken } = await import('@shared/planToken')
const { configDir } = await import('../paths')

const SECRET = ['sk-ant', 'oat01', 'test'.repeat(12)].join('-')
const MAX = { agent: 'claude', account: '', email: 'ana@acme.test', plan: 'Claude Max' }
let world: Request['world']
let sent: { path: string; body: string; init: RequestInit }[]
let down: number | { status: number; code: string } | undefined
let views: PlansView[]
const maker = (offers: object) => ((world as { rest?: object }).rest = { planLogins: offers })
const CHATGPT = { id: 'pln_1', maker: 'chatgpt', email: 'ana@acme.test', label: null, plan: 'plus', state: 'ready', connectedAt: '' }
const logins = () => (world.rest!.planLogins as { logins: { id: string; email: string | null; state: string }[] }).logins
beforeEach(() => {
  world = {} as never
  sent = []
  views = []
  opened.length = 0
  down = undefined
  rmSync(join(configDir(), 'plans.json'), { force: true })
  vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
    const { pathname } = new URL(url)
    sent.push({ path: `${init.method} ${pathname}`, body: String(init.body ?? ''), init })
    if (down === 0) throw new TypeError('fetch failed')
    if (down) return new Response(JSON.stringify({ error: { code: typeof down === 'number' ? 'x' : down.code, message: `no ${String(init.body)}` } }), { status: typeof down === 'number' ? down : down.status })
    for (const [key, answer] of Object.entries(routes as Routes)) {
      const [method, path] = key.split(' ') as [string, string]
      const match = method === init.method && new RegExp(`^${path.replace(/:(\w+)/g, '(?<$1>[^/]+)')}$`).exec(pathname)
      if (!match) continue
      try {
        return new Response(JSON.stringify(answer({ world, headers: {}, params: { ...match.groups }, body: init.body ? JSON.parse(String(init.body)) : undefined } as never) ?? null), { status: 200 })
      } catch (error) {
        if (error instanceof Refused) return new Response(JSON.stringify({ error: { code: error.code, message: error.message } }), { status: error.status })
        throw error
      }
    }
    return new Response('{}', { status: 404 })
  })
})
const gatewayAt = (base: string) => new Gateway({ base, token: 'nexus-token', client: 'test' })
const signedIn = (base = 'https://a.test', org = 'acme') => ({ account: { gateway: base, user: 'u_ana', org }, gateway: gatewayAt(base) }) as never as ConstructorParameters<typeof Plans>[0]
function make(auth = signedIn(), keys = memoryKeychain(), every = 5) {
  const approve = () => ({ ended: Promise.resolve({ kind: 'approved' as const, token: PlanToken.of(SECRET)! }), cancel() {} })
  return { keys, plans: new Plans(auth, (view) => views.push(structuredClone(view)), { keys, program: async () => '/claude', approve, every }) }
}
const over = (plans: InstanceType<typeof Plans>) => vi.waitFor(() => expect(plans.view.approving.filter(({ state }) => state !== 'failed')).toEqual([]))
const withToken = () => sent.filter(({ body }) => body.includes(SECRET))

it.each([['takes it from the person’s apps', { claude: 'on' }], ['knows no plan logins', undefined], ['has machines of its own', { claude: 'own_cloud' }]])('a Claude login stays in the keychain, where the server %s', async (_, offers) => {
  if (offers) maker(offers)
  const { plans, keys } = make()
  await plans.settle()
  await plans.approve(MAX)
  await over(plans)
  expect(plans.view.approvals).toMatchObject([{ agent: 'claude', email: 'ana@acme.test', account: '', kept: 'computer' }])
  expect(plans.view.approvals[0]).not.toHaveProperty('idle')
  expect(await keys.get(plans.view.approvals[0]!.id)).toBeDefined()
  expect([withToken(), sent.filter(({ path }) => path.startsWith('POST'))]).toEqual([[], []])
  expect(JSON.stringify([views, opened]) + readFileSync(join(configDir(), 'plans.json'), 'utf8')).not.toContain(SECRET)
})
it('connecting the same account again replaces it, another one is beside it, and a disconnect deletes it', async () => {
  maker({ claude: 'on' })
  const { plans, keys } = make()
  await plans.settle()
  for (const asked of [MAX, MAX, { ...MAX, account: 'a_2', email: 'ana@home.test' }]) {
    await plans.approve(asked)
    await over(plans)
  }
  expect(plans.view.approvals.map(({ email }) => email)).toEqual(['ana@acme.test', 'ana@home.test'])
  const [first, second] = plans.view.approvals.map(({ id }) => id) as [string, string]
  await plans.forget(first)
  expect(await keys.get(first)).toBeUndefined()
  expect(plans.view.approvals).toMatchObject([{ email: 'ana@home.test' }])
  await plans.signedOut()
  expect(await keys.get(second)).toBeUndefined()
  expect(existsSync(join(configDir(), 'plans.json'))).toBe(false)
})
it('an organization that allows no plans is said before anything is asked', async () => {
  maker({ claude: 'organization' })
  const { plans } = make()
  await plans.settle()
  await expect(plans.approve(MAX)).rejects.toThrow("doesn't allow")
})
it('a server that wants the person to sign in once more is asked nothing, and forgets nothing', async () => {
  maker({ claude: 'on', logins: [CHATGPT] })
  const { plans } = make()
  await plans.settle()
  down = { status: 403, code: 'sign_in_required' }
  const old = make(signedIn(), memoryKeychain()).plans
  await old.settle()
  expect(old.view).toMatchObject({ signInAgain: true, offers: {} })
  await expect(old.approve(MAX)).rejects.toThrow('Sign in to Nexus again')
  expect(withToken()).toEqual([])
  // The new sign-in is another Gateway client.
  down = undefined
  const next = make(signedIn(), memoryKeychain()).plans
  await next.settle()
  expect(next.view.signInAgain).toBeUndefined()
  expect(next.view.approvals).toMatchObject([{ id: 'pln_1' }])
})
it('with every maker off nothing is connected, and what is there can still be disconnected', async () => {
  maker({ claude: 'off', chatgpt: 'off', logins: [CHATGPT] })
  const { plans } = make()
  await plans.settle()
  expect(plans.view).toMatchObject({ offers: { claude: 'off', codex: 'off' }, approvals: [{ id: 'pln_1', idle: 'off' }] })
  for (const asked of [MAX, { agent: 'codex', account: '' }]) await expect(plans.approve(asked)).rejects.toThrow("aren't available in the cloud")
  expect(withToken()).toEqual([])
  await plans.forget('pln_1')
  expect([logins(), plans.view.approvals]).toEqual([[], []])
})
it('a server whose place for logins is broken does not say that there are none', async () => {
  maker({ claude: 'on', chatgpt: 'on', logins: [CHATGPT] })
  const { plans } = make()
  await plans.settle()
  down = { status: 503, code: 'not_configured' }
  const later = make().plans
  await later.settle()
  expect(later.view).toMatchObject({ unread: true, approvals: [{ email: 'ana@acme.test', kept: 'server' }] })
  await plans.approve({ agent: 'codex', account: '' })
  await vi.waitFor(() => expect(plans.view.approving[0]).toMatchObject({ state: 'failed', why: expect.stringContaining('a problem on its servers') }))
})
it('a server that keeps no logins at all is no error', async () => {
  down = { status: 403, code: 'plan_logins_off' }
  const { plans } = make()
  await plans.settle()
  expect(plans.view).toMatchObject({ offers: {}, approvals: [] })
  expect(plans.view.unread).toBeUndefined()
})
it('ChatGPT: too many open sign-ins say to try again in a few seconds', async () => {
  maker({ chatgpt: 'on' })
  const { plans } = make()
  await plans.settle()
  down = { status: 429, code: 'plan_login_busy' }
  await plans.approve({ agent: 'codex', account: '' })
  await vi.waitFor(() => expect(plans.view.approving[0]).toMatchObject({ state: 'failed', why: expect.stringContaining('Try again in a few seconds') }))
})
it('another organization has its own logins', async () => {
  maker({ chatgpt: 'on', logins: [CHATGPT] })
  const auth = signedIn()
  const { plans } = make(auth)
  await plans.settle()
  expect(plans.view.approvals).toHaveLength(1)
  maker({ chatgpt: 'on' })
  Object.assign(auth, signedIn('https://a.test', 'other'))
  await plans.settle()
  expect(plans.view.approvals).toEqual([])
})
it('ChatGPT: a code of the server’s, and this computer never has the login', async () => {
  maker({ chatgpt: 'on' })
  const { plans } = make()
  await plans.settle()
  await plans.approve({ agent: 'codex', account: '', email: 'ana@acme.com' })
  await vi.waitFor(() => expect(plans.view.approvals).toHaveLength(1))
  await over(plans)
  expect(views.some(({ approving }) => approving[0]?.code === 'NEXS-0420')).toBe(true)
  expect(opened).toContainEqual({ kind: 'open-external', url: 'https://auth.openai.com/codex/device' })
  expect(plans.view.approvals).toMatchObject([{ agent: 'codex', email: 'ana@acme.com', kept: 'server' }])
})
it('ChatGPT: a cancel ends the sign-in at the server', async () => {
  maker({ chatgpt: 'on' })
  const { plans } = make(signedIn(), memoryKeychain(), 60_000)
  await plans.settle()
  await plans.approve({ agent: 'codex', account: '' })
  await vi.waitFor(() => expect(plans.view.approving[0]?.state).toBe('waiting'))
  plans.cancel('codex')
  await vi.waitFor(() => expect(sent.map(({ path }) => path)).toContain('DELETE /v1/plan-logins/attempts/pla_1'))
  expect(plans.view).toMatchObject({ approving: [], approvals: [] })
})

it('starts no approval while this device has no yes, and reads the list again when asked', async () => {
  maker({ claude: 'on', confirm: true })
  const { plans } = make()
  await plans.look()
  await plans.settle()
  expect(plans.view.confirm).toMatch(/\/device\/plan-logins/)
  await expect(plans.approve(MAX)).rejects.toThrow('Allow this device in Nexus first')
  ;(world.rest!.planLogins as { confirm: boolean }).confirm = false
  expect(await plans.readAgain()).not.toHaveProperty('confirm')
})
