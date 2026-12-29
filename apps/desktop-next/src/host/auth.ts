import { createHash } from 'node:crypto'
import { hostname } from 'node:os'
import type { Account, AuthState, DeviceCode, SignInWay } from '@shared/contract'
import { Gateway, GatewayError } from '@shared/gateway'
import { gatewayUrl, readSettings, uiUrl } from './settings'
import { isInPlace } from './paths'
import { deleteOrgToken, deleteToken, getOrgToken, getToken, setOrgToken, setToken, takeOrgTokens } from './tokens'
import { log, toMain } from './log'
import { type Answer, browserPage, listen, type Listener } from './browserSignIn'
import { forgetAccount, keepAccount, keepLastOrg, keepSignedIn, keepWithout, keptAccount, keptWithout, lastOrg, type Without } from './lastAccount'

// Sign-in in the browser (browserSignIn.ts). A server that does not have it yet gives a code to type there, as for
// `nexus auth login` and GPUI (crates/nexus-client/src/device.rs).

/** Nexus's own desktop app. A server that records the app refuses an id that it does not know. */
const DESKTOP_CLIENT_ID = process.env.NEXUS_DESKTOP_CLIENT_ID || 'nxc_desktop'

type DeviceAnswer = { device_code: string; user_code: string; verification_uri_complete?: string; interval?: number; expires_in?: number }
type Grant = { access_token: string; tenant?: { id?: string; slug?: string; name?: string }; user?: { id?: string; name?: string; email?: string } }
const intervalOf = (error: GatewayError) => (error.body as { interval?: number } | null)?.interval

/**
 * The website's sign-in page with the way the person picked, and the page of the code after it. Somebody who is signed
 * in there goes on to the code at once. A website that does not know `continue` shows all its ways.
 */
export function signInUrl(code: string, way?: SignInWay): string {
  const url = new URL(code)
  if (!way || !url.pathname.endsWith('/device')) return code
  const page = new URL(url.pathname.replace(/device$/, 'sign-in'), url.origin)
  page.searchParams.set('continue', way)
  page.searchParams.set('redirect_url', url.pathname + url.search)
  return page.href
}

const thisApp = () => `${isInPlace() ? 'Nexus' : 'Nexus Electron'} on ${hostname().replace(/\.local$/, '')}`
const NO_ACCESS = "Your organization doesn't have access to this Nexus server. Your account wasn't changed."

/** Dev only: the app starts without an account. */
const localOnly = () => process.env.NEXUS_ELECTRON_LOCAL_ONLY === '1'

export class Auth {
  gateway: Gateway
  account: Account | null = null
  private listeners = new Set<(s: AuthState) => void>()
  /** The newest sign-in. An older one that still waits for its code ends without a trace. */
  private attempt = 0
  /** Where the newest one hears from the browser. */
  private listener: Listener | undefined
  private without: Without | undefined
  /** Gateway says, some time after the start or the sign-in, that it is over or in another organization. */
  corrected?: () => void
  /** The sign-in of the app whose place this one took, the first time (./carry/takeOver.ts). */
  earlier?: (gateway: string) => Promise<string | null>
  private checking = false

  constructor(private readonly client: string) {
    this.gateway = this.connect(gatewayUrl(), null)
  }

  private connect(base: string, token: string | null): Gateway {
    return new Gateway({ base, token, client: this.client, nobody: () => true, refused: () => void this.check() })
  }

  /** A call was refused: asks whose the token is, and signs out when Gateway no longer knows. One refusal alone can be
   *  the route's own. */
  private async check() {
    if (this.checking || !this.account) return
    this.checking = true
    const asked = this.gateway
    try {
      await asked.account()
    } catch (error) {
      // Not when the person switched or signed out meanwhile.
      if (error instanceof GatewayError && error.status === 401 && this.gateway === asked) await this.lose()
    } finally {
      this.checking = false
    }
  }

