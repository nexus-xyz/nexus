import { useEffect, useRef } from 'react'
import { FileText, Folder, MessageSquare, Plug, SquareTerminal, StickyNote, User } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Button, Highlight, Icon, type IconType, MentionDot, PickerLabel, ProjectIcon, Spinner } from '@/ui'
import { ServiceIcon } from '@/features/service-icon'
import { useTraySide } from './shell'
import type { Note, SessionHint, Suggestion } from './sources'

const MARKS: Record<string, IconType> = { Folders: Folder, Files: FileText, Sessions: SquareTerminal, Accounts: Plug, Projects: ProjectIcon, People: User, Notes: StickyNote, 'Sessions with Nexus': MessageSquare }

export interface SuggestionsProps {
  id: string
  items: Suggestion[]
  active: number
  loading: boolean
  error?: string
  note?: Note
  onPick(item: Suggestion): void
  onPoint(at: number): void
}

/** A session to name: its dot, its title with the typed words marked, whose it is, where it runs and since when. */
function SessionLine({ label, hint: { tone, match, project, under, where, age } }: { label: string; hint: SessionHint }) {
  const marked = match && match.to > match.from
  return (
    <>
      <span className="flex w-3.5 shrink-0 justify-center">
        <MentionDot tone={tone} />
      </span>
      <span className="flex min-w-0 flex-1 items-baseline gap-2.5">
        <span className="max-w-[65%] shrink-0 fade-end text-foreground">
          {marked ? (
            <>
              {label.slice(0, match.from)}
              <span className="font-semibold">{label.slice(match.from, match.to)}</span>
              {label.slice(match.to)}
            </>
          ) : (
            label
          )}
        </span>
        {(under || project) && <span className="min-w-0 fade-end text-xs text-faint">{under ? `under ${under}` : project}</span>}
      </span>
      <span className="shrink-0 text-xs text-faint">{where}</span>
      <span className="w-7 shrink-0 text-right text-xs text-faint tabular-nums">{age}</span>
    </>
  )
}

/** The list at the message box while a `/` or `@` word is typed. Keys stay in the text field. */
export function Suggestions({ id, items, active, loading, error, note, onPick, onPoint }: SuggestionsProps) {
  const list = useRef<HTMLDivElement>(null)
  const down = useTraySide() === 'bottom'
  useEffect(() => {
    // Braces: Chrome's scrollIntoView can answer a promise, which React would call as a cleanup.
    list.current?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' })
  }, [active])
  return (
    <div ref={list} id={id} role="listbox" aria-label="Suggestions" className={cn(down ? 'top-full mt-1.5' : 'bottom-full mb-1.5', 'animate-pop scroll-y absolute inset-x-0 isolate z-30 flex max-h-72 flex-col rounded-md bg-menu floats p-1.5 shadow-pop ring-1 ring-ring-menu')}>
      <Highlight of='[aria-selected="true"]' className="highlight-quick" />
      {note && (
        <div role="status" className="sticky top-0 z-10 -mx-1.5 -mt-1.5 flex min-h-8 shrink-0 items-center gap-2 rounded-t-md bg-menu px-3.5 text-xs text-muted-foreground">
          <span className="min-w-0 flex-1">{note.text}</span>
          {note.retry && (
            <Button size="sm" variant="ghost" onPointerDown={(e) => e.preventDefault()} onClick={note.retry}>
              Try again
            </Button>
          )}
        </div>
      )}
      {items.map((item, at) => (
        <div key={item.id} className="contents">
          {item.group !== items[at - 1]?.group && <PickerLabel>{item.group}</PickerLabel>}
          <div
            role="option"
            id={`${id}-${at}`}
            aria-selected={at === active}
            // The field keeps the focus.
            onPointerDown={(e) => e.preventDefault()}
            onPointerMove={() => onPoint(at)}
            onClick={() => onPick(item)}
            className="flex min-h-8 shrink-0 cursor-default items-center gap-2.5 rounded-control px-2 text-sm"
          >
            {item.session ? (
              <SessionLine label={item.label} hint={item.session} />
            ) : (
              <>
                {item.service ? <ServiceIcon id={item.service} /> : MARKS[item.group] && <Icon icon={MARKS[item.group]!} size={14} className="shrink-0 text-icon" />}
                <span className="flex min-w-0 flex-1 items-baseline gap-2.5">
                  <span className={cn('fade-end text-foreground', !!item.hint && 'max-w-[60%] shrink-0')}>{item.label}</span>
                  {item.hint && <span className="min-w-0 fade-end text-xs text-muted-foreground">{item.hint}</span>}
                </span>
              </>
            )}
          </div>
        </div>
      ))}
      {items.length === 0 && !note && (
        <div className="flex min-h-8 items-center gap-2 px-2 text-sm text-muted-foreground">
          {loading ? <Spinner size={14} /> : null}
          {loading ? 'Searching…' : (error ?? 'Nothing matches')}
        </div>
      )}
    </div>
  )
}
