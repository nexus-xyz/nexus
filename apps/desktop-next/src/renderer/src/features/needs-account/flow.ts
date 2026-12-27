import type { DeviceCode } from '@shared/contract'
import { cancelSignIn, signIn, useAccount } from '@/models/account'
import { plain } from '@/models/desktop'
import { deviceStore } from '@/models/scope'

// A sign-in that somebody without an account began inside the app. The app stays open under it: the code shows in the
// card where they pressed.

interface Flow {
  /** The card that it began in. */
  at?: string
  error?: string
}
export const useFlow = deviceStore<Flow>(() => ({}))
let run = 0

export async function begin(at: string, then?: () => void) {
  const mine = ++run
  useFlow.setState({ at, error: undefined })
  try {
    await signIn()
    if (mine !== run) return
    useFlow.setState({ at: undefined })
    whenIn(then)
  } catch (refused) {
    if (mine !== run) return
    const { message } = plain(refused)
    useFlow.setState({ at: undefined, error: undefined })
    if (!/cancel/i.test(message)) useFlow.setState({ at, error: message })
  } finally {
    if (mine === run) useAccount.setState({ device: null })
  }
}

/** The answer can be here before the news of who it is, which makes all of the person's state new. */
function whenIn(then?: () => void) {
  if (!then) return
  if (useAccount.getState().auth.status === 'signed-in') return then()
  const stop = useAccount.subscribe(({ auth }) => auth.status === 'signed-in' && (stop(), then()))
}

export function cancel() {
  run++
  useFlow.setState({ at: undefined, error: undefined })
  useAccount.setState({ device: null })
  void cancelSignIn()
}

export type Step = { kind: 'offer'; error?: string } | { kind: 'asking' } | { kind: 'code'; device: DeviceCode }
/** What the card `at` shows. */
export function stepOf(at: string, flow: Flow, device: DeviceCode | null): Step {
  if (flow.at !== at) return { kind: 'offer' }
  if (flow.error) return { kind: 'offer', error: flow.error }
  return device ? { kind: 'code', device } : { kind: 'asking' }
}
