import type { PlansView } from '@shared/contract'
import type { SessionRow } from '@shared/nexus-kit/protocol/types'
import { lookAtPlans, useKept } from '@/models/cloudPlans'
import { onScopeReset } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { core } from '@/services/core'
import { call } from '@/services/platform'

// Claude's sign-in stays with this app, so a cloud session that begins to work may wait for it, also one that no window
// shows: a subsession, one that the person left for another page, or one that they continue from their phone.

/** Those that were given it since they began to work. */
const working = new Set<string>()
/** The start waits for its person's sign-in, and its machine can have gone to sleep meanwhile. */
const waits = (row: SessionRow) => row.state === 'starting' && row.openPrompts > 0
/** This device has the plan, and its person said yes to it. */
const canGive = (view: PlansView | undefined) => !!view && !view.confirm && view.offers.claude === 'on' && view.approvals.some(({ agent, kept }) => agent === 'claude' && kept === 'computer')

let listens = false
/** While this app was away, as in sleep, a machine can have slept and come back. One that has the plan wants none. */
function giveAfterAway() {
  if (listens) return
  listens = true
  let up = true
  core('cloud').statusChanges(({ kind }) => {
    const back = kind === 'up' && !up
    up = kind === 'up'
    if (!back) return
    working.clear()
    giveToWorking()
  })
}
function giveToWorking() {
  const begun: SessionRow[] = []
  for (const [id, { row, server }] of useLists.getState().sessions) {
    if (server !== 'cloud') continue
    const works = row.agent === 'claude' && row.details?.provider !== 'nexus' && (row.busy || row.state === 'starting')
    if (!works) working.delete(id)
    else if (!working.has(id)) begun.push(row)
  }
  if (!begun.length) return
  const { view } = useKept.getState()
  // Its answer brings this here again.
  if (!view) return lookAtPlans()
  // They wait: the plan, or the yes, can come later.
  if (!canGive(view)) return
  for (const row of begun) {
    const session = row.id
    working.add(session)
    // Only a machine that is up can take it.
    if (waits(row) && row.where.kind === 'cloud' && row.where.machine) void call('cloud.wake', { machine: row.where.machine }).catch(() => {})
    void call('plans.give', { session, woke: true }).catch(() => {})
  }
  giveAfterAway()
}
/** Loaded after the first view, so it also looks at the sessions that were listed before it. */
export function watchWorking() {
  useLists.subscribe(giveToWorking)
  useKept.subscribe(({ view }, before) => view && (!before.view || (canGive(view) && !canGive(before.view))) && giveToWorking())
  // What was on its way for the person before does not go on.
  onScopeReset(() => working.clear())
  giveToWorking()
}
