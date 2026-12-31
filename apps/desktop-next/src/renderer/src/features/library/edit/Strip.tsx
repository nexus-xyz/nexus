import { type ReactNode, useEffect, useReducer, useState } from 'react'
import { Avatar, Button } from '@/ui'
import type { Draft } from './draft'

const statusOf = ({ offline, problem, saving, dirty, base }: Draft) => {
  if (offline) return "You're offline. Your edits are kept on this device."
  if (problem) return `Couldn't save. ${problem}`
  if (saving) return 'Saving…'
  return dirty ? 'Saves when you pause' : `Saved as version ${base}`
}

/** Who else edits the page now. */
function useOthers(draft: Draft | undefined) {
  const [, draw] = useReducer((n: number) => n + 1, 0)
  const awareness = draft?.awareness
  useEffect(() => {
    awareness?.on('change', draw)
    return () => awareness?.off('change', draw)
  }, [awareness])
  if (!awareness) return []
  return [...awareness.getStates()].flatMap(([id, state]) => (id === awareness.clientID ? [] : [{ id, name: String((state.user as { name?: unknown } | undefined)?.name ?? 'Someone') }]))
}

/** Over a page that is edited: how it is with the edits, who else is here, and Done. `note`: about the last edit. */
export function Strip({ draft, note, leave, onDone, children }: { draft: Draft | undefined; note?: string; leave(): Promise<unknown>; onDone(): void; children?: ReactNode }) {
  const others = useOthers(draft)
  const [leaving, setLeaving] = useState(false)
  const bad = !!note || draft?.offline || draft?.problem
  return (
    <div className="flex h-10 phone:h-12 shrink-0 items-center gap-2 border-b border-border pr-2 pl-4">
      <p role="status" className={`min-w-0 flex-1 truncate text-xs ${bad ? 'text-danger' : 'text-muted-foreground'}`}>
        {draft && (draft.offline || draft.problem || !note) ? statusOf(draft) : note}
      </p>
      {others.length > 0 && (
        <span className="flex shrink-0 items-center -space-x-1" aria-label={`Also editing: ${others.map(({ name }) => name).join(', ')}`} title={others.map(({ name }) => name).join(', ')}>
          {others.slice(0, 4).map(({ id, name }) => (
            <Avatar key={id} name={name} size={20} className="ring-2 ring-background" />
          ))}
          {others.length > 4 && <span className="pl-2 text-xs text-muted-foreground">+{others.length - 4}</span>}
        </span>
      )}
      {children}
      <Button size="sm" variant="primary" loading={leaving} onClick={() => (setLeaving(true), void leave().finally(onDone))}>
        Done
      </Button>
    </div>
  )
}
