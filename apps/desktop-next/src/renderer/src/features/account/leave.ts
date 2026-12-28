import type { PlanSession } from '@shared/rest/planDevices'
import { signOut } from '@/models/account'
import { useKept } from '@/models/cloudPlans'
import { openOverlay } from '@/models/overlay'
import { samePerson } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { core } from '@/services/core'
import { call, platform } from '@/services/platform'

/** A sign-out waits no longer than this for the server's list. */
const WAIT = 3_000
const nothing = <T>(value: T) => new Promise<T>((done) => setTimeout(() => done(value), WAIT))

/** The person's cloud sessions that run on a plan now. None where the server keeps no plans, or does not answer. */
async function onPlans(): Promise<PlanSession[]> {
  const read = async () => {
    const view = useKept.getState().view ?? (await call('plans.state'))
    // Also with each plan switched off: what runs on one then runs on.
    return Object.keys(view.offers).length ? (await call('planDevices.list')).sessions : []
  }
  return Promise.race([read().catch(() => []), nothing<PlanSession[]>([])])
}

/** Whether an agent works on this computer that the sign-out would stop. An engine from before that word stops none. */
const stopsHere = () =>
  platform().has.localEngine && !!core('local').hello()?.features?.includes('signOutStopsAgents') && [...useLists.getState().sessions.values()].some(({ server, row }) => server === 'local' && row.busy)

/** Signs out. Sessions that go on without this app are said first: after it nobody here can stop them. So is work that it stops. `asks`: also with none, because the button is in plain sight. */
export async function leave(asks: boolean) {
  const same = samePerson()
  const sessions = await onPlans()
  if (!same()) return
  const works = stopsHere()
  if (asks || works || sessions.length) openOverlay('sign-out', { sessions, works })
  else await signOut()
}
