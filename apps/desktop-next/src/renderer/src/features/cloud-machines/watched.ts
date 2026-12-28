import type { Machine, MachinesChanged } from '@shared/nexus-kit/protocol/types'
import type { WatchItem } from '@shared/nexus-kit/protocol/client'
import type { CloudMachine } from '@shared/rest/cloud'

// The machines that the cloud server pushes (the `machines` feature), as the list the views read. Pure but for `title`.

/** The same reasons as Gateway's list names them. */
const REASONS: Record<string, string> = { notEnabled: 'not_enabled', longestRun: 'max_run' }
const at = (time: string | null | undefined) => (time ? Date.parse(time) : undefined)

export function machineOf(one: Machine, title: (session: string) => string | undefined): CloudMachine {
  return {
    id: one.id,
    name: one.name,
    session: one.session ?? '',
    title: (one.session && title(one.session)) || '',
    state: one.state,
    error: one.failure?.message ?? '',
    stopReason: one.sleepReason ? (REASONS[one.sleepReason] ?? one.sleepReason) : '',
    online: one.online,
    sleepAt: at(one.sleepAt),
    sleepingSince: at(one.sleepingSince),
    queuedUntil: at(one.queuedUntil),
    nextRunAt: at(one.nextRunAt),
    start: one.start?.flatMap(({ kind, startedAt, finishedAt }) => {
      const from = at(startedAt)
      return from === undefined ? [] : [{ kind, from, to: at(finishedAt) }]
    }),
    hold: one.hold ? { until: at(one.hold.until) } : null,
    work: one.work?.map(({ kind, label, ignored }) => ({ kind, label, ignored: ignored ?? undefined })),
    retry: one.failure?.retry ?? undefined,
    failure: one.failure ? { code: one.failure.code ?? undefined, step: one.failure.step ?? undefined } : undefined,
  }
}

/** Keeps the server's list. It answers the whole list once it is whole: after a connection it comes in pages. */
export function machineList() {
  let rows = new Map<string, Machine>()
  let filling = false
  return (item: WatchItem<MachinesChanged>): Machine[] | undefined => {
    if (item.kind !== 'push') return undefined
    const { reset, more, rows: changed = [], removed = [] } = item.push
    if (reset) rows = new Map()
    for (const row of changed) rows.set(row.id, row)
    for (const id of removed) rows.delete(id)
    filling = more === true
    // The bots' machines are theirs: the person sends them nothing.
    return filling ? undefined : [...rows.values()].filter((one) => !one.bot && one.kind === 'cloud')
  }
}

/** A machine that is up can lose its connection for a moment: its engine starts again. Nothing is said of it this long. */
export const GRACE = 15_000

/** Publishes each list, with a machine that only just went away still as it was. */
export function steady(publish: (machines: Machine[]) => void) {
  const away = new Map<string, number>()
  let timer: ReturnType<typeof setTimeout> | undefined
  const tell = (machines: Machine[]) => {
    clearTimeout(timer)
    let next = Infinity
    const shown = machines.map((one) => {
      if (one.state !== 'ready' || one.online !== false) return (away.delete(one.id), one)
      const from = away.get(one.id) ?? Date.now()
      away.set(one.id, from)
      const left = from + GRACE - Date.now()
      if (left <= 0) return one
      next = Math.min(next, left)
      return { ...one, online: true }
    })
    publish(shown)
    if (next < Infinity) timer = setTimeout(() => tell(machines), next)
  }
  return { tell, end: () => clearTimeout(timer) }
}
