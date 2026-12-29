import { useAccount } from '@/models/account'
import { plansNow } from '@/models/cloudPlans'
import { useLists } from '@/models/sessions'
import { call, platformStarted } from '@/services/platform'
import { keepHere, stepsNow, useHere } from './state'

// The first run on the website: for somebody who has just signed up, once. Three things say so together, because each
// alone is also true of people who know Nexus: the account is new, no device said that they met Nexus, and they
// have no session. Without a clear answer the app opens. Loaded only for a new account (./register.ts).

/** The longest somebody looks at the place without a card, from when the app knows who they are. Long
 *  enough for a slow line: a card that comes over the open app would be worse, and without one a new
 *  person gets their first run only on the next load. */
const PATIENCE = 12_000

interface Known {
  firstOpen: boolean
  /** Archived ones count too. */
  sessions: number
}
export const isNew = ({ firstOpen, sessions }: Known) => firstOpen && sessions === 0

/** Resolves once `is` holds. */
const when = <T>(store: { getState(): T; subscribe(tell: (state: T) => void): () => void }, is: (state: T) => boolean) =>
  new Promise<void>((resolve) => {
    if (is(store.getState())) return resolve()
    const stop = store.subscribe((state) => is(state) && (stop(), resolve()))
  })

async function known(): Promise<Known> {
  // The steps depend on what plans connect here. Without that answer soon, the first one waits for it.
  const plans = Promise.race([plansNow(), new Promise((resolve) => setTimeout(resolve, PATIENCE / 2))])
  const [firstOpen] = await Promise.all([call('nexus.firstOpen'), when(useLists, ({ loaded }) => loaded.cloud), plans])
  return { firstOpen, sessions: useLists.getState().sessions.size }
}

/** Undefined: no clear answer in time. */
async function look(): Promise<Known | undefined> {
  // The features register before the app can ask a server.
  await platformStarted
  await when(useAccount, ({ auth }) => auth.status !== 'checking')
  if (useAccount.getState().auth.status !== 'signed-in') return undefined
  const late = new Promise<undefined>((resolve) => setTimeout(resolve, PATIENCE, undefined))
  return Promise.race([known().catch(() => undefined), late])
}

/** The app waits for it (`deciding`), and shows itself or the steps then. */
export async function decideOnWeb() {
  const found = await look()
  // They went on by themselves meanwhile.
  if (!useHere.getState().deciding) return
  if (!found) return useHere.setState({ deciding: false })
  keepHere(isNew(found) ? stepsNow()[0]! : 'done')
}
