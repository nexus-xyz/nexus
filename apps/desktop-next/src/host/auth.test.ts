import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync } from 'node:fs'
import { get } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { AuthState } from '@shared/contract'

// Signing in and changing the organization, with a Gateway that fails or answers late.

const stored = new Map<string, string>()
/** Each organization's sign-in, by `<gateway>#<org>`. */
const orgTokens = new Map<string, string>()
/** Nothing can be kept. */
let full = false
const deleted: string[] = []
const toMain = vi.hoisted(() => vi.fn<(message: { kind: string; url?: string }) => void>())
vi.mock('./log', () => ({ toMain, log() {} }))
vi.mock('./tokens', () => ({
  getToken: async (gateway: string) => stored.get(gateway) ?? null,
  setToken: async (gateway: string, token: string) => {
    if (full) throw new Error('no place for it')
    stored.set(gateway, token)
  },
  deleteToken: async (gateway: string) => (deleted.push(gateway), void stored.delete(gateway)),
  getOrgToken: async (gateway: string, org: string) => orgTokens.get(`${gateway}#${org}`) ?? null,
  setOrgToken: async (gateway: string, org: string, token: string) => void orgTokens.set(`${gateway}#${org}`, token),
  deleteOrgToken: async (gateway: string, org: string) => void orgTokens.delete(`${gateway}#${org}`),
  takeOrgTokens: async (gateway: string) => {
    const mine = [...orgTokens].filter(([key]) => key.startsWith(`${gateway}#`))
    for (const [key] of mine) orgTokens.delete(key)
    return mine.map(([, token]) => token)
  },
}))
const home = mkdtempSync(join(tmpdir(), 'nexus-auth-'))
vi.stubEnv('HOME', home)
vi.stubEnv('NEXUS_API_KEY', undefined)
vi.stubEnv('XDG_CONFIG_HOME', '')
vi.stubEnv('APPDATA', home)
afterAll(() => rmSync(home, { recursive: true, force: true }))
const { Auth, signInUrl } = await import('./auth')
const { keepWithout } = await import('./lastAccount')
const { configDir } = await import('./paths')
const { gatewayUrl } = await import('./settings')
const BASE = gatewayUrl()

type Answer = [status: number, body: unknown] | 'offline'
let gateway: (path: string, token: string, body: Record<string, string>) => Answer | Promise<Answer>
const calls: string[] = []
beforeEach(() => {
  stored.clear()
  orgTokens.clear()
  keepWithout(undefined)
  rmSync(join(configDir(), 'last-organization.json'), { force: true })
  calls.length = deleted.length = 0
  vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
    const token = new Headers(init.headers).get('authorization')?.replace('Bearer ', '') ?? ''
    const path = new URL(url).pathname
    calls.push(`${token} ${path}`)
    const answer = await gateway(path, token, init.body ? (JSON.parse(String(init.body)) as Record<string, string>) : {})
    if (answer === 'offline') throw new TypeError('fetch failed')
    return new Response(JSON.stringify(answer[1]), { status: answer[0], headers: { 'content-type': 'application/json' } })
  })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})
const orgOf = (state: AuthState) => (state.status === 'signed-in' ? state.account.org : state.status)
const me = (org: string): Answer => [200, { tenant: { id: org }, user: { id: 'u', email: 'ana@example.test' } }]

async function inA() {
  stored.set(BASE, 'A')
  gateway = () => me('org-a')
  const auth = new Auth('test')
  await auth.restore()
  return auth
}

it('stays in the organization it shows when the new one cannot be read', async () => {
  const auth = await inA()
  gateway = (path) => (path === '/v1/orgs/switch' ? [200, { token: 'B' }] : 'offline')
  await expect(auth.switchOrg('org-b')).rejects.toThrow()
  await auth.gateway.get('/v1/later').catch(() => {})
  expect(calls.at(-1)).toBe('A /v1/later')
  expect(orgOf(auth.state())).toBe('org-a')
  expect(stored.get(BASE)).toBe('A')

  gateway = (path, token) => (path === '/v1/orgs/switch' ? [200, { token: 'B' }] : me(token === 'B' ? 'org-b' : 'org-a'))
  await auth.switchOrg('org-b')
  expect([orgOf(auth.state()), auth.gateway.token, stored.get(BASE)]).toEqual(['org-b', 'B', 'B'])
})

