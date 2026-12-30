import { useQuery, useQueryClient } from '@tanstack/react-query'
import { downAfter } from './reach'
import { useEffect, useState, useSyncExternalStore } from 'react'
import { useSignedIn, useStanding } from '@/models/account'
import { core, limits, refusesOrg } from '@/services/core'
import type { Limited } from '@/services/limits'
import { readJson, writeJson } from '@/services/persist'
import { call, platform } from '@/services/platform'

/** Failures may pass by themselves: offline counts once it lasted this long. */
const SETTLE = 4_000

let unreached = false
const look = () => {
  const status = core('cloud').status()
  // A server that says no is there.
  unreached = !refusesOrg(status) && downAfter(unreached, status.kind)
}

const subscribe = (changed: () => void) => {
  window.addEventListener('online', changed)
  window.addEventListener('offline', changed)
  look()
  const stop = core('cloud').statusChanges(() => (look(), changed()))
  const limited = limits.changes(changed)
  return () => {
    window.removeEventListener('online', changed)
    window.removeEventListener('offline', changed)
    if (typeof stop === 'function') stop()
    limited()
  }
}

/** The computer is off the network, or the connection to Nexus has been down for a while. */
export function useOffline() {
  const outage = useOutage()
  return !!outage && outage !== 'some'
}

/** The computer is off the network, Nexus is away, or it holds back this whole tab or some of its calls for a while
 *  (services/limits.ts). Undefined: none of these. */
export type Outage = 'network' | 'server' | Exclude<Limited, undefined>
const outageNow = (): Outage | '' => (!navigator.onLine ? 'network' : limits.now() === 'tab' ? 'tab' : unreached ? 'server' : (limits.now() ?? ''))

export function useOutage(): Outage | undefined {
  const signedIn = !!useSignedIn()
  const down = useSyncExternalStore(subscribe, outageNow)
  const [since, setSince] = useState(false)
  useEffect(() => {
    if (!down) return
    const timer = setTimeout(() => setSince(true), SETTLE)
    return () => {
      clearTimeout(timer)
      setSince(false)
    }
  }, [down])
  return signedIn && down && (down === 'network' || since) ? down : undefined
}

export function useNotices() {
  const account = useSignedIn()
  // Until it is known who is here, the question would be asked a second time a moment later.
  const known = useStanding() !== 'checking'
  const client = useQueryClient()
  const offline = useOffline()
  // A refused connection may be a withdrawn build: ask at once.
  useEffect(() => void (offline && client.invalidateQueries({ queryKey: ['notices'] })), [offline, client])
  const read = useQuery({ queryKey: ['notices', account?.gateway, account?.org], queryFn: () => call('notices.list'), enabled: known, refetchInterval: (query) => (query.state.data?.after ?? 900) * 1000, refetchIntervalInBackground: true, retry: false })
  const server = useQuery({ queryKey: ['server-notice'], queryFn: () => call('app.serverNotice'), enabled: platform().has.desktop, refetchInterval: 3_600_000, refetchIntervalInBackground: true })
  const [dismissed, setDismissed] = useState(() => readJson<string[]>('notices-dismissed', [], Array.isArray as (value: unknown) => value is string[]))
  const notice = read.data?.notices.find((one) => !one.dismissed && !dismissed.includes(one.id))
  const dismiss = (id: string) => {
    const next = [...dismissed, id].slice(-100)
    writeJson('notices-dismissed', next)
    setDismissed(next)
    // Gateway hides it on the person's other devices. This computer has it either way.
    if (account) void call('notices.dismiss', { id }).catch(() => {})
  }
  return { revoked: read.data?.revoked, notice, server: server.data ?? undefined, dismiss, checking: read.isFetching, checkFailed: read.isRefetchError, again: () => void read.refetch() }
}
