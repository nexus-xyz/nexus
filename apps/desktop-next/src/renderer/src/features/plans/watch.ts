import { lookAtPlans, useKept } from '@/models/cloudPlans'
import { useLists } from '@/models/sessions'
import { call } from '@/services/platform'

// Claude's sign-in stays with this app, so a cloud session that begins to work may wait for it, also one that no window
// shows: a subsession, or one that the person continues from their phone.

const working = new Set<string>()
export function giveToWorking({ sessions }: ReturnType<typeof useLists.getState>) {
  const begun: string[] = []
  for (const [id, { row, server }] of sessions) {
    if (server !== 'cloud') continue
    const works = row.agent === 'claude' && row.details?.provider !== 'nexus' && (row.busy || row.state === 'starting')
    if (!works) working.delete(id)
    else if (!working.has(id)) begun.push(id)
  }
  if (!begun.length) return
  const { view } = useKept.getState()
  // Its answer brings this here again.
  if (!view) return lookAtPlans()
  for (const id of begun) working.add(id)
  if (!view.confirm && view.offers.claude === 'on' && view.approvals.some(({ agent, kept }) => agent === 'claude' && kept === 'computer')) for (const session of begun) void call('plans.give', { session, woke: true }).catch(() => {})
}
/** Loaded after the first view, so it also looks at the sessions that were listed before it. */
export function watchWorking() {
  useLists.subscribe(giveToWorking)
  useKept.subscribe(({ view }, before) => view && !before.view && giveToWorking(useLists.getState()))
  giveToWorking(useLists.getState())
}