it('goes back to the organization that was open here, for the same person only', async () => {
  vi.useFakeTimers()
  let member = true
  const signsIn = async (auth: InstanceType<typeof Auth>, person: string) => {
    // The browser has org-b open.
    gateway = (path, token, body) => {
      if (path === '/v1/auth/device') return [200, { device_code: 'd', user_code: 'X', interval: 5, expires_in: 900 }]
      if (path === '/v1/auth/token') return [200, { access_token: 'browser' }]
      if (path === '/v1/orgs/switch') return member ? [200, { token: `in-${body.org}` }] : [403, {}]
      return [200, { tenant: { id: token.startsWith('in-') ? token.slice(3) : 'org-b' }, user: { id: person } }]
    }
    const done = auth.signIn().then(orgOf)
    await vi.advanceTimersByTimeAsync(6_000)
    return done
  }
  const auth = await inA()
  expect(await signsIn(auth, 'u')).toBe('org-a')
  expect(stored.get(BASE)).toBe('in-org-a')
  await auth.signOut()
  expect(await signsIn(auth, 'u')).toBe('org-a')
  // They are no longer in it: the browser's, and no error.
  member = false
  expect(await signsIn(auth, 'u')).toBe('org-b')
  member = true
  await inA()
  expect(await signsIn(auth, 'somebody-else')).toBe('org-b')
})

/** Gateway as it is: each switch makes a new token, and the ones before stay good. */
function switching(revoked = new Set<string>()) {
  let made = 0
  const orgs = new Map([['A', 'org-a']])
  gateway = (path, token, body) => {
    if (revoked.has(token)) return [401, {}]
    if (path === '/v1/orgs/switch') {
      const fresh = `T${++made}`
      orgs.set(fresh, body.org!)
      return [200, { token: fresh }]
    }
    return path === '/v1/auth/logout' ? [200, {}] : me(orgs.get(token) ?? 'org-a')
  }
}
const switches = () => calls.filter((call) => call.endsWith(' /v1/orgs/switch')).length

it('a switch back takes the sign-in of that organization again, so its agents keep their tools', async () => {
  const auth = await inA()
  switching()
  await auth.switchOrg('org-b')
  await auth.switchOrg('org-a')
  expect([orgOf(auth.state()), auth.gateway.token, stored.get(BASE)]).toEqual(['org-a', 'A', 'A'])
  await auth.switchOrg('org-b')
  expect([orgOf(auth.state()), auth.gateway.token, switches()]).toEqual(['org-b', 'T1', 1])
})

it('a kept sign-in that Gateway no longer takes is dropped, and the switch gets a new one', async () => {
  const auth = await inA()
  const revoked = new Set<string>()
  switching(revoked)
  await auth.switchOrg('org-b')
  revoked.add('A')
  await auth.switchOrg('org-a')
  expect([orgOf(auth.state()), auth.gateway.token, orgTokens.get(`${BASE}#org-a`)]).toEqual(['org-a', 'T2', 'T2'])
})

it('a sign-out ends the sign-in of every organization, at Gateway and here', async () => {
  const auth = await inA()
  switching()
  await auth.switchOrg('org-b')
  await auth.signOut()
  expect(calls.filter((call) => call.endsWith(' /v1/auth/logout')).sort()).toEqual(['A /v1/auth/logout', 'T1 /v1/auth/logout'])
  expect(orgTokens.size).toBe(0)
})

