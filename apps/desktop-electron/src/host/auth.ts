import { Gateway, GatewayError, computerName } from './gateway'
import { gatewayUrl, readSettings, uiUrl } from './settings'
import { getToken, setToken, deleteToken } from './tokens'
import { toMain } from './log'

// Device sign-in, as `nexus auth login` and GPUI do (crates/nexus-client/src/device.rs).

export type Account = {
  gateway: string
  org: string | null
  orgName: string | null
  userName: string | null
  email: string | null
  avatar: string | null
}

export type AuthState = { status: 'signed-out' } | { status: 'signed-in'; account: Account } | { status: 'checking' }

const DESKTOP_CLIENT_ID = process.env.NEXUS_DESKTOP_CLIENT_ID || 'nxc_unregistered'

export class Auth {
  gateway: Gateway
  account: Account | null = null
  private listeners = new Set<(s: AuthState) => void>()
  private cancelled = false

  constructor(private version: string) {
    this.gateway = new Gateway({ base: gatewayUrl(), token: null, version })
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
    return this.account ? { status: 'signed-in', account: this.account } : { status: 'signed-out' }
  }

  /** The `scope` the service takes: `<gateway>|<org>`. */
  scope(): string | null {
    return this.account?.org ? `${this.gateway.base}|${this.account.org}` : null
  }

  async restore(): Promise<AuthState> {
    const base = gatewayUrl()
    const token = await getToken(base)
    this.gateway = new Gateway({ base, token, version: this.version })
    if (!token) return this.state()
    try {
      this.account = await this.loadAccount()
    } catch (e) {
      if (e instanceof GatewayError && (e.status === 401 || e.status === 403)) {
        await deleteToken(base)
        this.gateway = this.gateway.withToken(null)
        this.account = null
      } else {
        // Offline: keep the token; show what settings know.
        this.account = { gateway: base, org: (readSettings().org as string) ?? null, orgName: null, userName: null, email: null, avatar: null }
      }
    }
    this.emit()
    return this.state()
  }

  private async loadAccount(): Promise<Account> {
    const me = await this.gateway.get<any>('/v1/tenants/me')
    const tenant = me?.tenant ?? me?.org ?? me
    const user = me?.user ?? me?.person ?? {}
    return {
      gateway: this.gateway.base,
      org: tenant?.id ?? tenant?.slug ?? me?.tenantId ?? (readSettings().org as string) ?? null,
      orgName: tenant?.name ?? tenant?.displayName ?? null,
      userName: user?.name ?? user?.displayName ?? me?.name ?? null,
      email: user?.email ?? me?.email ?? null,
      avatar: user?.avatarUrl ?? user?.imageUrl ?? user?.avatar ?? null,
    }
  }

  async signIn(): Promise<AuthState> {
    this.cancelled = false
    const anon = this.gateway.withToken(null)
    const code = await anon.post<any>('/v1/auth/device', { client: `Nexus for desktop on ${computerName()}`, client_id: DESKTOP_CLIENT_ID })
    const url: string = code.verification_uri_complete || `${uiUrl()}/device?code=${encodeURIComponent(code.user_code)}`
    toMain({ kind: 'open-external', url })
    this.device?.({ userCode: code.user_code, url })
    let interval = Number(code.interval ?? 5)
    const deadline = Date.now() + Number(code.expires_in ?? 900) * 1000
    while (!this.cancelled) {
      await new Promise((r) => setTimeout(r, interval * 1000))
      if (this.cancelled) break
      try {
        const grant = await anon.post<any>('/v1/auth/token', { device_code: code.device_code, grant_type: 'urn:ietf:params:oauth:grant-type:device_code' })
        const token: string = grant.access_token
        await setToken(this.gateway.base, token)
        this.gateway = this.gateway.withToken(token)
        this.account = await this.loadAccount().catch(() => ({ gateway: this.gateway.base, org: grant.tenant ?? null, orgName: null, userName: grant.user?.name ?? null, email: grant.user?.email ?? null, avatar: null }))
        this.emit()
        return this.state()
      } catch (e) {
        if (!(e instanceof GatewayError)) throw e
        const late = Date.now() > deadline
        if (e.status === 429 && !late) interval = Math.max(interval + 5, Number(e.body?.interval ?? 0))
        else if (e.status >= 502 && e.status <= 504 && !late) continue
        else if (e.status === 400 && e.code === 'authorization_pending') continue
        else if (e.status === 400 && e.code === 'slow_down') interval = Number(e.body?.interval ?? interval + 5)
        else if (e.code === 'access_denied') throw new Error('Sign-in was declined.')
        else if (e.code === 'expired_token' || late) throw new Error('The sign-in code expired. Try again.')
        else throw e
      }
    }
    throw new Error('Sign-in cancelled.')
  }

  device?: (d: { userCode: string; url: string }) => void

  cancel() {
    this.cancelled = true
  }

  async signOut() {
    try {
      await this.gateway.post('/v1/auth/logout', {})
    } catch {}
    await deleteToken(this.gateway.base)
    this.gateway = this.gateway.withToken(null)
    this.account = null
    this.emit()
  }

  async orgs(): Promise<{ id: string; name: string }[]> {
    const res = await this.gateway.get<any>('/v1/orgs')
    const rows: any[] = Array.isArray(res) ? res : (res?.orgs ?? res?.data ?? [])
    return rows.map((o) => ({ id: o.id ?? o.slug, name: o.name ?? o.slug ?? o.id }))
  }

  async switchOrg(org: string) {
    const res = await this.gateway.post<any>('/v1/orgs/switch', { org })
    if (!res?.token) throw new Error("Gateway didn't answer a token for that organization.")
    await setToken(this.gateway.base, res.token)
    this.gateway = this.gateway.withToken(res.token)
    this.account = await this.loadAccount()
    this.emit()
  }
}
