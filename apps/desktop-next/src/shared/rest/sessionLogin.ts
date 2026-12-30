import { defineLater } from './api'

// The plan login that an open cloud session runs on. It was named at the start: a session without one never gets one.

export interface SessionLogin {
  /** `pln_…`. The person may have disconnected it since. */
  id: string
  /** The person can take another of their logins for it now. */
  canChange: boolean
}

declare module './api' {
  interface RestApi {
    /** Null: it runs on none that the server keeps. */
    'sessionLogin.read': { params: { session: string }; result: SessionLogin | null }
    /** Another login for it, from the next start of its agent. */
    'sessionLogin.change': { params: { session: string; agent: string; login: string }; result: SessionLogin | null }
  }
}

export default defineLater<'sessionLogin'>({ 'sessionLogin.read': true, 'sessionLogin.change': true }, async () => (await import('./sessionLogin/calls')).default)
