import { hostname } from 'node:os'

// A small Gateway client: the same headers as nexus-client (crates/nexus-client/src/client.rs).

export class GatewayError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code: string | null,
    readonly body: any,
  ) {
    super(message)
  }
}

export interface GatewayOptions {
  base: string
  token: string | null
  version: string
}

export function errorOf(status: number, body: any): GatewayError {
  const err = body?.error
  const code = typeof err === 'string' ? err : (err?.code ?? null)
  const message = (typeof err === 'object' && err?.message) || body?.message || body?.error_description || (typeof err === 'string' ? err : null) || `Nexus answered ${status}.`
  return new GatewayError(message, status, code, body)
}

export class Gateway {
  constructor(private opts: GatewayOptions) {}

  get base() {
    return this.opts.base
  }
  get token() {
    return this.opts.token
  }
  withToken(token: string | null) {
    return new Gateway({ ...this.opts, token })
  }

  headers(extra: Record<string, string> = {}): Record<string, string> {
    const h: Record<string, string> = {
      'x-nexus-client': `desktop-electron/${this.opts.version}`,
      accept: 'application/json',
      ...extra,
    }
    if (this.opts.token) h.authorization = `Bearer ${this.opts.token}`
    return h
  }

  async call<T = any>(method: string, path: string, body?: unknown, extra: Record<string, string> = {}, timeoutMs = 20_000): Promise<T> {
    const headers = this.headers(extra)
    if (body !== undefined) headers['content-type'] = 'application/json'
    let res: Response
    try {
      res = await fetch(`${this.opts.base}${path}`, {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: AbortSignal.timeout(timeoutMs),
      })
    } catch (e) {
      throw new GatewayError(`Could not reach Nexus: ${(e as Error).message}`, 0, null, null)
    }
    const text = await res.text()
    let json: any = null
    try {
      json = text ? JSON.parse(text) : null
    } catch {
      json = text
    }
    if (!res.ok) throw errorOf(res.status, json)
    return json as T
  }

  get<T = any>(path: string) {
    return this.call<T>('GET', path, undefined, { 'cache-control': 'no-store' })
  }
  post<T = any>(path: string, body: unknown = {}, extra?: Record<string, string>) {
    return this.call<T>('POST', path, body, extra)
  }
}

export const computerName = () => hostname().replace(/\.local$/, '')
