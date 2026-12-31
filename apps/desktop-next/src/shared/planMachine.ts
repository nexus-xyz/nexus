import type { PlanDelivery } from './contract'
import { type Gateway, GatewayError } from './gateway'
import { CONFIRM_DEVICE, ON_DEVICE, refusalOf, SESSION_STOPPED } from './planLogins'
import { sealFor } from './planSeal'
import type { PlanToken } from './planToken'
import { list, obj, seg, str } from './rest/read'

// Claude's token stays with the person: in the desktop app's keychain, or in their browser. It goes from there to the
// machine of each of their own sessions, sealed for that machine (./planSeal.ts). Nexus's servers carry it, keep nothing of
// it and cannot read it. The host of the desktop app and the website's page both use this.

/** A machine that takes longer to come up than this has another problem, which its own line says. */
export const UP_MS = 6 * 60_000

export interface Machine {
  id: string
  state: string
  online: boolean
  /** A server of the person's, or a bot's machine: no sign-in goes there. */
  barred: boolean
}
/** The machine that runs `session`. Undefined: none yet. */
export async function machineOf(gateway: Gateway, session: string): Promise<Machine | undefined> {
  // Only the private plan handoff looks up machines hidden from the personal list.
  const find = async (path: string) => list(await gateway.get(path), 'machines').find((one) => str(one.sessionId) === session)
  const found = (await find('/v1/cloud/machines')) ?? (await find('/v1/cloud/machines?includeChannelThreads=true').catch((error: unknown) => {
    // A Gateway without the private lookup can still be starting an ordinary machine.
    if (error instanceof GatewayError && error.status === 404) return undefined
    throw error
  }))
  return found && str(found.id) ? { id: str(found.id), state: str(found.state), online: found.hostOnline === true && str(found.state) === 'ready', barred: str(found.provider) === 'own' || !!found.managedBy } : undefined
}
const GONE = ['failed', 'gone']
const ASLEEP = ['sleeping', 'stopping']

/** The machine once it is up. Undefined: it gets nothing now. Asleep, it asks again when it wakes. `wakes`: its session
 *  works, so one that is still asleep is about to come up. */
export async function machineUp(gateway: () => Gateway, session: string, goesOn: () => boolean, every: number, wakes = false): Promise<Machine | undefined> {
  for (const until = Date.now() + UP_MS; goesOn() && Date.now() < until; await new Promise((resolve) => setTimeout(resolve, every))) {
    const machine = await machineOf(gateway(), session).catch((error: unknown) => {
      if (isAway(error)) return undefined
      throw error
    })
    if (machine && (machine.barred || GONE.includes(machine.state) || (!wakes && ASLEEP.includes(machine.state)))) return undefined
    if (machine?.online) return goesOn() ? machine : undefined
  }
  return undefined
}
/** Out of reach for a moment. */
const isAway = (error: unknown) => error instanceof GatewayError && (error.status === 0 || error.status >= 500)

/** The session is not one that waits for the person's app, or never will again, or something else asks the person first. */
const NOT_OURS = ['no_plan_login', 'session_ended', SESSION_STOPPED, CONFIRM_DEVICE]
/** The machine made a new key in between, or lost its connection. */
const ONCE_MORE = ['host_offline', 'plan_login_not_taken']
const TRIES = 5
/** The person stopped the session, and its machine did not hear of it yet. The login goes only to what still wants it after. */
const STOPPING = 'session_stopping'
const failed = (why: string): PlanDelivery => ({ state: 'failed', agent: 'claude', why })

/**
 * Gives the machine of `session` the token, if it wants one. Undefined: there is nothing to say of it. `missing`: it
 * waits, and `token` has none. `wakes`: as for `machineUp`.
 */
export async function giveSealed(gateway: () => Gateway, session: string, token: () => Promise<PlanToken | undefined>, goesOn: () => boolean, every: number, wakes = false): Promise<PlanDelivery | undefined> {
  const login = `/v1/sessions/${seg(session)}/plan-login`
  // Most sessions run on something else, and then there is nothing more to ask.
  if (str(obj(await gateway().get(login)).loginId) !== ON_DEVICE) return undefined
  const machine = await machineUp(gateway, session, goesOn, every, wakes)
  if (!machine) return undefined
  const at = `${login}/machine`
  let stops: number | undefined
  for (let tries = 1; ; tries++) {
    try {
      const answer = obj(await gateway().get(at))
      if (!goesOn()) return undefined
      // Stopped: nothing went there, and nobody waits for it.
      if (answer.wanted !== true) return stops ? undefined : { state: 'given', agent: 'claude', machine: machine.id }
      const own = await token()
      if (!goesOn()) return undefined
      if (!own) return { state: 'missing', agent: 'claude', machine: machine.id }
      const safe = gateway().forSecret()
      if (!safe) return failed("The connection to this Nexus server isn't encrypted, so your plan sign-in was not sent.")
      await safe.post(at, { sealed: await sealFor(str(answer.machine), str(answer.key), own.reveal()) })
      return { state: 'given', agent: 'claude', machine: machine.id }
    } catch (error) {
      const code = error instanceof GatewayError ? (error.code ?? '') : ''
      if (NOT_OURS.includes(code)) return undefined
      if (code === STOPPING) {
        stops ??= Date.now()
        if (!goesOn() || Date.now() - stops > UP_MS) return undefined
        await new Promise((resolve) => setTimeout(resolve, (error as GatewayError).retryAfterMs ?? 2_000))
        if (!goesOn()) return undefined
        tries--
        continue
      }
      if (tries < TRIES && goesOn() && (isAway(error) || ONCE_MORE.includes(code))) {
        await new Promise((resolve) => setTimeout(resolve, every))
        continue
      }
      const why = refusalOf(error, 'claude')
      if (why) return failed(why)
      throw error
    }
  }
}
