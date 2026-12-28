import { navigate } from '@/models/navigation'
import { sendMessage } from '@/models/sessions'
import { Button } from '@/ui'
import type { Resumable } from '@shared/contract'
import { Card } from './Card'

/** The agents an update stopped. `onGone`: these need the card no longer. */
export function ContinueAgents({ waiting, onGone }: { waiting: Resumable['sessions']; onGone(ids: string[]): void }) {
  const all = waiting.map(({ id }) => id)
  const go = (ids: string[]) => {
    for (const id of ids) void sendMessage(id, 'Continue')
    onGone(ids)
  }
  return (
    <Card
      title="Continue your agents"
      actions={
        <>
          <Button size="sm" onClick={() => onGone(all)}>Later</Button>
          <Button size="sm" variant="primary" onClick={() => go(all)}>
            {waiting.length === 1 ? 'Continue 1' : `Continue all ${waiting.length}`}
          </Button>
        </>
      }
    >
      <p>The update stopped these agents. Each one continues its saved conversation in the same project.</p>
      <ul className="mt-2 flex flex-col gap-1">
        {waiting.map(({ id, title }) => (
          <li key={id} className="flex items-center gap-2 text-foreground">
            <span className="min-w-0 flex-1 truncate">{title}</span>
            <Button size="sm" variant="ghost" onClick={() => navigate('session', { session: id })}>Open</Button>
            <Button size="sm" variant="ghost" onClick={() => go([id])}>Continue</Button>
          </li>
        ))}
      </ul>
    </Card>
  )
}
