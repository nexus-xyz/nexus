import type { Schedule, SchedulesChanged } from '@shared/nexus-kit/protocol/types'
import type { Watch } from '@shared/nexus-kit/protocol/client'
import { core } from '@/services/core'
import { platform } from '@/services/platform'
import { ask } from './change'
import { onScopeReset, scopedStore } from './scope'

// The scheduled sessions of this computer, live. Its engine keeps and runs them, and lists `schedules` when it does.

interface Schedules {
  /** Whether this engine has them. Undefined: it did not say yet. */
  on?: boolean
  list: readonly Schedule[]
  loaded: boolean
  /** The engine does not know yet whose sign-in it has, so schedules can be missing. Each push says it anew. */
  unsure?: boolean
  /** The engine refused or ended the watch: nothing more comes until the person asks again. */
  failed?: string
}
export const useSchedules = scopedStore<Schedules>(() => ({ list: [], loaded: false }))

/** The list after a push. The newest schedule comes last, as the engine lists them. */
export function changed(list: readonly Schedule[], { reset, schedules = [], removed = [] }: SchedulesChanged): readonly Schedule[] {
  const was = reset ? [] : list.filter(({ id }) => !removed.includes(id))
  const known = new Set(was.map(({ id }) => id))
  return [...was.map((one) => schedules.find(({ id }) => id === one.id) ?? one), ...schedules.filter(({ id }) => !known.has(id))]
}

let watch: Watch | undefined
let stop: (() => void) | undefined

function begin() {
  if (watch || !useSchedules.getState().on) return
  watch = core('local').watchSchedules((item) => {
    if (item.kind === 'push') useSchedules.setState(({ list }) => ({ list: changed(list, item.push), loaded: true, unsure: !!item.push.personUnknown, failed: undefined }))
    if (item.kind !== 'ended') return
    watch = undefined
    useSchedules.setState({ failed: 'The background service on this computer stopped sending them.' })
  })
}

/** "Try again" after a list that did not load. */
export function retrySchedules() {
  useSchedules.setState({ failed: undefined })
  begin()
}

function start() {
  watch?.end()
  stop?.()
  watch = stop = undefined
  if (!platform().has.localEngine) return useSchedules.setState({ on: false })
  stop = core('local').statusChanges(({ kind }) => {
    if (kind !== 'up') return
    useSchedules.setState({ on: !!core('local').hello()?.features?.includes('schedules') })
    begin()
  })
}
onScopeReset(start)

/** A schedule that a call answered, before the watch brings it. */
const take = (schedule: Schedule) => useSchedules.setState(({ list }) => ({ list: changed(list, { schedules: [schedule] }) }))

export type NewSchedule = Omit<Parameters<typeof ask<'addSchedule'>>[2], 'idempotencyKey'>
export type ScheduleChange = Omit<Parameters<typeof ask<'updateSchedule'>>[2], 'idempotencyKey' | 'schedule'>

export async function addSchedule(schedule: NewSchedule) {
  const answer = await ask('local', 'addSchedule', schedule)
  take(answer.schedule)
  return answer.schedule
}
export async function updateSchedule(schedule: string, change: ScheduleChange) {
  take((await ask('local', 'updateSchedule', { schedule, ...change })).schedule)
}
export async function deleteSchedule(schedule: string) {
  await ask('local', 'deleteSchedule', { schedule })
  useSchedules.setState(({ list }) => ({ list: changed(list, { removed: [schedule] }) }))
}
/** Answers the row of the session that it started. */
export const runSchedule = async (schedule: string) => (await ask('local', 'runSchedule', { schedule })).row
export const promptOf = async (schedule: string) => (await ask('local', 'getSchedule', { schedule })).prompt
/** On: a new token, which only this answer has. It goes to the screen once and is kept nowhere. */
export const setWebhook = async (schedule: string, on: boolean) => (await ask('local', 'setScheduleWebhook', { schedule, on })).webhook ?? undefined
