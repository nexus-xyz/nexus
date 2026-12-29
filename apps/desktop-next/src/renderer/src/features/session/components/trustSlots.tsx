import { asksOf } from '@shared/view-models/attention'
import { kept } from '@/models/kept'
import { part } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { useTurnsOn } from './turnsOn'

// Whether a session asks about its folder. Every session needs this much. The line itself loads when one does ask.

const Ask = part(() => import('./FolderTrust').then((m) => m.Ask))

/** The projects whose question the person put aside. Nothing was answered: the folder's settings stay off. */
const useAside = kept<true>('trust-aside')

/**
 * A session in a folder of this computer asks in one slim line over the message box. Put aside, or answered later, it is
 * a small shield in the session's bar. A yes takes two presses: one to read the question, one to answer.
 */
export const TrustLine = ({ session }: { session: string }) => <Asked session={session} aside={false} />
export const TrustShield = ({ session }: { session: string }) => <Asked session={session} aside />

function Asked({ session, aside }: { session: string; aside: boolean }) {
  const row = useSessionRow(session)
  const put = useAside((all) => !!all[row?.project ?? ''])
  // The agent works in no folder any more.
  if (row?.details?.worktree?.removed) return null
  // One question at a time: what the agent waits on now comes first, and this one after it.
  if (row && asksOf(row) > 0) return null
  if (row?.where.kind !== 'local' || row.kind === 'chat' || !row.project || !row.agent || row.customAgent || put !== aside) return null
  return <Due key={row.project} project={row.project} agent={row.agent} aside={aside} />
}

function Due({ project, agent, aside }: { project: string; agent: string; aside: boolean }) {
  const turnsOn = useTurnsOn(project, agent)
  return turnsOn ? <Ask project={project} agent={agent} aside={aside} onAside={() => useAside.put(project, true)} /> : null
}
