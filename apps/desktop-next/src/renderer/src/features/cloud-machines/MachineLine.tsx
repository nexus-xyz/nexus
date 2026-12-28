import { Suspense } from 'react'
import { Cloud } from 'lucide-react'
import { part } from '@/models/registry'
import { useSessionRow } from '@/models/sessions'
import { Icon, StatusMark } from '@/ui'
import { useMachine } from './machines'

const Told = part(() => import('./Told').then((m) => m.Told), 'first')

const StartOf = part(() => import('./StartOf').then((m) => m.StartOf), 'first')
/** Under the first message of a cloud session that has not begun. */
export const CloudStarts = ({ session }: { session: string }) => <Suspense fallback={<div className="h-7" />}><StartOf session={session} /></Suspense>

/** Over the message box of a cloud session: its machine sleeps, comes up or failed. */
export function MachineLine({ session }: { session: string }) {
  const row = useSessionRow(session)
  return row?.where.kind === 'cloud' && row.kind !== 'chat' && !row.archived ? <Suspense><Told session={session} /></Suspense> : null
}

/** What stands at the end of an idle cloud session's row. */
export function CloudMark({ session }: { session: string }) {
  const machine = useMachine(session)
  const asleep = machine?.state === 'sleeping'
  const stopping = machine?.state === 'stopping'
  // Up, and Gateway cannot reach it.
  const offline = machine?.state === 'ready' && machine.online === false
  return (
    <span title={asleep ? 'Asleep' : stopping ? 'Going to sleep' : offline ? 'Offline' : 'Cloud'} className="relative flex h-4 w-2.5 shrink-0 items-center justify-end text-faint">
      {asleep || stopping ? <StatusMark mark="asleep" /> : <Icon icon={Cloud} size={12} />}
      {offline && <span aria-hidden className="absolute -right-0.5 bottom-0 size-1.5 rounded-full bg-destructive" />}
    </span>
  )
}
