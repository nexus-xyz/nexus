import type { PlanAccount, PlanMaker } from '@/models/plans'

const FIRST = ['claude', 'codex']
const rank = ({ agent, missing }: PlanMaker) => (missing ? 10 : 0) + (FIRST.includes(agent) ? FIRST.indexOf(agent) : FIRST.length)
/** Claude and ChatGPT first, and those that are not on this computer last. */
export const inOrder = (makers: readonly PlanMaker[]) => [...makers].sort((a, b) => rank(a) - rank(b))

export const isConnected = ({ accounts }: PlanMaker) => accounts.some(({ connected }) => connected)
/** Signed in on this computer. One that is not runs only cloud sessions. */
export const isHere = ({ id }: PlanAccount) => !/^(c|pln)_/.test(id)
/** "Claude Max, ana@acme.com": the person knows by it which one they approve. */
export const whose = ({ plan }: PlanMaker, account: PlanAccount) => [account.plan ?? `${plan} plan`, account.email].filter(Boolean).join(', ')
export const nameOf = ({ plan }: PlanMaker, account: PlanAccount) => account.email ?? account.plan ?? `${plan} plan`

/** Its maker ended the connection. */
export const endedWords = ({ plan }: PlanMaker, { ended }: PlanAccount) => (ended ? `${plan} disconnected this account` : undefined)

/** The page has the code already, so nobody types it. */
export function carries(link: string | null | undefined, code: string): boolean {
  if (!link || !URL.canParse(link)) return false
  const bare = (text: string) => text.replace(/[^a-z\d]/gi, '').toLowerCase()
  return !!bare(code) && [...new URL(link).searchParams.values()].some((value) => bare(value) === bare(code))
}

/** Under a maker's name. */
export function about(maker: PlanMaker): string {
  const { accounts, missing, signsIn, name, plan } = maker
  if (accounts.length > 1) return accounts.filter(isHere).length > 1 ? 'Pick an account for new sessions' : `${accounts.length} accounts`
  if (accounts[0]) return whose(maker, accounts[0])
  if (missing) return `${name} isn't installed yet`
  return signsIn ? `Use your ${plan} plan` : `Sign in to ${name} in a terminal`
}

/**
 * Where a connected plan runs sessions. The cloud is named only for the plans that the server takes there now. The app
 * runs Claude and ChatGPT plans in the cloud.
 */
export function runsWhere(makers: readonly Pick<PlanMaker, 'plan' | 'onlyHere'>[] | undefined, signedIn: boolean): string {
  if (!signedIn || !makers) return 'Your sessions run on a connected plan.'
  const cloud = makers.filter(({ onlyHere }) => !onlyHere)
  if (!cloud.length) return "Your sessions on this computer run on a connected plan. Cloud sessions run on your organization's key."
  if (cloud.length === makers.length) return 'Your sessions run on a connected plan, in the cloud too.'
  return `Your sessions run on a connected plan. In the cloud, only a ${cloud.map(({ plan }) => plan).join(' or ')} plan works.`
}

/** What the person must know of a plan whose sign-in stays with this app. Undefined: there is none. */
export function openWhen(makers: readonly Pick<PlanMaker, 'plan' | 'staysHere' | 'accounts'>[] | undefined, browser: boolean): string | undefined {
  const plan = makers?.find(({ staysHere, accounts }) => staysHere && accounts.some(({ connected }) => connected))?.plan
  return plan && `Your ${plan} sign-in stays ${browser ? 'in this browser' : 'on this computer'}. Keep Nexus open here when a cloud session starts or wakes, so that it can use the plan.`
}
