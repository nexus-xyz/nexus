import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Suspense, useState } from 'react'
import { part } from '@/models/registry'
import { useLive, useSessionRow } from '@/models/sessions'
import { useUnsaid } from './useUnsaid'
import { offers } from '@/models/workbench/server'
import { call, platform } from '@/services/platform'

const Asked = part(() => import('./Asked').then((m) => m.Asked))
const Unlisted = part(() => import('./Asked').then((m) => m.Unlisted))
const StartCard = part(() => import('./StartCard').then((m) => m.StartCard))

/**
 * What the agent waits for beside its prompts. A server with the feature lists it (Asked.tsx). With an older one a
 * session to start is asked from this computer's engine, and anything else that waits is only said.
 */
export function HeldRequest({ session }: { session: string }) {
  const listed = useLive(session, (s) => s.requests !== undefined)
  const some = useLive(session, (s) => !!s.requests?.length || s.actions.length > 0)
  const counted = !!useSessionRow(session)?.details?.openRequests
  if (!some && !counted) return null
  return <Suspense>{listed && offers(session, 'sessionRequests') ? <Asked session={session} /> : <Counted session={session} />}</Suspense>
}

function Counted({ session }: { session: string }) {
  const row = useSessionRow(session)
  const count = row?.details?.openRequests ?? 0
  const readable = count > 0 && row?.where.kind === 'local' && platform().has.localEngine
  const client = useQueryClient()
  const key = ['start-requests', session, count]
  // The count is part of the key so that a new request is read. The card that is up stays while it is read again: it
  // would lose its switch, and its buttons would move under the pointer.
  const found = useQuery({
    queryKey: key,
    queryFn: () => call('local.startRequests', { session }),
    enabled: readable,
    retry: 1,
    placeholderData: (before, query) => (query?.queryKey[1] === session ? before : undefined),
  })
  /** Answered here: the row may still count it for a moment. */
  const [answered, setAnswered] = useState<string[]>([])
  const unsaid = useUnsaid(session, found.data?.length === 0)
  if (!count) return null
  if (readable && found.isError) return <Unlisted session={session} count={count} retry={() => void found.refetch()} />
  const request = found.data?.find(({ id }) => !answered.includes(id))
  if (request)
    return (
      <StartCard
        key={request.id}
        session={session}
        request={request}
        done={() => {
          setAnswered((was) => [...was, request.id])
          void client.invalidateQueries({ queryKey: key })
        }}
      />
    )
  if (found.data?.length || (readable && found.isPending)) return null
  const left = found.data ? unsaid : count
  return left ? <Unlisted session={session} count={left} /> : null
}
