import type { WebAgent } from '@shared/contract'
import { Button, Spinner } from '@/ui'
import { say } from './web'

/** While the agent may use the Browser: what it does, and the way to take it back. */
export function AgentBar({ session, agent }: { session: string; agent: WebAgent }) {
  const { allowed, paused, doing, handOver } = agent
  if (!allowed && !paused && !handOver) return null
  const words = handOver ? `The agent is waiting for you to type ${handOver}.` : paused ? 'The agent is paused.' : doing ? `Agent: ${doing}` : 'The agent can use this browser.'
  return (
    <div className="flex min-h-9 shrink-0 flex-wrap items-center gap-1.5 border-b border-border bg-info/8 px-3 py-1 text-sm">
      {doing && !paused ? <Spinner size={12} /> : <span className="size-1.5 shrink-0 rounded-full bg-info" />}
      <span role="status" className="min-w-40 flex-1">
        {words}
      </span>
      <Button size="sm" variant="ghost" onClick={() => say(session, paused || handOver ? 'resume' : 'pause')}>
        {handOver ? 'Done' : paused ? 'Resume' : 'Pause'}
      </Button>
      <Button size="sm" variant="ghost" onClick={() => say(session, 'take-over')}>
        Take over
      </Button>
      <Button size="sm" variant="ghost" onClick={() => say(session, 'stop')}>
        Stop
      </Button>
    </div>
  )
}
