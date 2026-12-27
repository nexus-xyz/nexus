import { ArrowRightLeft } from 'lucide-react'
import { agentName } from '@/lib/format'
import { navigate } from '@/models/navigation'
import { useLists } from '@/models/sessions'
import { Button, Icon, Pill } from '@/ui'

/** On a session that another one took over from: which, and the way to it. */
export function HandedOff({ session }: { session: string }) {
  const next = useLists((s) => [...s.sessions.values()].find((known) => known.row.handoffFrom?.session === session)?.row)
  if (!next) return null
  return (
    <Pill role="status">
      <Icon icon={ArrowRightLeft} size={14} className="text-icon" />
      <span className="min-w-0 flex-1 truncate">
        <span className="text-foreground">Handed off to {agentName(next.agent)}</span>
        <span className="text-muted-foreground"> · {next.title}, in this worktree</span>
      </span>
      <Button size="sm" onClick={() => navigate('session', { session: next.id })}>
        Open
      </Button>
    </Pill>
  )
}
