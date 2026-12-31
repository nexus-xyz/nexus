import type { Account } from './contract'
import { Etags, needsIfMatch, resourceOf } from './etag'
import { actKey, unsureWords } from './idempotency'
import type { Rest } from './rest/api'

// A small client for Gateway's REST API, with the headers of nexus-client. It runs in the host process, which gives it
// the token, and in a browser.

export class GatewayError extends Error {
  constructor(
    message: string,
    /** 0: Gateway was not reached. */
    readonly status: number,
    readonly code: string | null,
    readonly body: unknown,
    /** How long the server said to wait before this is asked again. */
    readonly retryAfterMs?: number,
  ) {
    super(message)
  }
}

type Body = { error?: string | { code?: string; message?: string }; message?: string; error_description?: string } | null

/** `Retry-After`, in seconds or as a date. */
function afterOf(headers: Headers): number | undefined {
  const said = headers.get('retry-after')
  if (!said) return undefined
  const ms = /^\d+$/.test(said) ? Number(said) * 1000 : Date.parse(said) - Date.now()
  return ms > 0 ? ms : undefined
}

/** A server that is away or holds this person back is said in plain words, whatever stood in the answer. */
function troubleOf(status: number, code: string | null, after?: number): string | undefined {
  if (status === 429 && (!code || code === 'rate_limited' || code === 'too_many_requests')) return busyWords(after)
  if (status === 502 || status === 504 || (status === 503 && (!code || code === 'sign_in_unread' || code === 'gateway_unavailable'))) return "Nexus isn't answering. Try again in a moment."
  return undefined
}
const busyWords = (after?: number) => `Nexus is busy. Try again in ${after && after > 1000 ? `${Math.ceil(after / 1000)} seconds` : 'a moment'}.`

function errorOf(status: number, body: Body, after?: number): GatewayError {
  const error = body?.error
  const code = typeof error === 'string' ? error : (error?.code ?? null)
  const said = typeof error === 'object' ? error?.message : undefined
  return new GatewayError(unsureWords(code) || troubleOf(status, code, after) || said || body?.message || body?.error_description || (code ?? `Nexus answered ${status}.`), status, code, body, after)
}

/** In pieces: one call with every byte is more arguments than there may be. */
/** A body that is a file, sent as it is (`upload`), not as JSON. */
class Sent {
  constructor(
    readonly bytes: Uint8Array,
    readonly type: string,
  ) {}
}

function base64Of(bytes: Uint8Array): string {
  let text = ''
  for (let at = 0; at < bytes.length; at += 32_768) text += String.fromCharCode(...bytes.subarray(at, at + 32_768))
  return btoa(text)
}

/** What may be asked with nobody signed in: what this Gateway is, the sign-in itself, and the notices for this build. */
const OPEN = ['GET /', 'POST /v1/auth/device', 'POST /v1/auth/token', 'POST /v1/auth/logout', 'GET /v1/client-notices']
const openTo = (method: string, path: string) => OPEN.includes(`${method} ${path}`)

/** How long a call may take. A connector run (`POST /v1/connectors/{name}/{operation}`, or its `…/read` twin) may
 *  take Gateway up to 125 s, so it waits a little longer: the person then reads Gateway's own answer, not this abort. */
function waitOf(method: string, path: string): number {
  const [, v1, connectors, ...rest] = path.replace(/\?.*/, '').split('/')
  const run = method === 'POST' && v1 === 'v1' && connectors === 'connectors' && (rest.length === 2 || (rest.length === 3 && rest[2] === 'read'))
  return run ? 130_000 : 20_000
}

/** How long one answer serves everybody who opens with the same question. */
const HELD = 5_000
/** A write that only says "I am here" or "I saw it", or what is typed in a page now, changes none of what is held. */
const changes = (method: string, path: string) => method !== 'GET' && !/^\/v1\/presence\b|\/read$|^\/v1\/pages\/[^/]+\/(doc|preview)$/.test(path)

export interface GatewayOptions {
  base: string
  token: string | null
  /** On the website: its own server adds the token, by the person's cookie. */
  byCookie?: true
  /** On the website: headers that say whose page asks. */
  named?: Record<string, string>
  /** Where the organization's Channels are, when the page around the app says it. */
  board?: string
  /** On the website: what stands before `/agent/…`, where the person has the agent service. */
  agent?: string
  /** Nobody is signed in now, so nothing goes out. A token opens it: then somebody is. */
  nobody?(): boolean
  /** This app, as in `desktop-electron/0.1.0`. */
  client: string
  /** A redirect is an error: the call has a secret, which goes to this address and no other. */
  stays?: true
  /** Gateway no longer takes the token (401), or no longer lets this person into the organization. */
  refused?(code: string | null): void
}

