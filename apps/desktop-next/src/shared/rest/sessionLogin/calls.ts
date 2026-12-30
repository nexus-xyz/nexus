import { GatewayError } from '../../gateway'
import { refusalOf } from '../../planLogins'
import { defineRest } from '../api'
import { obj, seg, str } from '../read'
import type { SessionLogin } from '../sessionLogin'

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
