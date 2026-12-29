import { cancelSignIn, signIn, useAccount } from '../account'
import { plain } from '../desktop'
import { failed } from '../notices'
import { deviceStore, scopedStore } from '../scope'
import { useSessionRow } from './lists'

// A cloud session on a stored plan is steered only by its person's own Nexus sign-in and by its own machines. Another
// sign-in, such as an API key or one from before Nexus recorded the app, still reads, stops and deletes it. No server
// says it beforehand, so the first refusal does (../change.ts).

export const PERSON_ONLY = 'plan_login_person_only'
export const PERSON_ONLY_WORDS = 'This session runs on a personal plan, so only its owner can continue it.'
const useOnly = scopedStore<Record<string, true>>(() => ({}))

export const markPersonOnly = (session: string) => useOnly.setState({ [session]: true })
export const isPersonOnly = (session: string) => !!useOnly.getState()[session]
/** The rule holds for a whole tree of sessions. */
export function usePersonOnly(session: string): boolean {
  const parent = useSessionRow(session)?.parent
  return useOnly((all) => !!all[session] || (!!parent && !!all[parent]))
}
/** Those on a plan that the person stopped all at once: none of them gets the plan again. Known from that stop, or from the first refusal. */
const useStoppedAll = scopedStore<Record<string, true>>(() => ({}))
export const markStopped = (sessions: readonly string[]) => useStoppedAll.setState(Object.fromEntries(sessions.map((id) => [id, true as const])))
export const usePlanStopped = (session: string): boolean => useStoppedAll((all) => !!all[session])

/** Whether `signInOnceMore` waits for the browser. Every place that offers it shows the same one. */
export const useSigningInAgain = deviceStore<boolean>(() => false)
let run = 0
const over = () => {
  useSigningInAgain.setState(false, true)
  useAccount.setState({ device: null })
}
/** The same person, with a sign-in that says which app they use. Says itself why it did not work. */
export async function signInOnceMore() {
  const mine = ++run
  useSigningInAgain.setState(true, true)
  try {
    await signIn()
    useOnly.setState({}, true)
  } catch (refused) {
    const error = plain(refused)
    if (mine === run && !/cancel/i.test(error.message)) failed("Couldn't sign in")(error)
  } finally {
    if (mine === run) over()
  }
}
/** Nobody tells the app that the browser's tab was closed, so the person can end the wait. */
export function cancelSignInOnceMore() {
  run++
  over()
  void cancelSignIn()
}
