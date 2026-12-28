import { agentOf } from '@/lib/format'
import { useSessionRow } from '@/models/sessions'
import { AgentMark, Tooltip } from '@/ui'

/** In the place of the model: an agent of the person's own picks its model and its permissions itself. */
export function OwnAgentName({ session }: { session: string }) {
  const row = useSessionRow(session)
  if (!row) return null
  return (
    <Tooltip label="Your own agent. It chooses its model and permissions itself.">
      <span tabIndex={0} className="focus-ring flex h-7 min-w-0 items-center gap-1.5 rounded-control px-1.5 text-sm text-foreground">
        <AgentMark of={row.agent} size={15} />
        <span className="fade-end">{agentOf(row)}</span>
      </span>
    </Tooltip>
  )
}
