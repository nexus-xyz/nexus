import { Bot as BotIcon, CalendarClock, Check, ChevronRight, Hand, MessageCircle, SquareTerminal, Webhook, Zap, type LucideIcon } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import type { Run, Turn } from '@shared/rest/bots'
import { timeOfDay } from '@/lib/format'
import { cn } from '@/lib/cn'
import { navigate } from '@/models/navigation'
import { Button, Collapse, Icon, Spinner } from '@/ui'
import { ServiceMark } from '@/ui/ServiceMark'
import { eventWords, sourceName, type Worker } from '../rules/turns'

// What only a bot with one conversation has in its chat: the event that woke it, quiet events in one line, and the
// sessions it started. The design is of nexus #2481 and #2753.

const ICONS: Record<string, LucideIcon> = { time: CalendarClock, webhook: Webhook, bot: BotIcon, manual: Hand, worker: SquareTerminal, chat: MessageCircle }
const SERVICES = ['github', 'slack', 'linear']

/** What woke the bot. */
export function SourceIcon({ source }: { source: string }) {
  return SERVICES.includes(source) ? <ServiceMark id={source} name={sourceName(source)} className="size-3.5! bg-transparent! shadow-none! [&>*]:size-3.5!" /> : <Icon icon={ICONS[source] ?? Zap} size={14} className="shrink-0 text-icon" />
}

const at = (time: number | undefined) => (time === undefined ? '' : timeOfDay(new Date(time).toISOString()))

function Line({ source, name, kind, title, time, faint, open, press }: { source: string; name: string; kind?: string; title: string; time: string; faint: boolean; open?: boolean; press?(): void }) {
  const words = (
    <>
      <SourceIcon source={source} />
      <span className="shrink-0 font-medium">{name}</span>
      {kind && <span className="shrink-0 text-muted-foreground @max-[560px]:hidden">{kind}</span>}
      <span title={title} className="min-w-0 flex-1 truncate text-secondary">
        {title}
      </span>
      <span className="shrink-0 text-xs text-faint tabular-nums">{time}</span>
      {press && <Icon icon={ChevronRight} size={14} className={cn('transition-state shrink-0 text-faint', open && 'rotate-90')} />}
    </>
  )
  const look = cn('flex h-8 items-center gap-2 text-left text-sm', faint ? 'text-muted-foreground' : 'text-foreground')
  return press ? (
    <button type="button" aria-expanded={open} onClick={press} className={cn(look, 'transition-state -mx-2 w-[calc(100%+16px)] rounded-control px-2 hover:bg-hover active:bg-pressed')}>
      {words}
    </button>
  ) : (
    <div className={cn(look, 'w-full')}>{words}</div>
  )
}

/** The event that woke the bot. A press shows what came with it. */
export function EventRow({ run, turn, faint }: { run: Run; turn: Turn; faint: boolean }) {
  const [open, setOpen] = useState(false)
  const fields = turn.fields
  return (
    <div className="@container">
      <Line source={turn.source} {...eventWords(turn, run.message)} time={at(run.queuedAt)} faint={faint} open={open} press={fields.length ? () => setOpen(!open) : undefined} />
      {fields.length > 0 && (
        <Collapse open={open} room="at-once">
          <dl className="selectable grid grid-cols-[96px_minmax(0,1fr)] gap-x-3 gap-y-1 pt-1 pb-2 pl-6 text-sm">
            {fields.map(([name, value]) => (
              <div key={name} className="contents">
                <dt className="truncate text-muted-foreground">{name}</dt>
                <dd className="line-clamp-3 break-words text-secondary">{value}</dd>
              </div>
            ))}
          </dl>
        </Collapse>
      )}
    </div>
  )
}

/** Quiet events in a row. They open in their place. */
export function Fold({ runs, title, source, first, children }: { runs: readonly Run[]; title: string; source: string; first: boolean; children: ReactNode }) {
  const [open, setOpen] = useState(false)
  const [from, to] = [at(runs[0]?.queuedAt), at(runs.at(-1)?.queuedAt)]
  return (
    <div className={cn('@container', !first && 'pt-7')}>
      <Line source={source} name={title} title={`Nothing to report between ${from} and ${to}.`} time={to} faint open={open} press={() => setOpen(!open)} />
      <Collapse open={open} room="at-once">
        <div className="border-l border-border pl-4">{children}</div>
      </Collapse>
    </div>
  )
}

/** One faint line under a turn. */
export const Faint = ({ children }: { children: ReactNode }) => <p className="selectable text-sm text-muted-foreground">{children}</p>

/** A session that the bot started for a part of the work. `said`: the first line of what the bot said of its end. */
export function WorkerCard({ worker, said }: { worker: Worker; said: string | undefined }) {
  const title = worker.title ?? 'A session it started'
  return (
    <div className="mt-3 flex max-w-140 items-center gap-3 rounded-md px-3.5 py-2.5 ring-1 ring-border">
      {worker.done ? <Icon icon={Check} size={16} className="shrink-0 text-icon" /> : <Spinner size={14} className="shrink-0" />}
      <div className="min-w-0 flex-1 text-sm">
        <p className="truncate font-medium text-foreground">{title}</p>
        <p className="truncate text-muted-foreground">{worker.done ? (said ?? 'Finished') : 'Working…'}</p>
      </div>
      <Button size="sm" variant="ghost" aria-label={`Open ${title}`} onClick={() => navigate('session', { session: worker.session })}>
        Open
      </Button>
    </div>
  )
}