export class Gateway implements Rest {
  readonly #etags = new Etags()
  /** What several features read, by path: the answer on its way or just here. It is this person's and this
   *  organization's, as the client is, and any change that goes through the client ends it. */
  readonly #held = new Map<string, { answer: Promise<unknown>; at?: number }>()
  readonly #beside = new Map<string, Gateway>()
  /** Until when a read that was refused for now is not sent again, by path. */
  readonly #waits = new Map<string, number>()

  constructor(private readonly options: GatewayOptions) {}

  get base(): string {
    return this.options.base
  }
  get token(): string | null {
    return this.options.token
  }
  get client(): string {
    return this.options.client
  }
  get board(): string | undefined {
    return this.options.board
  }
  get agent(): string | undefined {
    return this.options.agent
  }
  get byCookie(): boolean {
    return !!this.options.byCookie
  }
  withToken(token: string | null): Gateway {
    return new Gateway({ ...this.options, token })
  }
  /** Another service beside Gateway, for the same person. Only the website's own server speaks for both: elsewhere a
   *  refusal there says nothing about the sign-in. */
  beside(base: string, client: string): Gateway {
    const key = `${base} ${client}`
    let found = this.#beside.get(key)
    if (!found) this.#beside.set(key, (found = new Gateway({ ...this.options, base, client, ...(!this.options.byCookie && { refused: undefined }) })))
    return found
  }

  /** The one place that asks for a fact that several features show: who the person is, the organization's settings, its
   *  repositories. One question on its way has one answer for all, and it stays `maxAge` ms. A refusal is not kept. */
  shared<T>(path: string, maxAge = HELD): Promise<T> {
    const held = this.#held.get(path)
    if (held && (held.at === undefined || Date.now() - held.at < maxAge)) return held.answer as Promise<T>
    const one: { answer: Promise<unknown>; at?: number } = { answer: this.get<T>(path) }
    this.#held.set(path, one)
    one.answer.then(
      () => (one.at = Date.now()),
      () => this.#held.get(path) === one && this.#held.delete(path),
    )
    return one.answer as Promise<T>
  }
  /** The one gate: throws when nobody is signed in, but for what a sign-in needs. Whoever makes a call of their own to
   *  Nexus, and does not take `headers()` for it, goes through here first. */
  pass(method = '', path = ''): void {
    if (this.options.nobody?.() && !this.options.token && !openTo(method, path)) throw new GatewayError('This needs a Nexus account.', 401, 'no_account', null)
  }
  /** The headers of each call that this class does not make itself. */
  headers(method?: string, path?: string): Record<string, string> {
    this.pass(method, path)
    const { client, named, token } = this.options
    return { 'x-nexus-client': client, ...named, ...(token && { authorization: `Bearer ${token}` }) }
  }
  /** Tells of an answer that says the sign-in no longer counts. */
  heed(status: number, code: string | null): void {
    if (status === 401 && (this.options.token || this.options.byCookie)) this.options.refused?.(code)
    if (status === 403 && this.options.byCookie) this.options.refused?.(code)
  }
  /** The same Gateway, for a call that carries a secret of the person. Undefined: the way there is not safe. */
  forSecret(): Gateway | undefined {
    const { protocol, hostname } = new URL(this.base)
    const here = protocol === 'http:' && ['localhost', '127.0.0.1', '[::1]'].includes(hostname)
    return protocol === 'https:' || here ? new Gateway({ ...this.options, stays: true }) : undefined
  }

