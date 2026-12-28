import { GatewayError } from '../gateway'
import { refusalOf } from '../planLogins'
import { defineRest } from './api'
import { obj, seg, str } from './read'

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

const path = (session: string) => `/v1/sessions/${seg(session)}/plan-login`
const loginOf = (value: unknown): SessionLogin | null => {
  const { loginId, canChange } = obj(value)
  return str(loginId) ? { id: str(loginId), canChange: canChange === true } : null
}

export default defineRest<'sessionLogin'>({
  'sessionLogin.read': async ({ session }, rest) => loginOf(await rest.get(path(session))),
  'sessionLogin.change': async ({ session, agent, login }, rest) =>
    loginOf(
      await rest.put(path(session), { loginId: login }).catch((error: unknown) => {
        const why = refusalOf(error, agent)
        throw why && error instanceof GatewayError ? new GatewayError(why, error.status, error.code, error.body) : error
      }),
    ),
})
