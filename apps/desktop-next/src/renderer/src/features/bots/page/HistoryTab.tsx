import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Ban, Bot as BotIcon, CalendarClock, Check, ChevronLeft, ChevronRight, CircleX, Clock, Hand, Lock, MessageCircle, Zap } from 'lucide-react'
import type { Bot, Run, Trigger } from '@shared/rest/bots'
import { navigate } from '@/models/navigation'
import { failed } from '@/models/notices'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { queryClient } from '@/services/query'
import { cn } from '@/lib/cn'
import { Button, Collapse, EmptyState, Icon, IconButton, type IconType, Loaded, StatusMark } from '@/ui'
import { KIND_ICONS } from '../KindMenu'
import { WaitingLines } from '@/features/settings'
import { triggersQuery } from './triggers'
import { askOlder, canOlder, costOf, firstPage, type History, isCapped, markOf, metaOf, outcomeOf, PAGE, rangeOf, type RunMark, sessionLabel, shownOf, takeHead, takeOlder, tookOf, whenOf, type Woke, wokeBy } from '../rules/history'
import { KNOWS_NOTHING, titleOf } from '../rules/triggers'
import { workersOf } from '../rules/turns'

const FOLLOW = 5000
const key = (bot: string) => ['bot-history', bot]
const GRID = 'grid grid-cols-[20px_132px_minmax(120px,230px)_minmax(0,1fr)_64px_minmax(56px,auto)] items-center gap-x-3 px-2 @max-[720px]:grid-cols-[20px_120px_minmax(0,1fr)_minmax(56px,auto)] phone:grid-cols-[20px_minmax(0,1fr)_auto]!'
/** What a narrow page leaves out: a press on the row says it. */
const WIDE = '@max-[720px]:hidden'

/** Every run of the bot, the newest first. The first page follows what runs. */
export function HistoryTab({ bot }: { bot: Bot }) {
  const [turned, setPage] = useState(0)
  const [reading, setReading] = useState(false)
  const read = queryClient.getQueryData<History>(key(bot.id))
  // More new runs than a page came in: the list started over, and so does this.
  const page = read && turned * PAGE < read.runs.length ? turned : 0
  const query = useQuery({
    queryKey: key(bot.id),
    queryFn: async () => {
      const head = await call('bots.runs', { bot: bot.id, limit: PAGE })
      const held = queryClient.getQueryData<History>(key(bot.id))
      return held ? takeHead(held, head) : firstPage(head)
    },
    refetchInterval: page === 0 ? FOLLOW : false,
  })
  const triggers = useQuery(triggersQuery(bot.id)).data
  const held = query.data && { ...query.data, page }
  const older = async () => {
    if (!held) return
    const ask = askOlder(held)
    if (!ask) return setPage(page + 1)
    setReading(true)
    try {
      const answer = await call('bots.runs', { bot: bot.id, ...ask })
      const next = takeOlder({ ...(queryClient.getQueryData<History>(key(bot.id)) ?? held), page }, answer)
      queryClient.setQueryData(key(bot.id), next)
      setPage(next.page)
    } catch (error) {
      failed("Couldn't load older runs")(error)
    }
    setReading(false)
  }
  return (
    <div className="scroll-y @container min-h-0 flex-1">
      <div className="mx-auto max-w-215 px-6 pt-6 pb-16">
        {query.isError && !held ? (
          <EmptyState title="Couldn't load the runs" description={query.error.message} action={<Button size="sm" onClick={() => void query.refetch()}>Try again</Button>} />
        ) : (
          <Loaded ready={!!held} placeholder={<WaitingLines what="its runs" />}>
            {held && (held.runs.length === 0 ? <EmptyState title="No runs yet" description={`${bot.name} runs when a trigger fires or you send a message.`} /> : <Runs key={page} held={held} triggers={triggers} />)}
          </Loaded>
        )}
        {held && (page > 0 || canOlder(held)) && (
          <nav aria-label="Pages" className="flex items-center justify-end gap-1 pt-3 text-xs text-muted-foreground">
            <span className="mr-1 tabular-nums">{rangeOf(held)}</span>
            <IconButton icon={ChevronLeft} label="Newer" size="sm" disabled={page === 0} onClick={() => setPage(page - 1)} />
            <IconButton icon={ChevronRight} label="Older" size="sm" busy={reading} disabled={reading || !canOlder(held)} onClick={() => void older()} />
          </nav>
        )}
        {held && isCapped(held) && <p className="pt-2 text-right text-xs text-muted-foreground">Only the latest 100 runs are shown.</p>}
      </div>
    </div>
  )
}

function Runs({ held, triggers }: { held: History; triggers: Trigger[] | undefined }) {
  const [open, setOpen] = useState<readonly string[]>([])
  return (
    <div className="text-sm">
      <div aria-hidden className={cn(GRID, 'h-8 border-b border-border text-xs text-faint phone:hidden')}>
        <span />
        <span>When</span>
        <span className={WIDE}>Triggered by</span>
        <span>Outcome</span>
        <span className={cn('text-right', WIDE)}>Duration</span>
        <span className="text-right">Cost</span>
      </div>
      <ul aria-label="Runs">
        {shownOf(held).map((run) => (
          <RunRow key={run.id} run={run} sessions={sessionsOf(run, held.runs)} trigger={triggers?.find(({ id }) => id === run.trigger)} open={open.includes(run.id)} toggle={() => setOpen(open.includes(run.id) ? open.filter((id) => id !== run.id) : [...open, run.id])} />
        ))}
      </ul>
    </div>
  )
}