  async call<T>(method: string, path: string, body?: unknown, extra: Record<string, string> = {}): Promise<T> {
    const { base } = this.options
    const headers: Record<string, string> = { accept: 'application/json', ...this.headers(method, path), ...extra }
    // Gateway answers only the agents an app says it can start (nexus-agents `AGENT_LAUNCHERS_HEADER`).
    if (resourceOf(path) === '/v1/agents/access') headers['x-nexus-agent-launchers'] = 'claude,codex,agy,opencode'
    const file = body instanceof Sent
    if (body !== undefined) headers['content-type'] = file ? body.type : 'application/json'
    // A caller that made the key where the act started keeps its own, under either spelling.
    const key = !Object.keys(headers).some((name) => name.toLowerCase() === 'idempotency-key') && actKey(method, path, body)
    if (key) headers['idempotency-key'] = key
    if (needsIfMatch(method, path) && !headers['if-match']) {
      // Read it first when it never was; a Gateway that sends no ETag is edited without one.
      if (this.#etags.get(path) === undefined) await this.call('GET', resourceOf(path)).catch(() => {})
      const known = this.#etags.get(path)
      if (known) headers['if-match'] = known
    }
    this.#etags.touch(method, path)
    // What was read before a change, or during it, may show what was there before.
    if (changes(method, path)) this.#held.clear()
    const wait = method === 'GET' ? (this.#waits.get(path) ?? 0) - Date.now() : 0
    if (wait > 0) throw new GatewayError(busyWords(wait), 429, 'rate_limited', null, wait)
    let response: Response
    try {
      response = await fetch(`${base}${path}`, { method, headers, body: body === undefined ? undefined : file ? (body.bytes as BodyInit) : JSON.stringify(body), signal: AbortSignal.timeout(waitOf(method, path)), cache: 'no-store', ...(this.options.stays && { redirect: 'error' as const }) })
    } catch (error) {
      throw new GatewayError((error as Error).name === 'TimeoutError' ? "Nexus didn't answer in time. Try again." : "Couldn't reach Nexus. Check your internet connection and try again.", 0, null, { cause: (error as Error).message })
    }
    // Nexus's voice can come as the sound itself (rest/voice.ts).
    if (response.ok && response.headers.get('content-type')?.startsWith('audio/')) return { audio: base64Of(new Uint8Array(await response.arrayBuffer())) } as T
    const text = await response.text()
    // JSON Lines is a file, also when it has one line.
    if (response.ok && response.headers.get('content-type')?.includes('ndjson')) return text as T
    let json: unknown
    try {
      json = text ? JSON.parse(text) : null
    } catch {
      // Text is an answer too: a shared chat reads as Markdown, and a page's source as what it is.
      json = response.headers.get('content-type')?.startsWith('text/') ? text : null
    }
    this.#etags.learn(method, path, response.status, response.headers.get('etag'))
    if (changes(method, path)) this.#held.clear()
    if (response.ok) return json as T
    const error = errorOf(response.status, json as Body, afterOf(response.headers))
    // A minute at the most: a longer wait is about a budget, which can change before that.
    if (response.status === 429 && error.retryAfterMs && method === 'GET') this.#waits.set(path, Date.now() + Math.min(error.retryAfterMs, 60_000))
    this.heed(response.status, error.code)
    throw error
  }

  /** A file, in base64, with the headers that say what it is. */
  async file(path: string, time: number): Promise<{ data: string; headers: Headers }> {
    const headers = this.headers()
    let response: Response
    try {
      response = await fetch(`${this.options.base}${path}`, { headers, signal: AbortSignal.timeout(time), cache: 'no-store' })
      if (response.ok) return { data: base64Of(new Uint8Array(await response.arrayBuffer())), headers: response.headers }
    } catch (error) {
      throw new GatewayError((error as Error).name === 'TimeoutError' ? "Nexus didn't answer in time. Try again." : "Couldn't reach Nexus. Check your internet connection and try again.", 0, null, { cause: (error as Error).message })
    }
    const error = errorOf(response.status, (await response.json().catch(() => null)) as Body, afterOf(response.headers))
    this.heed(response.status, error.code)
    throw error
  }

  get = <T>(path: string) => this.call<T>('GET', path)
  post = <T>(path: string, body: unknown = {}, headers?: Record<string, string>) => this.call<T>('POST', path, body, headers)
  put = <T>(path: string, body: unknown = {}, headers?: Record<string, string>) => this.call<T>('PUT', path, body, headers)
  patch = <T>(path: string, body: unknown = {}) => this.call<T>('PATCH', path, body)
  delete = <T>(path: string) => this.call<T>('DELETE', path)
  upload = <T>(path: string, bytes: Uint8Array, type: string) => this.call<T>('POST', path, new Sent(bytes, type))

  /** Who the token is for. */
  async account(): Promise<Account> {
    type Named = { id?: string; slug?: string; name?: string; displayName?: string }
    type User = Named & { email?: string }
    type Me = { tenant?: Named; org?: Named; user?: User; person?: User; tenantId?: string; name?: string; email?: string }
    // It says whether the sign-in still counts, so it is never an answer from before.
    const me = await this.shared<Me | null>('/v1/tenants/me', 0)
    const tenant = me?.tenant ?? me?.org
    const user = me?.user ?? me?.person
    return {
      gateway: this.base,
      user: user?.id,
      org: tenant?.id ?? tenant?.slug ?? me?.tenantId ?? null,
      orgSlug: tenant?.slug ?? null,
      orgName: tenant?.name ?? tenant?.displayName ?? null,
      userName: user?.name ?? user?.displayName ?? me?.name ?? null,
      email: user?.email ?? me?.email ?? null,
    }
  }
}
