import { useMemo, useState } from 'react'
import { GitBranch } from 'lucide-react'
import { useFamily, useLive, useWhole } from '@/models/sessions'
import { navigate } from '@/models/navigation'
import { cn } from '@/lib/cn'
import { Button, Icon } from '@/ui'
import { statusOf } from '../family'
import { promptsOf } from '../subsessions'

const TONE = { waiting: 'text-waiting', running: 'text-working', failed: 'text-destructive', quiet: 'text-faint' }
const SHOWN = 3

/** The subsessions of a session, from all the lists. */
function useSubsessions(session: string) {
  const family = useFamily(session)
  return useMemo(() => family.filter((row) => row.parent === session && !row.archived), [family, session])
}

function SubsessionLine({ id, title, status }: { id: string; title: string; status: ReturnType<typeof statusOf> }) {
  return (
    <button
      type="button"
      onClick={() => navigate('session', { session: id })}
      className="focus-ring transition-state flex w-full min-w-0 items-center gap-2 rounded-md bg-well px-3 py-2 text-left text-sm hover:bg-muted"
    >
      <Icon icon={GitBranch} size={14} className="text-faint" />
      <span title={title} className="min-w-0 flex-1 truncate text-foreground">{title}</span>
      <span className={cn('shrink-0 text-xs', TONE[status.tone])}>{status.word}</span>
    </button>
  )
}

/** Above the composer: what this session handed to subsessions, and how each one stands. */
export function Subsessions({ session }: { session: string }) {
  const subsessions = useSubsessions(session)
  // One that a call of the agent started has its card in the transcript.
  const transcript = useLive(session, (s) => s.settled)
  const rows = useMemo(() => {
    const carded = promptsOf(transcript)
    return subsessions.filter((row) => !carded.has(row.id))
  }, [subsessions, transcript])
  // The card can be in a part that is not here yet.
  const known = useWhole(session, rows.length > 0) !== 'reading'
  const [all, setAll] = useState(false)
  if (rows.length === 0 || !known) return null
  return (
    <ul aria-label="Subsessions" className="flex flex-col gap-1">
      {(all ? rows : rows.slice(0, SHOWN)).map((row) => (
        <li key={row.id}>
          <SubsessionLine id={row.id} title={row.title} status={statusOf(row)} />
        </li>
      ))}
      {rows.length > SHOWN && (
        <li>
          <Button size="sm" variant="ghost" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? 'Fewer subsessions' : `${rows.length - SHOWN} more subsessions`}
          </Button>
        </li>
      )}
    </ul>
  )
}
