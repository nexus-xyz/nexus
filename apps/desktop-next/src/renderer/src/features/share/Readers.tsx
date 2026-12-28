import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { exactTime } from '@/lib/format'
import { call } from '@/services/platform'
import { Button } from '@/ui'
import type { Reader } from '@shared/rest/share'

const times = (count: number) => (count === 1 ? 'Opened once' : `Opened ${count} times`)
const line = ({ status, opens, lastOpenedAt, requestedAt }: Reader) =>
  status === 'requested' ? `Asked for access${requestedAt && ` ${exactTime(requestedAt)}`}` : status === 'denied' ? 'Denied' : opens ? `${times(opens)}${lastOpenedAt && `, last ${exactTime(lastOpenedAt)}`}` : 'Not opened yet'

/** Who opened a share outside the organization, and who asks to. */
export function Readers({ id }: { id: string }) {
  const client = useQueryClient()
  const readers = useQuery({ queryKey: ['share-readers', id], queryFn: () => call('share.readers', { id }), gcTime: 0, staleTime: 0 })
  const [busy, setBusy] = useState('')
  const [problem, setProblem] = useState('')
  const answer = async ({ email }: Reader, word: 'grant' | 'deny' | 'remove') => {
    setBusy(email)
    setProblem('')
    try {
      await call('share.answer', { id, email, answer: word })
    } catch (error) {
      setProblem(`Couldn't change access for ${email}. ${(error as Error).message}`)
    }
    await client.invalidateQueries({ queryKey: ['share-readers', id] })
    setBusy('')
  }
  if (readers.error)
    return (
      <p role="alert" className="text-xs text-destructive">
        Couldn't load who opened it. {readers.error.message}
      </p>
    )
  if (!readers.data) return null
  const { opens, reports, people } = readers.data
  // Who asks comes first.
  const sorted = [...people].sort((a, b) => Number(b.status === 'requested') - Number(a.status === 'requested'))
  return (
    <div className="flex flex-col gap-1">
      <p className="text-xs text-muted-foreground">{[opens ? times(opens) : 'Not opened yet', reports > 0 && (reports === 1 ? 'Reported once' : `Reported ${reports} times`)].filter(Boolean).join(' · ')}</p>
      <ul aria-label="Readers" className="flex flex-col empty:hidden">
        {sorted.map((reader) => (
          <li key={reader.email} className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1 py-1">
            <span className="flex min-w-40 flex-1 flex-col">
              <span className="truncate text-sm text-foreground" title={reader.email}>
                {reader.email}
              </span>
              <span className="text-xs text-muted-foreground">{line(reader)}</span>
              {reader.status === 'requested' && reader.message && <span className="text-xs break-words text-foreground">“{reader.message}”</span>}
            </span>
            {reader.status === 'requested' && (
              <span className="flex gap-2">
                <Button size="sm" aria-label={`Approve ${reader.email}`} disabled={!!busy} onClick={() => void answer(reader, 'grant')}>
                  Approve
                </Button>
                <Button size="sm" variant="ghost" aria-label={`Deny ${reader.email}`} disabled={!!busy} onClick={() => void answer(reader, 'deny')}>
                  Deny
                </Button>
              </span>
            )}
            {reader.status === 'granted' && (
              <Button size="sm" variant="ghost" aria-label={`Remove ${reader.email}`} disabled={!!busy} onClick={() => void answer(reader, 'remove')}>
                Remove
              </Button>
            )}
          </li>
        ))}
      </ul>
      {problem && (
        <p role="alert" className="text-xs text-destructive">
          {problem}
        </p>
      )}
    </div>
  )
}