  private async lose() {
    // The person's sign-in ended: those of their other organizations go too, as with a sign-out.
    await this.endOrgTokens(this.gateway.base, this.gateway.token)
    await deleteToken(this.gateway.base)
    forgetAccount()
    this.gateway = this.gateway.withToken(null)
    this.account = null
    this.setWithout('expired')
    this.emit()
    this.corrected?.()
  }

  onChange(fn: (s: AuthState) => void) {
    this.listeners.add(fn)
    return () => this.listeners.delete(fn)
  }
  private emit() {
    const s = this.state()
    this.listeners.forEach((fn) => fn(s))
  }

  state(): AuthState {
    if (this.account) return { status: 'signed-in', account: this.account }
    return { status: 'signed-out', ...(this.without === 'none' && { none: true }), ...(this.without === 'expired' && { expired: true }) }
  }

  /** The person goes on without an account: the engine runs with nobody signed in. */
  get goesWithout() {
    return !this.account && this.without === 'none'
  }

  /** The person chose to leave their account. Never so when a sign-in ended or was refused: they may be back in a moment. */
  get leftAccount() {
    return !this.account && (this.without === 'out' || this.without === 'none')
  }

  private setWithout(why: Without | undefined) {
    this.without = why
    keepWithout(why)
  }

  /**
   * What the engine on this computer takes to sign in. Null: nobody is, or their organization is not known yet.
   * `person`: before it works for another one, the engine stops the agents of the one before. Not known, it is a word
   * for this sign-in alone, which is nobody else's.
   */
  engineSignIn(): { gateway: string; token: string; org: string; person: string } | null {
    const { base, token } = this.gateway
    // The slug first, as the engine asks (`SignInEngineArgs`): its sessions are filed under it.
    const org = this.account?.orgSlug || this.account?.org
    return token && org ? { gateway: base, token, org, person: this.account?.user ?? `sign-in:${createHash('sha256').update(token).digest('hex')}` } : null
  }

  async restore(): Promise<AuthState> {
    const base = gatewayUrl()
    this.without = localOnly() ? 'none' : keptWithout()
    // A quit in the middle of a sign-out: the rest of it now.
    const out = this.without === 'out' && !process.env.NEXUS_API_KEY
    if (out) await deleteToken(base).catch((error: Error) => log('warn', `the sign-out: ${error.message}`))
    // Also with a sign-in kept that Gateway did not take (403): the person chose to go on without it.
    const token = this.without === 'none' || out ? null : ((await getToken(base)) ?? (await this.takeEarlier(base)))
    this.gateway = this.connect(base, token)
    if (!token) return this.state()
    // Whose it was when Gateway last said it, at once: a network that does not answer holds nobody's sessions back.
    const kept = keptAccount(token)
    if (!kept) return this.whose(token)
    this.account = kept
    this.emit()
    // The engine signed in as the kept one: it hears it when that is not so anymore.
    void this.whose(token).then(() => {
      if (this.gateway.token !== token || this.account?.org !== kept.org || this.account?.user !== kept.user) this.corrected?.()
    })
    return this.state()
  }

  private async takeEarlier(base: string): Promise<string | null> {
    const token = this.without ? null : ((await this.earlier?.(base)) ?? null)
    // Not kept, it is good for this run. The person signs in at the next one.
    if (token) await setToken(base, token).catch((error: Error) => log('warn', `the older app's sign-in was not kept: ${error.message}`))
    return token
  }

