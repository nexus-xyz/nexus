import { GatewayError } from '../../gateway'
import { refusalOf } from '../../planLogins'
import { defineRest, type Rest } from '../api'
import type { PlanDevice, PlanSession, StoppedSessions } from '../planDevices'
import { list, obj, seg, str, strings } from '../read'

const PATH = '/v1/plan-logins/devices'
const sessionsOf = (value: unknown): PlanSession[] => list(value).flatMap((each) => (str(each.id) ? [{ id: str(each.id), title: str(each.title) || undefined }] : []))
const deviceOf = (value: unknown): PlanDevice[] => {
  const one = obj(value)
  // One without the yes is only a sign-in.
  if (!str(one.id) || !str(one.allowedAt)) return []
  return [{ id: str(one.id), name: str(one.name) || undefined, app: str(one.app) || undefined, allowedAt: str(one.allowedAt), ...(one.thisDevice === true && { here: true as const }), sessions: sessionsOf(one.sessions) }]
}
async function stopping(rest: Rest, path: string, body: object): Promise<StoppedSessions> {
  const answer = obj(
    await rest.post(path, body).catch((error: unknown) => {
      const why = refusalOf(error, '')
      throw why && error instanceof GatewayError ? new GatewayError(why, error.status, error.code, error.body) : error
    }),
  )
  return { stopped: strings(answer.stopped), failed: strings(answer.failed) }
}

export default defineRest<'planDevices'>({
  'planDevices.list': async (_, rest) => {
    const answer = obj(await rest.get(PATH))
    return { devices: list(answer.devices).flatMap(deviceOf), sessions: sessionsOf(answer.sessions) }
  },
  'planDevices.remove': ({ id, stopSessions }, rest) => stopping(rest, `${PATH}/${seg(id)}/remove`, { stopSessions }),
  'planDevices.stopSessions': (_, rest) => stopping(rest, '/v1/plan-logins/stop-sessions', {}),
})
