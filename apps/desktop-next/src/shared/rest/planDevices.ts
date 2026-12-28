import { GatewayError } from '../gateway'
import { refusalOf } from '../planLogins'
import { defineRest, type Rest } from './api'
import { list, obj, seg, str, strings } from './read'

// The signed-in devices that the person allowed to use their plan logins, once each, in Nexus on the web, and the
// cloud sessions that run on one (Gateway, `/v1/plan-logins`).

export interface PlanSession {
  id: string
  title?: string
}
export interface PlanDevice {
  id: string
  /** What the device called itself: text from outside. */
  name?: string
  /** The app that it says it is. */
  app?: string
  allowedAt?: string
  /** It is the one that asks. */
  here?: true
  /** The open sessions that it started on a plan. */
  sessions: PlanSession[]
}
export interface PlanDevices {
  devices: PlanDevice[]
  /** All of the person's open sessions on a plan, whichever device started them: what `stopSessions` stops. */
  sessions: PlanSession[]
}
/** Ids of sessions. */
export interface StoppedSessions {
  stopped: string[]
  /** These were to stop and still run. */
  failed: string[]
}

declare module './api' {
  interface RestApi {
    'planDevices.list': { params: void; result: PlanDevices }
    'planDevices.remove': { params: { id: string; stopSessions: boolean }; result: StoppedSessions }
    /** Stops all of them, and removes no device. */
    'planDevices.stopSessions': { params: void; result: StoppedSessions }
  }
}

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
