import { useQueryClient } from '@tanstack/react-query'
import { useEffect, useRef } from 'react'
import { CircleAlert } from 'lucide-react'
import { now } from '@/services/core'
import { Button, Details, Icon, Pill, Spinner, StatusMark } from '@/ui'
import { scrub } from '@/lib/errorWords'
import { navigate } from '@/models/navigation'
import { useMachineAction } from './actions'
import { useMachine, useMachines, useUsual } from './machines'
import { Done, Elapsed } from './Elapsed'
import { lineOf } from './words'
import { useLive, useReadOnly, useSessionRow } from '@/models/sessions'

/** A machine that answers again after a sleep: what was read from it is read again. */
function useRereadOnWake(state: string | undefined) {
  const client = useQueryClient()
  const before = useRef(state)
  useEffect(() => {
    if (state === 'ready' && before.current && before.current !== 'ready') void client.invalidateQueries({ predicate: ({ queryKey }) => queryKey[0] !== 'cloud-machines' })
    before.current = state
  }, [state, client])
}

/** Over the message box of a cloud session. Nothing while its machine is up, or before its agent ran: the line under the first
 *  message tells then (./CloudStarts.tsx). */
export function Told({ session }: { session: string }) {
  useMachines()
  const machine = useMachine(session)
  useRereadOnWake(machine?.state)
  const { act, busy, error } = useMachineAction()
  const usual = useUsual()
  const state = useSessionRow(session)?.state
  const unstarted = useLive(session, (s) => s.loaded && s.settled.length === 0) && (state === 'starting' || state === 'failed')
  // No message wakes it from here, and reading needs no machine.
  if (useReadOnly(session)) return null
  const line = unstarted || !machine ? undefined : lineOf(machine, now(), usual)
  if (!line) return null
  return (
    <Pill role="status">
      <span className="flex size-3.5 shrink-0 items-center justify-center">
        {line.tone === 'coming' ? <Spinner size={14} /> : line.tone === 'failed' ? <Icon icon={CircleAlert} size={14} className="text-destructive" /> : <StatusMark mark="asleep" />}
      </span>
      <span className="min-w-0 flex-1 py-1 break-words">
        {error ?? line.text}
        {!error && line.detail && <span className="text-faint"> · {line.detail}</span>}
        {!error && line.raw && <Details text={scrub(line.raw)} />}
        <Done of={line} />
      </span>
      {line.since !== undefined && <Elapsed since={line.since} />}
      {line.settings && (
        <Button size="sm" variant="ghost" onClick={() => navigate('settings', { section: 'cloud-sleep' })}>
          Settings
        </Button>
      )}
      {line.wake && machine && (
        <Button size="sm" disabled={!!busy} onClick={() => void act('wake', machine.id)}>
          {line.wake}
        </Button>
      )}
    </Pill>
  )
}