  /** Asks Gateway whose the kept token is, and signs out when it no longer knows. */
  private async whose(token: string): Promise<AuthState> {
    const asked = this.gateway
    let next: Account | null
    let expired = false
    try {
      next = await this.loadAccount(asked)
      if (this.gateway === asked) {
        keepAccount(token, next)
        keepLastOrg(next)
      }
    } catch (e) {
      if (e instanceof GatewayError && (e.status === 401 || e.status === 403)) {
        next = null
        // 403 can mean "not allowed" and not "no such token": the person signs in, or finds it again at the next start.
        expired = e.status === 401
      } else {
        // Offline: what is known of the person, or what settings know.
        next = this.account ?? { gateway: asked.base, ui: uiUrl(), org: readSettings().org ?? null, orgName: null, userName: null, email: null }
      }
    }
    // The person signed in or out meanwhile: the answer is about nobody who is here.
    if (this.gateway !== asked) return this.state()
    if (!next) {
      if (expired) {
        await deleteToken(asked.base)
        forgetAccount()
      }
      this.gateway = asked.withToken(null)
      this.setWithout(expired ? 'expired' : 'refused')
    } else if (this.without) this.setWithout(undefined)
    if (JSON.stringify(next) === JSON.stringify(this.account)) return this.state()
    this.account = next
    this.emit()
    return this.state()
  }

  /** Whose the token of `gateway` is. Until that is known, nothing else uses it. */
  private async loadAccount(gateway = this.gateway): Promise<Account> {
    const account = await gateway.account()
    const org = account.org ?? readSettings().org ?? null
    return { ...account, org, ui: uiUrl(), ...(!org && { noOrg: true as const }) }
  }

  /** What waits for the browser ends now, and with it the address that it listens on. */
  private newAttempt(): number {
    this.listener?.close()
    this.listener = undefined
    return ++this.attempt
  }

  /** Whose this new token is, and then it is the app's. */
  private async granted(anon: Gateway, grant: Grant, mine: number): Promise<AuthState> {
    let next = anon.withToken(grant.access_token)
    let account: Account = await this.loadAccount(next).catch(() => ({ gateway: next.base, user: grant.user?.id, ui: uiUrl(), org: grant.tenant?.id ?? null, orgSlug: grant.tenant?.slug ?? null, orgName: grant.tenant?.name ?? null, userName: grant.user?.name ?? null, email: grant.user?.email ?? null }))
    // The same person again: back to the organization they had open here, whatever the browser had open.
    const org = lastOrg(account)
    if (org && org !== account.org) {
      const back = await this.inOrg(next, org).catch((error: Error) => log('warn', `the organization before the sign-in: ${error.message}`))
      if (back) ({ next, account } = back)
    }
    // It was cancelled, or another one began, while Gateway answered: this token is nobody's.
    if (mine !== this.attempt) {
      void next.post('/v1/auth/logout', {}).catch(() => {})
      throw new Error('Sign-in cancelled.')
    }
    const state = await this.take(next, account)
    keepSignedIn(next.base)
    return state
  }

  private async inBrowser(anon: Gateway, listener: Listener, mine: number): Promise<AuthState> {
    this.listener = listener
    toMain({ kind: 'open-external', url: listener.url })
    this.device?.({ url: listener.url, expiresAt: listener.expiresAt })
    const answer = await listener.answer
    const page = `${uiUrl()}/device/authorize/done?app=desktop`
    try {
      const state = await this.granted(anon, await this.exchange(anon, answer, mine), mine)
      answer.end(page)
      return state
    } catch (error) {
      answer.end(`${page}&failed=1`)
      throw error
    }
  }

  private async exchange(anon: Gateway, { code, verifier, redirect }: Answer, mine: number): Promise<Grant> {
    for (let again = 2; ; again--) {
      try {
        return await anon.post<Grant>('/v1/auth/token', { grant_type: 'authorization_code', code, code_verifier: verifier, redirect_uri: redirect })
      } catch (e) {
        if (mine !== this.attempt) throw new Error('Sign-in cancelled.', { cause: e })
        if (!(e instanceof GatewayError)) throw e
        // A dropped connection does not end a sign-in that the person just made.
        if (again > 0 && (e.status === 0 || (e.status >= 502 && e.status <= 504))) await new Promise((r) => setTimeout(r, 1000))
        else if (e.code === 'gateway_access_denied') throw new Error(NO_ACCESS, { cause: e })
        else if (e.code === 'invalid_grant') throw new Error("That sign-in didn't go through. Try again.", { cause: e })
        else throw e
      }
    }
  }

