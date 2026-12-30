import { Sparkles } from 'lucide-react'
import { markOf, type Mark } from '@shared/view-models'
import { navigate } from '@/models/navigation'
import { useSessionRow } from '@/models/sessions'
import { Button, Icon, Spinner, StatusMark } from '@/ui'
import { useTakesSessions, useThreadSession } from '../board'
import { askNexus, destination, setDraft, useAsked, useDrafts } from '../send'

/** How the session is now, in a word. Only the starter's app knows. */
const STATES: Partial<Record<Mark, string>> = { running: 'working', you: 'needs input', failed: 'failed', background: 'in the background', scheduled: 'scheduled' }

/** Over a thread: the session Nexus has for it, or a way to ask for one. */
export function ThreadSession({ channel, root }: { channel: string; root: string }) {
  const takes = useTakesSessions(channel)
  const lookup = useThreadSession(root, takes)
  const session = lookup.data
  const asked = useAsked((all) => all[root])
  const row = useSessionRow(session?.id ?? undefined)
  const mark = row && markOf(row, undefined)
  if (!takes) return null
  const missing = session === null && !lookup.isError
  const failed = lookup.isError && !session && !asked?.busy
  const status = session?.id ? `Your session is on this thread${row ? `: ${(mark && STATES[mark]) ?? 'finished'}` : ''}` : "A teammate's session is on this thread"
  /** The person still writes what to do, and sends it: what they typed stays. */
  const start = () => {
    const at = destination(channel, root)
    const draft = useDrafts.getState()[at] ?? ''
    if (!/@nexus\b/i.test(draft)) setDraft(at, `@nexus ${draft}`)
    requestAnimationFrame(() => {
      const box = document.querySelector<HTMLTextAreaElement>('textarea[aria-label="Reply"]')
      box?.focus()
      box?.setSelectionRange(box.value.length, box.value.length)
    })
  }
  return (
    <div className="flex shrink-0 flex-col gap-1 border-b border-border px-4 py-1.5 text-sm">
      <div className="flex min-h-7 items-center gap-2">
        {asked?.busy ? <Spinner size={14} /> : mark && mark !== 'idle' ? <StatusMark mark={mark} /> : <Icon icon={Sparkles} size={14} className="text-icon" />}
        <span role="status" className="min-w-0 flex-1 truncate text-secondary">
          {asked?.busy ? 'Asking Nexus…' : session ? status : failed ? "Couldn't check for a session" : missing ? 'No session on this thread' : 'Checking for a session…'}
        </span>
        {session?.id ? (
          <Button size="sm" onClick={() => navigate('session', { session: session.id! })}>
            Open session
          </Button>
        ) : failed ? (
          <Button size="sm" variant="ghost" onClick={() => void lookup.refetch()}>
            Try again
          </Button>
        ) : (
          missing && (
            <Button size="sm" variant="ghost" disabled={asked?.busy} onClick={start}>
              Start session
            </Button>
          )
        )}
      </div>
      {asked?.refused && (
        <div role="alert" className="flex items-center gap-2 text-xs text-destructive">
          <span className="min-w-0 flex-1">{asked.refused}</span>
          {asked.retry && (
            <Button size="sm" variant="ghost" onClick={() => void askNexus(root, asked.message)}>
              Try again
            </Button>
          )}
        </div>
      )}
    </div>
  )
}