it('uses a key for nothing before it knows whose it is', async () => {
  const auth = await inA()
  let during = ''
  gateway = async (path, token) => {
    // Who is signed in may still be asking for something.
    if (token !== 'a-wrong-key') return me('org-a')
    if (path === '/v1/tenants/me') during = auth.gateway.token!
    return [401, {}]
  }
  await expect(auth.useKey('a-wrong-key')).rejects.toThrow(/doesn't work/)
  expect(during).toBe('A')
  expect(orgOf(auth.state())).toBe('org-a')
})

it('leaves a cancelled sign-in dead when the next one starts', async () => {
  vi.useFakeTimers()
  let codes = 0
  const approved = new Set<string>()
  gateway = (path, token, body) => {
    if (path === '/v1/auth/device') return [200, { device_code: `d${++codes}`, user_code: 'X', interval: 5, expires_in: 900 }]
    if (path === '/v1/auth/token') return approved.has(body.device_code!) ? [200, { access_token: `t-${body.device_code}` }] : [400, { error: 'authorization_pending' }]
    return me(token === 't-d1' ? 'org-old' : 'org-new')
  }
  const auth = new Auth('test')
  const first = auth.signIn().then(orgOf, (error: Error) => error.message)
  await vi.advanceTimersByTimeAsync(1_000)
  auth.cancel()
  const second = auth.signIn().then(orgOf)
  await vi.advanceTimersByTimeAsync(5_000)
  approved.add('d2')
  await vi.advanceTimersByTimeAsync(6_000)
  expect(await second).toBe('org-new')
  approved.add('d1')
  await vi.advanceTimersByTimeAsync(30_000)
  expect(await first).toBe('Sign-in cancelled.')
  expect([orgOf(auth.state()), stored.get(BASE)]).toEqual(['org-new', 't-d2'])
})

const FACT = { desktopSignIn: { authorize: '/authorize', redirectPath: '/auth/callback' } }
/** The browser comes back to the app: where it is sent, or why not. */
const comesBack = (url: string) => new Promise<string>((done) => get(url, { agent: false }, (response) => (response.resume(), done(response.headers.location ?? String(response.statusCode)))).on('error', () => done('nobody there')))
/** The page that the app opened, once it did, and the answer that the website gives to it. */
async function opened() {
  const url = await vi.waitFor(() => new URL(toMain.mock.calls.find(([message]) => message.kind === 'open-external')![0].url!))
  const back = new URL(url.searchParams.get('redirect_uri')!)
  back.search = new URLSearchParams({ code: 'nxa_one', state: url.searchParams.get('state')! }).toString()
  return { url, back: back.href }
}

it('signs in through the browser with no code to type, where Gateway says that it can', async () => {
  toMain.mockClear()
  let asked: Record<string, string> = {}
  gateway = (path, _token, body) => (path === '/' ? [200, FACT] : path === '/v1/auth/token' ? ((asked = body), [200, { access_token: 'new' }]) : me('org-a'))
  const auth = new Auth('test')
  const shown = vi.fn()
  auth.device = shown
  const signedIn = auth.signIn('email')
  const { url, back } = await opened()
  expect(url.href.startsWith(`${BASE}/authorize?`)).toBe(true)
  expect(Object.fromEntries(url.searchParams)).toMatchObject({ client_id: 'nxc_desktop', provider: 'email', code_challenge_method: 'S256' })
  expect(shown).toHaveBeenCalledWith({ url: url.href, expiresAt: expect.any(Number) as number })
  expect(await comesBack(back)).toMatch(/\/device\/authorize\/done\?app=desktop$/)
  expect(orgOf(await signedIn)).toBe('org-a')
  expect(stored.get(BASE)).toBe('new')
  expect(asked).toMatchObject({ grant_type: 'authorization_code', code: 'nxa_one', redirect_uri: url.searchParams.get('redirect_uri') })
  expect(createHash('sha256').update(asked.code_verifier!).digest('base64url')).toBe(url.searchParams.get('code_challenge'))
  expect(calls.some((call) => call.includes('/v1/auth/device'))).toBe(false)
  // One use: nothing listens any more.
  expect(await comesBack(back)).toBe('nobody there')
})

it('tells the browser too when Gateway refuses the code, and keeps nothing', async () => {
  toMain.mockClear()
  gateway = (path) => (path === '/' ? [200, FACT] : [400, { error: { code: 'invalid_grant', message: 'no' } }])
  const auth = new Auth('test')
  const refused = auth.signIn('google').catch((error: Error) => error.message)
  expect(await comesBack((await opened()).back)).toMatch(/app=desktop&failed=1$/)
  expect(await refused).toBe("That sign-in didn't go through. Try again.")
  expect([orgOf(auth.state()), stored.size]).toEqual(['signed-out', 0])
})

it('listens no more once the sign-in is cancelled', async () => {
  toMain.mockClear()
  gateway = (path) => (path === '/' ? [200, FACT] : 'offline')
  const auth = new Auth('test')
  const cancelled = auth.signIn('google').catch((error: Error) => error.message)
  const { back } = await opened()
  auth.cancel()
  expect(await cancelled).toBe('Sign-in cancelled.')
  expect(await comesBack(back)).toBe('nobody there')
  expect(calls.some((call) => call.includes('/v1/auth/token'))).toBe(false)
})

it('signs in as the official desktop app', async () => {
  vi.useFakeTimers()
  const asked: unknown[] = []
  gateway = (path, _token, body) => (path === '/v1/auth/device' ? (asked.push(body.client_id), [400, { error: 'stop here' }]) : 'offline')
  await expect(new Auth('test').signIn()).rejects.toThrow()
  expect(asked).toEqual(['nxc_desktop'])
})

it('drops a token that comes after the cancel', async () => {
  vi.useFakeTimers()
  const auth = new Auth('test')
  gateway = (path) => {
    if (path === '/v1/auth/device') return [200, { device_code: 'd', user_code: 'X', interval: 5 }]
    if (path !== '/v1/auth/token') return me('org')
    auth.cancel()
    return [200, { access_token: 'late' }]
  }
  const ended = auth.signIn().catch((error: Error) => error.message)
  await vi.advanceTimersByTimeAsync(6_000)
  expect(await ended).toBe('Sign-in cancelled.')
  expect([orgOf(auth.state()), stored.size, calls.at(-1)]).toEqual(['signed-out', 0, 'late /v1/auth/logout'])
})

it.each([[401, 0], [403, 1]])('after %i at the start, %i saved sign-in is left', async (status, left) => {
  stored.set(BASE, 'A')
  gateway = () => [status, {}]
  const auth = new Auth('test')
  await auth.restore()
  expect([orgOf(auth.state()), stored.size, deleted.length]).toEqual(['signed-out', left, 1 - left])
})

it('says so when the server is only open to other organizations', async () => {
  vi.useFakeTimers()
  const auth = new Auth('test')
  gateway = (path) =>
    path === '/v1/auth/device'
      ? [200, { device_code: 'd', user_code: 'U', verification_uri_complete: 'https://nexus.example/device', interval: 1, expires_in: 600 }]
      : [403, { error: { code: 'gateway_access_denied', message: 'this Gateway is restricted to its configured organizations' } }]
  const said = expect(auth.signIn()).rejects.toThrow(/doesn't have access to this Nexus server/)
  await vi.advanceTimersByTimeAsync(1_100)
  await said
  expect([auth.state().status, stored.size]).toEqual(['signed-out', 0])
})

it('shows who it was at once when Gateway does not answer, and believes Gateway once it does', async () => {
  await inA()
  let answer!: (answer: Answer) => void
  gateway = () => new Promise<Answer>((done) => (answer = done))
  const silent = new Auth('test')
  expect(orgOf(await silent.restore())).toBe('org-a')
  const seen: unknown[] = []
  silent.onChange((state) => seen.push(orgOf(state)))
  const corrected = vi.fn()
  silent.corrected = corrected
  answer(me('org-b'))
  await vi.waitFor(() => expect([seen, corrected.mock.calls.length]).toEqual([['org-b'], 1]))

  const refused = new Auth('test')
  expect(orgOf(await refused.restore())).toBe('org-b')
  answer([401, {}])
  await vi.waitFor(() => expect([refused.state(), stored.size]).toEqual([{ status: 'signed-out', expired: true }, 0]))
})

it('opens without an account by the person’s choice only, and stays so until they sign in', async () => {
  gateway = () => me('org-a')
  const auth = await inA()
  await auth.continueWithout()
  expect([auth.state(), auth.goesWithout, auth.engineSignIn(), stored.size, calls.at(-1)]).toEqual([{ status: 'signed-out', none: true }, true, null, 0, 'A /v1/auth/logout'])
  // A sign-in that Gateway refused may still be stored: it does not come back by itself.
  stored.set(BASE, 'B')
  const next = new Auth('test')
  expect(await next.restore()).toEqual({ status: 'signed-out', none: true })
  await next.useKey('a-good-key')
  expect([orgOf(next.state()), next.goesWithout]).toEqual(['org-a', false])
  await next.signOut()
  expect(next.state()).toEqual({ status: 'signed-out' })
  expect(await new Auth('test').restore()).toEqual({ status: 'signed-out' })
})

it('an expired sign-in is still expired at the next start, and never the same as no account', async () => {
  const auth = await inA()
  gateway = () => [401, {}]
  await auth.gateway.get('/v1/anything').catch(() => {})
  await vi.waitFor(() => expect(auth.state()).toEqual({ status: 'signed-out', expired: true }))
  const next = new Auth('test')
  expect(await next.restore()).toEqual({ status: 'signed-out', expired: true })
  expect(next.goesWithout).toBe(false)
})

it('opens the sign-in page with the way that was picked, and the page of the code after it', () => {
  const code = 'https://nexus.xyz/app/device?code=KBDT-4821'
  const url = new URL(signInUrl(code, 'google'))
  expect(url.origin + url.pathname).toBe('https://nexus.xyz/app/sign-in')
  expect(Object.fromEntries(url.searchParams)).toEqual({ continue: 'google', redirect_url: '/app/device?code=KBDT-4821' })
  expect(signInUrl(code)).toBe(code)
  // A page we do not know stays as the server gave it.
  expect(signInUrl('https://login.acme.com/activate?code=1', 'email')).toBe('https://login.acme.com/activate?code=1')
})

it('only the person’s own sign-out leaves their account: one that ended or was refused does not', async () => {
  const next = async () => {
    const auth = new Auth('test')
    await auth.restore()
    // Whose the kept sign-in is shows at once, and Gateway's answer comes after it.
    await new Promise((done) => setTimeout(done, 20))
    return [auth.state().status, auth.leftAccount, stored.size]
  }
  const auth = await inA()
  expect(auth.leftAccount).toBe(false)
  gateway = () => [403, {}]
  expect(await next()).toEqual(['signed-out', false, 1])
  expect(await next()).toEqual(['signed-out', false, 1])
  gateway = () => me('org-a')
  expect(await next()).toEqual(['signed-in', false, 1])
  gateway = () => [401, {}]
  expect(await next()).toEqual(['signed-out', false, 0])
  expect(await next()).toEqual(['signed-out', false, 0])

  const other = await inA()
  // The app quits before Gateway answers: the next start finishes the sign-out.
  gateway = (path) => (path === '/v1/auth/logout' ? new Promise(() => {}) : me('org-a'))
  void other.signOut()
  expect(await next()).toEqual(['signed-out', true, 0])
  expect(await next()).toEqual(['signed-out', true, 0])
  await other.useKey('a-good-key')
  expect(other.leftAccount).toBe(false)
  expect(await next()).toEqual(['signed-in', false, 1])
})

it('names the person to the engine: the same one in each organization, and for one it does not know a word that is nobody else’s', async () => {
  const auth = await inA()
  expect(auth.engineSignIn()).toMatchObject({ token: 'A', org: 'org-a', person: 'u' })
  gateway = (path) => (path === '/v1/orgs/switch' ? [200, { token: 'B' }] : me('org-b'))
  await auth.switchOrg('org-b')
  expect(auth.engineSignIn()).toMatchObject({ token: 'B', org: 'org-b', person: 'u' })
  const unknown = async (token: string) => {
    stored.set(BASE, token)
    gateway = () => [200, { tenant: { id: 'org-a' } }]
    const auth = new Auth('test')
    await auth.restore()
    return auth.engineSignIn()!.person
  }
  const [one, again, other] = [await unknown('C'), await unknown('C'), await unknown('D')]
  expect([one === again, one === other, one.includes('C')]).toEqual([true, false, false])
})

it('the sign-in of the older app: one that cannot be kept is good for this run, and none asks the person to sign in', async () => {
  gateway = () => [200, { tenant: { id: 't_1', slug: 'one', name: 'One' }, user: { id: 'u_1' } }]
  full = true
  try {
    const auth = new Auth('test')
    auth.earlier = async () => 'old'
    expect(orgOf(await auth.restore())).toBe('t_1')
    expect(stored.size).toBe(0)
  } finally {
    full = false
  }
  const none = new Auth('test')
  none.earlier = async () => null
  expect(await none.restore()).toEqual({ status: 'signed-out' })
})
