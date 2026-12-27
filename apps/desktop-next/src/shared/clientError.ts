import type { ErrorSeen } from './errorReport'

// What a browser tells of an error, the website's way (its src/lib/usage-signals.ts): every value is on a list of ours or
// in our own code. No message, no stack, no address and no id. Gateway refuses what does not fit its patterns.

export type Os = 'macos' | 'windows' | 'linux' | 'ios' | 'android' | 'other'
export interface ClientError {
  app: 'web'
  appVersion: string
  os: Os
  osVersion?: string
  kind: 'crash' | 'render' | 'other'
  /**
   * The view that was open, by its name in our code: `app.session`. Nexus's staff page groups errors by it, so the names
   * have to stay: a view with a new `id` in its `defineRoute` starts again from nothing there.
   */
  component: string
  code: string
  fatal: boolean
  occurredAt: string
}

/** Our name for a kind of error. Any other is `error`. */
const CODES: Record<string, string> = {
  TypeError: 'type_error',
  RangeError: 'range_error',
  ReferenceError: 'reference_error',
  SyntaxError: 'syntax_error',
  URIError: 'uri_error',
  EvalError: 'eval_error',
  AggregateError: 'aggregate_error',
  ChunkLoadError: 'chunk_load_error',
  AbortError: 'abort_error',
  NotFoundError: 'not_found_error',
  SecurityError: 'security_error',
  QuotaExceededError: 'quota_exceeded_error',
}

/** The version only where the browser says the real one: on a Mac and on Windows it is always the same. */
export function osOf(agent: string): Pick<ClientError, 'os' | 'osVersion'> {
  const phone = /\b(?:iPhone|iPad|iPod)\b(?:.*?\bOS (\d+(?:_\d+){0,2})\b)?/.exec(agent)
  if (phone) return { os: 'ios', ...(phone[1] && { osVersion: phone[1].replaceAll('_', '.') }) }
  const android = /\bAndroid\b(?: (\d+(?:\.\d+){0,2})\b)?/.exec(agent)
  if (android) return { os: 'android', ...(android[1] && { osVersion: android[1] }) }
  if (/\bWindows\b/.test(agent)) return { os: 'windows' }
  if (/\bMac OS X\b|\bMacintosh\b/.test(agent)) return { os: 'macos' }
  return { os: /\bLinux\b|\bX11\b|\bCrOS\b/.test(agent) ? 'linux' : 'other' }
}

/** The build's version in Gateway's alphabet. */
export const appVersionOf = (version: string) => version.replace(/[^0-9A-Za-z.+-]/g, '').slice(0, 32) || 'dev'

export function clientErrorOf({ fatal, name, message, caught, view, occurredAt }: ErrorSeen, version: string, agent: string): ClientError {
  const component = `app.${view ?? ''}`
  return {
    app: 'web',
    appVersion: appVersionOf(version),
    ...osOf(agent),
    kind: fatal ? 'crash' : caught ? 'render' : 'other',
    component: /^[a-z0-9_.-]{1,64}$/.test(component) && view ? component : 'app',
    // One of our own sentences (errorReport.ts): browsers have no name for it.
    code: message === 'A part of the app did not load' ? 'chunk_load_error' : (CODES[name] ?? 'error'),
    fatal,
    occurredAt,
  }
}
