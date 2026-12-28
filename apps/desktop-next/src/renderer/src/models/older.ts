import { CallError } from '@shared/nexus-kit/protocol/client'
import { uiUrlFor, webSite } from '@shared/webUrl'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import type { CloudMachine } from '@shared/rest/cloud'
import { useAccount } from './account'
import { dropNotices, failed, notify } from './notices'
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

/** The session's page on the website, which still has what an older machine lacks here. */
async function websiteOf(session: string): Promise<string | undefined> {
  // Loaded here: it reads the document as it loads, and many tests of the models have none.
  const { orgPath, site } = await import('@/services/site')
  const page = `/sessions/${encodeURIComponent(session)}?view=website`
  if (site) return `${location.origin}${orgPath(site.org)}${page}`
  const { auth } = useAccount.getState()
  if (auth.status !== 'signed-in') return undefined
  const { ui, gateway, orgSlug, org } = auth.account
  return `${webSite(ui ?? uiUrlFor(gateway))}/app/${encodeURIComponent(orgSlug ?? org ?? '')}${page}`
}

/** No side chat on this machine: the website can still open one. */
export async function sayNoSideChat(session: string) {
  const url = await websiteOf(session)
  const title = "Couldn't open a side chat"
  dropNotices(title)
  // The words go under a title: beside the action, a title of two lines would cut them.
  notify(title, { tone: 'error', description: OLDER, stays: true, action: url ? { label: 'Open on the website', run: () => void call('app.openExternal', { url }).catch(failed("Couldn't open the browser")) } : undefined })
}
