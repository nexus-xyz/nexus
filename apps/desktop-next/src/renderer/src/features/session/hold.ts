import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import type { Hold } from '@shared/nexus-agent/cards'
import type { HoldState } from '@shared/nexus-agent/settings'
import { useTick } from '@/lib/useTick'
import { now as clock } from '@/services/core'
import { call } from '@/services/platform'

// A message that was allowed goes out a few seconds later. Until then the person can take it back, and afterwards the
// line says how it ended (GPUI: write_undo.rs).

const DAY = 24 * 60 * 60_000
const LOOKS = 5
/** The service that sends it says when. */
const now = () => clock('nexus')

export const holdLine = (state: HoldState | undefined, left: number): string =>
  state === 'cancelled' ? 'Undone. Nothing was sent.' : state === 'sent' ? 'Sent' : state === 'failed' ? 'Not sent. It failed.' : left > 0 ? `Sending in ${left} s` : state === 'sending' ? 'Sending…' : 'Approved'

export const secondsLeft = ({ releaseAt }: Pick<Hold, 'releaseAt'>, now: number) => Math.max(0, Math.ceil((Date.parse(releaseAt) - now) / 1000))

export function useHold({ id, releaseAt }: Hold) {
  const client = useQueryClient()
  const at = Date.parse(releaseAt)
  // Opened a day later, nobody waits for it: what the card said stays.
  const [fresh] = useState(() => now() - at < DAY)
  const [trouble, setTrouble] = useState<string>()
  const key = ['nexus', 'hold', id]
  const state = useQuery({
    queryKey: key,
    enabled: fresh,
    staleTime: Infinity,
    retry: false,
    queryFn: () => call('nexus.hold', { id }),
    refetchInterval: ({ state: { data, dataUpdateCount } }) => (data !== undefined && data !== 'pending' && data !== 'sending' ? false : now() < at ? at - now() + 500 : dataUpdateCount < LOOKS + 1 ? 2_000 : false),
  }).data
  const over = state === 'sent' || state === 'failed' || state === 'cancelled'
  useTick(over || now() > at + 1_000 ? undefined : 1_000)
  const left = secondsLeft({ releaseAt }, now())
  const undo = async () => {
    setTrouble(undefined)
    try {
      const ended = await call('nexus.undoHold', { id })
      client.setQueryData(key, ended)
      if (ended !== 'cancelled') setTrouble('Too late to undo.')
    } catch {
      setTrouble("Couldn't undo it. Try again.")
    }
  }
  return { line: holdLine(state, left), undo: fresh && !over && left > 0 ? undo : undefined, trouble, state }
}