  async signIn(way?: SignInWay): Promise<AuthState> {
    const mine = this.newAttempt()
    const check = () => {
      if (mine !== this.attempt) throw new Error('Sign-in cancelled.')
    }
    const anon = this.gateway.withToken(null)
    const page = await browserPage(anon)
    check()
    // No address to listen on (a strict firewall): the code works there too.
    const listener = page && (await listen(page, { client: thisApp(), clientId: DESKTOP_CLIENT_ID, way }).catch(() => null))
    if (listener) {
      if (mine !== this.attempt) listener.close()
      check()
      return this.inBrowser(anon, listener, mine)
    }
    const code = await anon.post<DeviceAnswer>('/v1/auth/device', { client: thisApp(), client_id: DESKTOP_CLIENT_ID })
    check()
    const url = signInUrl(code.verification_uri_complete || `${uiUrl()}/device?code=${encodeURIComponent(code.user_code)}`, way)
    toMain({ kind: 'open-external', url })
    let interval = Number(code.interval ?? 5)
    const deadline = Date.now() + Number(code.expires_in ?? 900) * 1000
    this.device?.({ userCode: code.user_code, url, expiresAt: deadline })
    for (;;) {
      await new Promise((r) => setTimeout(r, interval * 1000))
      check()
      try {
        const grant = await anon.post<Grant>('/v1/auth/token', { device_code: code.device_code, grant_type: 'urn:ietf:params:oauth:grant-type:device_code' })
        return await this.granted(anon, grant, mine)
      } catch (e) {
        if (!(e instanceof GatewayError)) throw e
        const late = Date.now() > deadline
        if (e.status === 429 && !late) interval = Math.max(interval + 5, Number(intervalOf(e) ?? 0))
        // A dropped connection does not end a sign-in that the person approves right now.
        else if (e.status === 0 && !late) continue
        else if (e.status >= 502 && e.status <= 504 && !late) continue
        else if (e.status === 400 && e.code === 'authorization_pending' && !late) continue
        else if (e.status === 400 && e.code === 'slow_down') interval = Number(intervalOf(e) ?? interval + 5)
        else if (e.code === 'access_denied') throw new Error('Sign-in was declined.', { cause: e })
        else if (e.code === 'gateway_access_denied') throw new Error(NO_ACCESS, { cause: e })
        else if (e.code === 'expired_token' || late) throw new Error('The sign-in code expired. Try again.', { cause: e })
        else throw e
      }
    }
  }

  /** The token and whose it is change together. Where the token cannot be stored, neither does. */
  private async take(next: Gateway, account: Account): Promise<AuthState> {
    await setToken(next.base, next.token!)
    // For a switch back to this organization (`switchOrg`). Without it, only that switch is slower.
    if (account.org && account.user) await setOrgToken(next.base, account.org, next.token!).catch((error: Error) => log('warn', `the organization's sign-in was not kept: ${error.message}`))
    keepAccount(next.token, account)
    keepLastOrg(account)
    this.gateway = next
    this.account = account
    this.setWithout(undefined)
    this.emit()
    return this.state()
  }

  /** A personal API key in place of the browser. It is kept only once Gateway answered whose it is. */
  async useKey(key: string): Promise<AuthState> {
    if (typeof key !== 'string' || !/^[\x21-\x7e]{8,4096}$/.test(key)) throw new Error('That is not an API key. Paste the whole key, with no spaces.')
    const mine = this.newAttempt()
    const next = this.gateway.withToken(key)
    const account = await this.loadAccount(next).catch((error: unknown) => {
      if (error instanceof GatewayError && (error.status === 401 || error.status === 403)) throw new Error("This key doesn't work. It may be revoked or incomplete. Make a new one on Nexus on the web, under Settings › API keys.", { cause: error })
      throw error
    })
    if (mine !== this.attempt) throw new Error('Sign-in cancelled.')
    const state = await this.take(next, account)
    keepSignedIn(next.base)
    return state
  }

