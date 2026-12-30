import { defineLater } from './api'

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

export default defineLater<'planDevices'>(
  { 'planDevices.list': true, 'planDevices.remove': true, 'planDevices.stopSessions': true },
  async () => (await import('./planDevices/calls')).default,
)
