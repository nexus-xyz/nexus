import { AlertTriangle } from 'lucide-react'
import { useEffect, useReducer, useState } from 'react'
import { Avatar, Button, EmptyState } from '@/ui'
import { Waiting } from '../PageFrame'
import type { Draft } from './draft'
import { LivePage } from './LivePage'
import { type Parts, Source } from './Source'
import { usePageDraft } from './usePageDraft'

export interface EditProps {
  page: string
  title: string
  format: string
  onDone(): void
}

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

/** Editing a page by hand: its text, and beside it the page as it becomes. */
export function Edit({ page, title, format, onDone, parts }: EditProps & { parts: Parts }) {
  const [news, more] = useReducer((n: number) => n + 1, 0)
  const { draft, failure, again, leave } = usePageDraft(page, more)
  const others = useOthers(draft)
  const [leaving, setLeaving] = useState(false)
  const bad = draft && (draft.offline || draft.problem)
  return (
    <div className="@container flex h-full flex-col">
      <div className="flex h-10 shrink-0 items-center gap-2 border-b border-border pr-2 pl-4">
        <p role="status" className={`min-w-0 flex-1 truncate text-xs ${bad ? 'text-danger' : 'text-muted-foreground'}`}>
          {draft && statusOf(draft)}
        </p>
        {others.length > 0 && (
          <span className="flex shrink-0 items-center -space-x-1" aria-label={`Also editing: ${others.map(({ name }) => name).join(', ')}`} title={others.map(({ name }) => name).join(', ')}>
            {others.slice(0, 4).map(({ id, name }) => (
              <Avatar key={id} name={name} size={20} className="ring-2 ring-background" />
            ))}
            {others.length > 4 && <span className="pl-2 text-xs text-muted-foreground">+{others.length - 4}</span>}
          </span>
        )}
        <Button size="sm" variant="primary" loading={leaving} onClick={() => (setLeaving(true), void leave().finally(onDone))}>
          Done
        </Button>
      </div>
      {failure && !draft ? (
        <EmptyState className="min-h-0 flex-1" icon={AlertTriangle} title="Couldn't open the page for editing" description={failure} action={<Button onClick={again}>Try again</Button>} />
      ) : (
        <div className="flex min-h-0 flex-1 flex-col @2xl:flex-row">
          <div className="min-h-0 min-w-0 flex-1">{draft ? <Source draft={draft} parts={parts} end={format === 'jsx' ? 'jsx' : format === 'md' ? 'md' : 'html'} onSave={() => void draft.save().catch(() => {})} /> : <Waiting />}</div>
          <div className="min-h-0 min-w-0 flex-1 border-t border-border @2xl:border-t-0 @2xl:border-l">
            <LivePage page={page} title={title} news={news} />
          </div>
        </div>
      )}
    </div>
  )
}
