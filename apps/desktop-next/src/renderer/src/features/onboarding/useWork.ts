import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef, useState } from 'react'
import { useAccess } from '@/models/access'
import { stopConsent, watchConsent } from '@/models/consent'
import { plain } from '@/models/desktop'
import { call } from '@/services/platform'
import type { AccountScope } from '@shared/rest/connectorConsent'
import { type Source, SOURCES, type Standing, standingOf } from './sources'

export const useAccounts = (reads: boolean) => useQuery({ queryKey: ['connections', 'mine'], queryFn: () => call('connections.list'), enabled: reads, refetchOnWindowFocus: 'always' })

/** A way through the browser that is under way. */
interface Trip {
  connector: string
  scope: AccountScope
}

/** The places of the person's work, and the way through the browser to each. */
export function useWork() {
  const client = useQueryClient()
  const access = useAccess()
  const accounts = useAccounts(true)
  const catalog = useQuery({ queryKey: ['connections', 'catalog'], queryFn: () => call('connections.catalog') })
  const [trips, setTrips] = useState<Record<string, Trip | undefined>>({})
  const [error, setError] = useState<string>()
  const here = useRef(true)
  useEffect(() => ((here.current = true), () => void (here.current = false)), [])

  const known = !!accounts.data && !!catalog.data && access.known
  const may = { own: access.can('connections.manage_own'), org: access.can('policy.manage') }
  const rows = SOURCES.flatMap((source) => {
    const standing = known ? standingOf(source, catalog.data!, accounts.data!, may) : undefined
    return known && !standing ? [] : [{ source, standing, waits: !!trips[source.id] }]
  })

  const connect = async ({ id, name }: Source, { missing, scopes }: Standing) => {
    const [connector, ...others] = missing
    if (!connector || trips[id]) return
    const trip: Trip = { connector, scope: scopes[0]! }
    const over = () => setTrips((all) => (all[id] === trip ? { ...all, [id]: undefined } : all))
    setError(undefined)
    setTrips((all) => ({ ...all, [id]: trip }))
    try {
      const before = await call('connections.verified')
      const url = await addressOf(trip, scopes, others)
      await call('app.openExternal', { url })
      const again = before.find((one) => one.connector === connector && (one.scope === 'org') === (trip.scope === 'org') && one.status === 'needs_reconnect')
      await watchConsent(client, { connector: { id: connector, name }, with: others, scope: trip.scope, reconnect: again?.account, before, shown: () => here.current })
      if (here.current && joinedNow(client.getQueryData(['connections', 'mine']), missing)) void call('app.comeForward')
    } catch (refused) {
      setError(`Couldn't connect ${name}. ${plain(refused).message}`)
    }
    over()
  }
  const stop = ({ id }: Source) => {
    const trip = trips[id]
    if (trip) stopConsent(trip.connector, trip.scope)
    setTrips((all) => ({ ...all, [id]: undefined }))
  }
  const [retrying, setRetrying] = useState(false)
  const unread = (!catalog.data && catalog.error) || (!accounts.data && accounts.error)
  const retry = async () => {
    setRetrying(true)
    try {
      await Promise.all([!catalog.data && catalog.refetch(), !accounts.data && accounts.refetch()])
    } finally {
      setRetrying(false)
    }
  }
  return {
    rows, known, connect, stop,
    retry: unread || retrying ? retry : undefined,
    retrying,
    error: unread ? `Couldn't read your connectors. ${plain(unread).message}` : error,
  }
}

const joinedNow = (accounts: { connector: string; status: string }[] | undefined, missing: readonly string[]) => !!accounts?.some((one) => missing.includes(one.connector) && one.status === 'active')

/** Where to approve it. A service can take the organization's account here and not a person's, which only it says. */
async function addressOf(trip: Trip, scopes: readonly AccountScope[], others: readonly string[]): Promise<string> {
  let refused: unknown = new Error('Nexus sent no address to approve it at.')
  for (const scope of scopes) {
    trip.scope = scope
    try {
      const { url } = await call('connections.oauth', { connector: trip.connector, ...(scope === 'org' && { scope }), ...(others.length && { with: [...others] }) })
      if (url) return url
    } catch (error) {
      refused = error
    }
  }
  throw refused
}
