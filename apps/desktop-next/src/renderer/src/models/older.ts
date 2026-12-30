import { CallError } from '@shared/nexus-kit/protocol/client'
import { queryClient } from '@/services/query'
import type { CloudMachine } from '@shared/rest/cloud'
import { dropNotices, notify } from './notices'
import { scopedStore } from './scope'
import { knownSession } from './sessions/lists'

// A cloud machine can run an older program than its server, and then refuses a call with `unknown_call`. That is said in
// plain words, and remembered for the session: it isn't asked again until its machine has started again. Only a refusal
// marks, and never a session on this computer.

export const OLDER = "This cloud machine can't do that yet."

const useOlder = scopedStore<Record<string, true | undefined>>(() => ({}))
const keyOf = (session: string, call: string) => `${session} ${call}`
const among = (all: Record<string, true | undefined>, session: string, calls: readonly string[]) => calls.some((one) => all[keyOf(session, one)])

export const isOlder = (session: string, ...calls: string[]) => among(useOlder.getState(), session, calls)
export const useIsOlder = (session: string, ...calls: string[]) => useOlder((all) => among(all, session, calls))

/** What a call to an older machine fails with, whether it was just refused or is not sent again. */
export const olderError = () => new CallError('refused', OLDER, { type: 'invalid_request_error', code: 'unknown_call', message: OLDER })
export const saidOlder = (error: unknown) => error instanceof CallError && error.message === OLDER

/** Notes a refusal by the machine. False: it is another error, or the session is not in the cloud. */
export function noteOlder(session: string, call: string, error: unknown): boolean {
  if (!(error instanceof CallError) || error.code !== 'unknown_call' || knownSession(session)?.row.where.kind !== 'cloud') return false
  useOlder.setState({ [keyOf(session, call)]: true })
  return true
}

// A machine that sleeps or starts may wake with a newer program.
queryClient.getQueryCache().subscribe((event) => {
  if (event.type !== 'updated' || event.action.type !== 'success' || event.query.queryKey[0] !== 'cloud-machines') return
  const awake = ((event.query.state.data as CloudMachine[] | null) ?? []).filter(({ state }) => state !== 'ready').map(({ session }) => session)
  const all = useOlder.getState()
  const kept = Object.entries(all).filter(([key]) => !awake.includes(key.split(' ')[0]!))
  if (kept.length < Object.keys(all).length) useOlder.setState(Object.fromEntries(kept), true)
})

/** No side chat on this machine. */
export function sayNoSideChat() {
  const title = "Couldn't open a side chat"
  dropNotices(title)
  notify(title, { tone: 'error', description: OLDER, stays: true })
}
