import { beforeEach, expect, it, vi } from 'vitest'
import type { PlansView } from '@shared/contract'

// A send that comes before the app knows who pays: it waits, and never lets Nexus pay without a word.

let view: PlansView
/** The app on a computer. A browser gives no machine a plan. */
let localEngine = true
let access: (() => unknown) | undefined
let news: (view: PlansView) => void = () => {}
vi.mock('@/services/platform', () => ({
  platform: () => ({ has: { localEngine } }),
  on: (event: string, listener: typeof news) => (event === 'plans.state' && (news = listener), () => {}),
  call: async (method: string) => {
    if (method === 'plans.state') return view
    if (method === 'agents.access' && access) return access()
    throw new Error('offline')
  },
}))
const { notSeen, payNow } = await import('./payNow')
const { plansNow } = await import('@/models/cloudPlans')
const { queryClient } = await import('@/services/query')
/** The first look listens to the host's news. */
view = { approvals: [], approving: [], offers: {} }
await plansNow()
const known = (more: Partial<PlansView> = {}): PlansView => ({ approvals: [], approving: [], offers: { claude: 'on' }, ...more })
const route = (route: string) => () => ({ plansAllowed: true, agents: [{ agent: 'claude', route }] })
beforeEach(() => queryClient.clear())
/** What the host says now. */
const says = (next: PlansView) => news((view = next))

it('waits until the server said what it keeps', async () => {
  says(known({ reading: true, offers: {} }))
  access = route('subscription')
  const pay = payNow('claude', undefined)
  await new Promise((resolve) => setTimeout(resolve, 10))
  says(known({ approvals: [{ id: 'pln_1', agent: 'claude', kept: 'server' }] }))
  expect(await pay).toEqual({ kind: 'plan', login: 'pln_1' })
})
it('does not start on Nexus credits when a plan was to pay and nobody can say whether it does', async () => {
  says(known({ unread: true, offers: {} }))
  access = route('subscription')
  await expect(payNow('claude', undefined)).rejects.toThrow("didn't start")
  access = undefined
  queryClient.clear()
  await expect(payNow('claude', undefined)).rejects.toThrow("didn't start")
  // The person said Nexus, or it is their usual payer.
  expect(await payNow('claude', null)).toMatchObject({ kind: 'nexus' })
  access = route('gateway')
  queryClient.clear()
  expect(await payNow('claude', undefined)).toMatchObject({ kind: 'nexus' })
})
it('while the server keeps none, a plan of this computer pays, and in a browser Nexus does', async () => {
  access = route('subscription')
  says(known({ offers: {}, approvals: [{ id: 'c_1', agent: 'claude', kept: 'computer' }] }))
  expect(await payNow('claude', undefined)).toEqual({ kind: 'plan', login: 'c_1' })
  // The organization said no, or the server has plans off: the person hears it before Nexus credits pay.
  for (const offer of ['organization', 'off'] as const) {
    says(known({ offers: { claude: offer }, approvals: [{ id: 'c_1', agent: 'claude', kept: 'computer' }] }))
    expect(await payNow('claude', undefined)).toEqual({ kind: 'off' })
    expect(await payNow('claude', null)).toEqual({ kind: 'nexus', untaken: true })
    // Nobody who never connected one is asked.
    says(known({ offers: { claude: offer } }))
    expect(await payNow('claude', undefined)).toEqual({ kind: 'nexus', untaken: true })
    expect(await payNow('claude', 'pln_1')).toEqual({ kind: 'off' })
  }
  localEngine = false
  says(known({ offers: {} }))
  queryClient.clear()
  access = undefined
  expect(await payNow('claude', undefined)).toEqual({ kind: 'nexus', untaken: true })
  localEngine = true
})
it('Claude runs on the plan that this app keeps, where the server takes it', async () => {
  const here = { approvals: [{ id: 'c_1', agent: 'claude', kept: 'computer' as const }] }
  says(known(here))
  access = route('subscription')
  expect(await payNow('claude', undefined)).toEqual({ kind: 'plan', login: 'c_1' })
  says(known({ ...here, offers: { claude: 'off' } }))
  expect((await payNow('claude', undefined)).kind).not.toBe('plan')
})
it('never takes another account for one that was picked and is gone', async () => {
  says(known({ approvals: [{ id: 'pln_1', agent: 'claude', kept: 'server' }] }))
  access = route('subscription')
  expect(await payNow('claude', 'pln_gone')).toEqual({ kind: 'connect', other: true })
})
it('a start on a payer that was not on the screen yet names it first', () => {
  says(known({ approvals: [{ id: 'pln_1', agent: 'claude', kept: 'server', email: 'ana@acme.com' }] }))
  expect(notSeen('claude', { kind: 'plan', login: 'pln_1' }).message).toBe('This session will use your Claude plan (ana@acme.com).')
  expect(notSeen('codex', { kind: 'nexus' }).message).toBe("This session will use your organization's key.")
})
