import { throughNexus } from '@/lib/payers'
import { useEffect } from 'react'
import { leftOf } from '@/features/model-picker'
import { lookAtAgents, useAgents } from '@/models/agents'
import { configureSession, keepPayer, useMoved, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { Button, Pill } from '@/ui'

/** The session runs on another account than the person picked. Only an engine from before the fixes in
 *  models/sessions/ranOn.ts does that, and the bar goes with that file. */
export function MovedBar({ session }: { session: string }) {
  const row = useSessionRow(session)
  const moved = useMoved(session)
  const status = useAgents(({ agents }) => agents?.find(({ agent }) => agent === row?.agent))
  const shows = !!moved
  useEffect(() => {
    if (shows) lookAtAgents()
  }, [shows])
  if (!moved || !row) return null
  const find = (id: string) => status?.accounts?.find((one) => one.id === id)
  const nameOf = (id: string) => (id.startsWith('nexus:') ? throughNexus(row.agent) : find(id)?.email)
  const from = find(moved.from)
  const known = moved.spentUntil ? [{ label: 'Session', usedPercent: 100, resetsAt: moved.spentUntil }] : []
  const spent = from && leftOf([...(from.limits ?? []), ...known], now())
  const why = from?.state === 'signedOut' ? 'is signed out' : spent?.spent ? spent.text.replace(/^U/, 'is u') : undefined
  const back = from && !why && !!status?.can?.includes('moveSession')
  const was = nameOf(moved.from)
  return (
    <Pill role="status" className="flex-wrap gap-y-1 max-sm:py-2">
      <span className="min-w-40 flex-1 text-pretty [overflow-wrap:anywhere]">
        <span className="text-foreground">This session now runs on {nameOf(moved.to) ?? 'another account'}.</span>{' '}
        {was ? `It was on ${was}${why ? `, which ${why}` : ''}.` : 'It was on an account that is no longer connected.'}
        {back && ` If you switch back, ${row.busy ? 'this turn still finishes here, and ' : ''}the agent may not remember what was done since.`}
      </span>
      <span className="ml-auto flex max-w-full flex-wrap justify-end gap-2">
        <Button size="sm" onClick={() => keepPayer(row)}>
          Keep account
        </Button>
        {back && (
          <Button size="sm" onClick={() => void configureSession(session, { account: moved.from })}>
            Switch back
          </Button>
        )}
      </span>
    </Pill>
  )
}