/** A session that the bot started has its title once it ended. */
function sessionsOf(run: Run, runs: readonly Run[]) {
  const workers = workersOf(run, runs)
  const sessions = run.sessions.map((one) => ({ ...one, title: workers.find(({ session }) => session === one.id)?.title }))
  for (const { session, title } of workers) {
    if (!sessions.some(({ id }) => id === session)) sessions.push({ id: session, role: 'worker', title })
  }
  return sessions.map(({ id, role }, at) => ({ id, label: run.turn && role === 'run' ? 'Conversation' : sessionLabel(sessions, at) }))
}

const WOKE: Record<Woke['icon'], IconType> = { schedule: CalendarClock, github: KIND_ICONS.github!, slack: KIND_ICONS.slack!, linear: KIND_ICONS.linear!, chat: MessageCircle, bot: BotIcon, hand: Hand, event: Zap }
const TONES = { plain: 'text-foreground', faint: 'text-muted-foreground', strong: 'font-medium text-foreground', error: 'text-destructive' }

function RunRow({ run, sessions, trigger, open, toggle }: { run: Run; sessions: { id: string; label: string }[]; trigger: Trigger | undefined; open: boolean; toggle(): void }) {
  const at = now()
  const [mark, state] = markOf(run)
  const woke = wokeBy(run, trigger && titleOf(trigger, KNOWS_NOTHING))
  const outcome = outcomeOf(run)
  const when = whenOf(run.queuedAt, at)
  return (
    <li className="border-b border-border">
      <button type="button" aria-expanded={open} aria-label={[state, when, woke.short, outcome.text].join(', ')} onClick={toggle} className={cn(GRID, 'transition-state min-h-9 phone:min-h-11 phone:py-2 w-full rounded-sm text-left hover:bg-hover active:bg-pressed')}>
        <Mark mark={mark} />
        <span className="py-1 text-balance text-secondary tabular-nums">{when}</span>
        <span className={cn('flex min-w-0 items-center gap-2 text-secondary', WIDE)}>
          <Icon icon={WOKE[woke.icon]} size={14} className="text-icon" />
          <span title={woke.full} className="truncate">{woke.short}</span>
        </span>
        <span title={outcome.text} className={cn('truncate phone:col-span-2 phone:col-start-2 phone:row-start-2 phone:line-clamp-2 phone:whitespace-normal', TONES[outcome.tone])}>{outcome.text}</span>
        <span className={cn('text-right text-muted-foreground tabular-nums', WIDE)}>{tookOf(run, at)}</span>
        <span className="text-right text-muted-foreground tabular-nums phone:col-start-3 phone:row-start-1">{costOf(run.spendMicros)}</span>
      </button>
      <Collapse open={open}>
        <dl className="selectable grid grid-cols-[72px_minmax(0,1fr)] gap-x-3 gap-y-2 pt-1 pr-2 pb-3.5 pl-10 text-sm">
          <dt className="text-muted-foreground">Trigger</dt>
          <dd className="flex min-w-0 items-start gap-2">
            <span className="min-w-0 break-words whitespace-pre-wrap">{woke.full}</span>
            {run.readOnly && (
              <span className="flex h-5 shrink-0 items-center gap-1 rounded-sm bg-well px-1.5 text-xs text-muted-foreground">
                <Icon icon={Lock} size={12} /> Read-only
              </span>
            )}
          </dd>
          <dt className="text-muted-foreground">{outcome.why ? 'Why' : 'Outcome'}</dt>
          <dd className="break-words whitespace-pre-wrap">{outcome.text}</dd>
          {sessions.length > 0 && (
            <>
              <dt className="text-muted-foreground">Sessions</dt>
              <dd className="flex flex-col gap-1">
                {sessions.map(({ id, label }) => (
                  <span key={id} className="flex items-center gap-2">
                    <span title={label} className="min-w-0 flex-1 truncate">{label}</span>
                    <Button size="sm" variant="ghost" className="-my-1 text-muted-foreground" aria-label={`Open ${label}`} onClick={() => navigate('session', { session: id })}>
                      Open
                    </Button>
                  </span>
                ))}
              </dd>
            </>
          )}
          <dt className="sr-only">Times</dt>
          <dd className="col-span-2 text-xs text-faint tabular-nums">{metaOf(run)}</dd>
        </dl>
      </Collapse>
    </li>
  )
}

const GLYPHS = { done: Check, queued: Clock, cancelled: Ban, expired: CircleX }
const Mark = ({ mark }: { mark: RunMark }) => (
  <span className="flex size-4 items-center justify-center">{mark === 'running' || mark === 'failed' || mark === 'you' ? <StatusMark mark={mark} /> : <Icon icon={GLYPHS[mark]} size={14} className="text-faint" />}</span>
)
