import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { Status } from '@/features/settings'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import { useAim } from '@/ui/aim'
import { showHidden } from '@shared/links'
import type { ActionRequest as Request } from '@shared/rest/agentActions'
import { outcomeWords, requestWords } from '@shared/rest/agentActionsWords'

/**
 * A bot's or a cloud session's request to change the app that waits for the person, in the Inbox: what it wants, and
 * Approve and Deny. Once answered, what became of it. `fallback` is the notification's own text, until the request is
 * read.
 */
export function ActionRequest({ id, fallback, context, onAnswered }: { id: string; fallback: string; context: string; onAnswered?(): void }) {
  const client = useQueryClient()
  const key = ['agent-action', id]
  const request = useQuery({ queryKey: key, queryFn: () => call('agentActions.request', { id }), retry: false })
  const [busy, setBusy] = useState<'approve' | 'deny'>()
  const [error, setError] = useState('')
  const words = request.data ? showHidden(requestWords(request.data)) : fallback
  // What a press allows is the request as it reads: when that changes, it waits again.
  const aim = useAim(request.data ? `${id} ${words}` : undefined, !!request.data)
  const answer = async (how: 'approve' | 'deny') => {
    setBusy(how)
    setError('')
    try {
      client.setQueryData<Request>(key, await call(how === 'approve' ? 'agentActions.approve' : 'agentActions.deny', { id }))
      onAnswered?.()
    } catch (e) {
      setError(`Couldn't ${how}: ${(e as Error).message}`)
    } finally {
      setBusy(undefined)
    }
  }
  const outcome = request.data && outcomeWords(request.data)
  return (
    <div className="min-w-0 flex-1 py-1.5">
      <span className="selectable block text-sm font-medium break-words text-foreground">{words}</span>
      <span className="block truncate text-xs text-faint">{context}</span>
      <div className="mt-1.5 flex min-h-7 flex-wrap items-center gap-2">
        {request.isPending ? null : request.isError ? (
          <>
            <span role="alert" className="text-xs text-destructive">
              Couldn&apos;t load the request. {request.error.message}
            </span>
            <Button size="sm" variant="ghost" loading={request.isFetching} onClick={() => void request.refetch()}>
              Try again
            </Button>
          </>
        ) : outcome ? (
          <Status tone={outcome.tone}>{outcome.text}</Status>
        ) : (
          <>
            <Button size="sm" variant="primary" loading={busy === 'approve'} disabled={!!busy} {...aim(() => void answer('approve'))}>
              Approve
            </Button>
            <Button size="sm" loading={busy === 'deny'} disabled={!!busy} onClick={() => void answer('deny')}>
              Deny
            </Button>
          </>
        )}
        {error && (
          <span role="alert" className="text-xs text-destructive">
            {error}
          </span>
        )}
      </div>
    </div>
  )
}
