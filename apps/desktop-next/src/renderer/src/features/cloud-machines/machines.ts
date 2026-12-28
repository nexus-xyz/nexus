import { useQuery } from '@tanstack/react-query'
import { useEffect, useSyncExternalStore } from 'react'
import { useSignedIn } from '@/models/account'
import { scopedStore } from '@/models/scope'
import { knownSession } from '@/models/sessions'
import { core } from '@/services/core'
import { kept } from '@/models/kept'
import type { CloudMachine } from '@shared/rest/cloud'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { isComing, startTook, usualMinutes } from './state'

// The person's cloud machines. A server with the `machines` feature pushes each change; from an older one Gateway's list
// is read by the clock. Both fill one query.

export const KEY = ['cloud-machines']
const query = { queryKey: KEY, queryFn: () => call('cloud.machines'), retry: false }

/** The server ended the watch: read by the clock from then on. */
const useRefused = scopedStore(() => ({ refused: false }))

const onStatus = (changed: () => void) => core('cloud').statusChanges(changed)
const offers = () => !!core('cloud').hello()?.features?.includes('machines')
/** Whether the cloud server pushes the machines. */
export const usePushed = () => {
  const offered = useSyncExternalStore(onStatus, offers)
  const refused = useRefused((s) => s.refused)
  return offered && !refused
}

/** How long the person's last starts took, for "usually about 2 min". */
const useTook = kept<{ machine: string; took: number }[]>('cloud-starts')
function remember(machines: readonly CloudMachine[]) {
  const had = useTook.getState().last ?? []
  const more = machines.flatMap((one) => {
    const took = startTook(one)
    return took === undefined || had.some(({ machine }) => machine === one.id) ? [] : [{ machine: one.id, took }]
  })
  if (more.length) useTook.put('last', [...had, ...more].slice(-20))
}
export const useUsual = () => usualMinutes((useTook((s) => s.last) ?? []).map(({ took }) => took))

let users = 0
let end: (() => void) | undefined

/** One watch for all who look. Answers what gives it back. */
function hold() {
  if (users++ === 0) {
    let over = false
    let stop: (() => void) | undefined
    end = () => {
      over = true
      stop?.()
    }
    void import('./watched').then(({ machineList, machineOf, steady }) => {
      if (over) return
      const list = machineList()
      const calm = steady((all) => {
        const machines = all.map((one) => machineOf(one, (session) => knownSession(session)?.row.title))
        remember(machines)
        queryClient.setQueryData(KEY, machines)
      })
      const watch = core('cloud').watchMachines((item) => {
        if (item.kind === 'ended') return useRefused.setState({ refused: true })
        const machines = list(item)
        if (machines) calm.tell(machines)
      })
      // A reading under way must not come after the push.
      void queryClient.cancelQueries({ queryKey: KEY })
      stop = () => (calm.end(), watch.end())
    })
  }
  return () => {
    if (--users === 0) end?.()
  }
}

/** Keeps the list fresh while this is on screen. */
export function useMachines(enabled = true) {
  const signedIn = !!useSignedIn()
  const pushed = usePushed()
  const on = signedIn && enabled
  useEffect(() => (on && pushed ? hold() : undefined), [on, pushed])
  return useQuery({ ...query, enabled: on && !pushed, refetchInterval: ({ state }) => (state.data?.some((one) => isComing(one) || one.state === 'stopping') ? 2_000 : 60_000) })
}

/** The machine of a session, from the list that something else keeps fresh. */
export function useMachine(session: string | undefined) {
  return useQuery({ ...query, enabled: false, select: (all) => (session ? all?.find((one) => one.session === session) : undefined) }).data
}

/** The same now, for a menu that opens. */
export const machineNow = (session: string) => queryClient.getQueryData<CloudMachine[] | null>(KEY)?.find((one) => one.session === session)
