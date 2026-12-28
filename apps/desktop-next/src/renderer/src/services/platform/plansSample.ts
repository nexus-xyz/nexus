import { type Logins, readLogins } from '@shared/planLogins'
import type { Gateway } from '@shared/gateway'
import type { Approving, PlanApproval, PlansView } from '@shared/contract'

// Connecting a plan in `npm run dev:web`, as src/host/plans does it: somebody approves after a moment. No token anywhere.
// The page reads this at its start, so what a person does with a plan is a part of its own: ./plansActsSample.ts.

/** What a picture begins with, in place of what the world's server says. `next`: how each approval ends there. */
export const given = (globalThis as { samplePlans?: Partial<PlansView> & { next?: Partial<Approving> } }).samplePlans
const kept = given ?? {}
const OF_WORLD = 'c_pln_'

/** What ./plansActsSample.ts changes. */
export const has: Pick<PlansView, 'offers' | 'confirm'> & { approvals: PlanApproval[]; approving: Approving[]; machines: NonNullable<PlansView['machines']> } = {
  approvals: kept.approvals ?? [],
  approving: kept.approving ?? [],
  machines: kept.machines ?? {},
  offers: given && !given.bots ? { claude: 'on', codex: 'on', ...given.offers } : {},
  confirm: given?.confirm,
}
/** The world's own logins count from the start: `rest: { planLogins }`. */
let read = !!given

let signInAgain = !!given?.signInAgain
export const readAgain = () => void (read = !!given)

export const now = (): PlansView => {
  const { confirm, ...rest } = has
  return { ...rest, ...(signInAgain && { signInAgain }), ...(confirm && { confirm }), ...(!has.offers.claude && has.approvals.some(({ agent, kept }) => agent === 'claude' && kept === 'computer') && { bots: true }) }
}
export async function view(gateway: Gateway): Promise<PlansView> {
  if (!read) {
    const answer: Logins = await readLogins(gateway).catch(() => ({ offers: {}, logins: [] }))
    signInAgain = !!answer.signInAgain
    has.confirm = answer.confirm
    if (!read) [has.offers, has.approvals, read] = [answer.offers, [...answer.logins.map(mine), ...has.approvals.filter(({ id, kept }) => kept !== 'server' && !id.startsWith(OF_WORLD))], true]
  }
  return now()
}
/** Claude's stay with the device, so the world's stand for what this one has. One that the world has no more was disconnected here. */
const mine = (one: PlanApproval): PlanApproval => (one.agent === 'claude' ? { ...one, id: `c_${one.id}`, kept: 'computer' } : one)