  device?: (d: DeviceCode) => void

  cancel() {
    this.newAttempt()
  }

  /** Before a sign-out, while the token still works (./remote.ts). It has a time limit of its own. */
  beforeSignOut?: () => Promise<void>

  async signOut() {
    this.newAttempt()
    // First: a quit from here on is a sign-out all the same.
    this.setWithout('out')
    await this.beforeSignOut?.().catch((error: Error) => log('warn', `before the sign-out: ${error.message}`))
    try {
      await this.gateway.post('/v1/auth/logout', {})
    } catch {}
    await this.endOrgTokens(this.gateway.base, this.gateway.token)
    await deleteToken(this.gateway.base)
    forgetAccount()
    this.gateway = this.gateway.withToken(null)
    this.account = null
    this.emit()
  }

  /** Who is signed in is signed out first. */
  async continueWithout(): Promise<AuthState> {
    this.newAttempt()
    if (this.account) await this.signOut()
    this.gateway = this.gateway.withToken(null)
    this.setWithout('none')
    this.emit()
    return this.state()
  }

  /** A new sign-in of the person in `org`, from Gateway's switch. It fails here: everything stays in the organization the page shows. */
  private async inOrg(gateway: Gateway, org: string): Promise<{ next: Gateway; account: Account }> {
    const res = await gateway.post<{ token?: string }>('/v1/orgs/switch', { org })
    if (!res?.token) throw new Error("Couldn't sign in to that organization. Try again.")
    const next = gateway.withToken(res.token)
    return { next, account: await this.loadAccount(next) }
  }

  /**
   * To another organization of the same person. Their sign-in there from before comes back when Gateway still takes it:
   * the engine then knows it, and the agents that began there keep their tools. Else Gateway makes a new one.
   */
  async switchOrg(org: string) {
    const before = this.gateway
    const was = this.account
    // The one it leaves, for the way back: a start kept it without `take`.
    if (before.token && was?.org && was.user) await setOrgToken(before.base, was.org, before.token).catch((error: Error) => log('warn', `the organization's sign-in was not kept: ${error.message}`))
    const { next, account } = (await this.keptIn(before, org, was)) ?? (await this.inOrg(before, org))
    if (this.gateway !== before) throw new Error("You signed in or out at the same time, so the organization didn't change. Try again.")
    await this.take(next, account)
  }

  /** The kept sign-in for `org`, if Gateway says it is still this person's there. */
  private async keptIn(before: Gateway, org: string, was: Account | null): Promise<{ next: Gateway; account: Account } | null> {
    const token = await getOrgToken(before.base, org).catch(() => null)
    if (!token || token === before.token) return null
    const next = before.withToken(token)
    try {
      const account = await this.loadAccount(next)
      if ((account.org === org || account.orgSlug === org) && !!account.user && account.user === was?.user) return { next, account }
    } catch (error) {
      // Gateway no longer takes it. Anything else (offline) leaves it for the next time.
      if (!(error instanceof GatewayError && (error.status === 401 || error.status === 403))) return null
    }
    await deleteOrgToken(before.base, org).catch((error: Error) => log('warn', `an organization's old sign-in: ${error.message}`))
    return null
  }

  /** Ends the person's sign-ins in their other organizations, at Gateway and here. Each one is tried once. */
  private async endOrgTokens(base: string, but: string | null) {
    const tokens = await takeOrgTokens(base).catch((error: Error) => (log('warn', `the organizations' sign-ins: ${error.message}`), []))
    await Promise.all(tokens.filter((token) => token !== but).map((token) => this.gateway.withToken(token).post('/v1/auth/logout', {}).catch(() => {})))
  }
}
