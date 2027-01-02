import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { ArrowDown, Clock, Lock, TriangleAlert } from 'lucide-react'
import { useQuery } from '@tanstack/react-query'
import type { Bot, NewBotProposal, Proposal, Run } from '@shared/rest/bots'
import { OpensDown } from '@/features/composer'
import { LANE, Said, StoredRows } from '@/features/session'
import { useAccess } from '@/models/access'
import { failed } from '@/models/notices'
import type { Row } from '@/models/sessions'
import { usePhone } from '@/models/settings'
import { now } from '@/services/core'
import { clock } from '@/lib/format'
import { cn } from '@/lib/cn'
import { useTick } from '@/lib/useTick'
import { Button, EmptyState, Icon, IconButton, Loaded, Skeleton, Spinner } from '@/ui'
import { useAdmin } from '../api'
import { useLate } from '@/ui/Loaded'
import { StartHead } from '@/ui/StartHead'
import { BotMark } from '../Facet'
import { canChange } from '../rules/bots'
import { asksForJob, waitsForTrigger } from '../rules/hello'
import { type Act, closedLine, type Line, live, type Note, refuses, sessionOf, type Standing, stand } from '../rules/runs'
import { rowsOf, stoppedIn } from '../rules/steps'
import { aloneLine, firstLine, isQuiet, itemsOf, quietLine, workersOf } from '../rules/turns'
import { NEWEST, sendTo, type Steps, takeBack, useChat, useSteps } from './chatRuns'
import { Composer } from './Composer'
import { Hello, NoTrigger } from './Hello'
import { useModelMarks } from './marks'
import { useGauge, usePays } from './pay'
import { NewBotCard } from './NewBotCard'
import { SetupCard } from './SetupCard'
import { useNewBots, useProposals } from './setup'
import { triggersQuery } from './triggers'
import { EventRow, Faint, Fold, WorkerCard } from './Turns'

/** The bot's one chat: each message or trigger, and what the run it started did. */
export function Chat({ bot }: { bot: Bot }) {
  const { chat, runs, talk, local, error, again } = useChat(bot)
  const [asked, setAsked] = useState<ReadonlySet<string>>(new Set())
  const steps = useSteps(runs ?? [], (run, at) => at < NEWEST || live(run) || asked.has(run.id), talk, local)
  const proposals = useProposals(bot.id, !!runs?.some(live))
  const newBots = useNewBots(!!runs?.some(live))?.filter(({ from }) => from === bot.id) ?? NO_NEW_BOTS
  // A wait says how long it is, and a slow start says so.
  useTick(15_000)
  const at = now()
  const stands = (runs ?? []).map((run) => ({ run, ...stand(bot, run, runs!, !!steps.get(run.id)?.log?.events.length, at, talk) }))
  const shown = stands.filter(({ place }) => place === 'chat').reverse()
  // One whose run is not in the chat stands at its end.
  const apart = newBots.filter(({ run }) => !shown.some((one) => one.run.id === run))
  // Until it is known where the box belongs it is not seen, unless that takes long.
  const late = useLate(!!runs)
  const phone = usePhone()
  const admin = useAdmin()
  const { features } = useAccess()
  // A new bot speaks at once: there is nothing to wait for before its greeting.
  const asks = asksForJob(bot)
  const ready = !!runs || asks
  const mine = canChange(bot, admin)
  const triggers = useQuery({ ...triggersQuery(bot.id), enabled: mine && !features.botSetup && !!bot.greeting && !asks }).data
  // A bot that sets itself up can add its triggers.
  const waits = features.botSetup ? undefined : waitsForTrigger(bot, shown.map(({ run }) => run), triggers)
  if (!runs && error)
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center">
        <EmptyState title="Couldn't load the chat" description={error.message} action={<Button size="sm" onClick={again}>Try again</Button>} />
      </div>
    )
  // The first look is that of a new session. The first message takes the box to the foot.
  const first = !!runs && !shown.length && !bot.greeting
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      {first ? (
        <StartHead mark={<BotMark bot={bot} size={40} className="text-foreground" />} name={bot.name} line={bot.job || 'Message it, or wait for a trigger.'} />
      ) : (
        <Loaded ready={ready} placeholder={<Opening />} className="flex min-h-0 flex-1 flex-col">
          <Runs>
            {bot.greeting && <Hello bot={bot} examples={asks && mine && !shown.length} />}
            {itemsOf(shown.map(({ run }) => run)).map((item, n) => {
              const view = (run: Run, first: boolean) => (
                <RunView key={run.id} bot={bot} run={run} line={shown.find((one) => one.run === run)!.line} runs={runs!} first={first} chat={chat} steps={steps.get(run.id)} all={steps} proposal={proposals?.find((one) => one.run === run.id)} newBots={newBots.filter((one) => one.run === run.id)} show={() => setAsked((all) => new Set(all).add(run.id))} noTrigger={run.id === waits} />
              )
              const top = n === 0 && !bot.greeting
              return item.kind === 'run' ? view(item.run, top) : <Fold key={item.key} runs={item.runs} title={item.title} source={item.source} first={top}>{item.runs.map((run) => view(run, false))}</Fold>
            })}
            {apart.map((one) => (
              <NewBotCard key={one.id} proposal={one} />
            ))}
          </Runs>
        </Loaded>
      )}
      <OpensDown when={first && !phone}>
        <div className={cn('flex shrink-0 flex-col', !ready && !late && 'opacity-0')}>
          <Composer bot={bot} chat={chat} runs={runs ?? []} queued={stands.filter(({ place }) => place === 'queue').map(({ run }) => run).reverse()} steps={steps} />
        </div>
      </OpensDown>
    </div>
  )
}

const Opening = () => (
  <div role="status" aria-label="Opening the chat" className={`${LANE} flex flex-col gap-3.5 pt-6`}>
    <Skeleton width="40%" className="ml-auto h-9" />
    <Skeleton width="70%" />
    <Skeleton width="55%" />
  </div>
)

/** The sessions that the bot started in this turn. */
const Workers = ({ run, runs, steps }: { run: Run; runs: readonly Run[]; steps: Steps }) =>
  workersOf(run, runs).map((worker) => {
    const end = runs.find(({ turn }) => turn?.kind === 'worker_end' && turn.worker?.session === worker.session)
    return <WorkerCard key={worker.session} worker={worker} said={end && firstLine(steps.get(end.id)?.log?.events ?? [])} />
  })

/** It stays at its end while the person is there, as new steps come in. */
function Runs({ children }: { children: React.ReactNode }) {
  const scroller = useRef<HTMLDivElement>(null)
  const content = useRef<HTMLDivElement>(null)
  const held = useRef(true)
  const was = useRef(0)
  const [atEnd, setAtEnd] = useState(true)
  const toEnd = useCallback(() => {
    const view = scroller.current
    if (!view) return
    view.scrollTo({ top: view.scrollHeight })
    was.current = view.scrollTop
  }, [])
  useLayoutEffect(toEnd, [toEnd])
  useEffect(() => {
    const seen = new ResizeObserver(() => {
      const { scrollHeight, scrollTop, clientHeight } = scroller.current!
      // The person went up, and the browser has not told of it yet. Shorter steps leave it at its end.
      if (scrollTop < was.current - 1 && scrollHeight - scrollTop - clientHeight >= 40) return
      if (held.current) toEnd()
    })
    seen.observe(content.current!)
    seen.observe(scroller.current!)
    return () => seen.disconnect()
  }, [toEnd])
  const look = () => {
    const { scrollHeight, scrollTop, clientHeight } = scroller.current!
    // Only a move up lets go of the end: new steps can come in between a move to the end and this call.
    if (scrollHeight - scrollTop - clientHeight < 40) held.current = true
    else if (scrollTop < was.current) held.current = false
    was.current = scrollTop
    if (held.current !== atEnd) setAtEnd(held.current)
  }
  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      <div ref={scroller} onScroll={look} className="scroll-y min-h-0 flex-1">
        <div ref={content} className={`${LANE} pt-7 pb-5`}>
          {children}
        </div>
      </div>
      {!atEnd && (
        <div className="absolute bottom-3 left-1/2 -translate-x-1/2 animate-fade rounded-full bg-lid shadow-pop ring-1 ring-ring-menu">
          <IconButton icon={ArrowDown} label="Go to the end" className="rounded-full hover:bg-menu" onClick={toEnd} />
        </div>
      )}
    </div>
  )
}

const NO_ROWS: readonly Row[] = []
const NO_NEW_BOTS: readonly NewBotProposal[] = []

function RunView({ bot, run, runs, line, chat, steps, all, proposal, newBots, first, noTrigger, show }: Pick<Standing, 'line'> & { noTrigger: boolean; proposal: Proposal | undefined; newBots: readonly NewBotProposal[]; bot: Bot; run: Run; runs: readonly Run[]; chat: string | undefined; steps: ReturnType<Steps['get']>; all: Steps; first: boolean; show(): void }) {
  const { orgName } = useAccess()
  const [asked, setAsked] = useState(false)
  const log = steps?.log
  const { reason, turn } = run
  const code = reason?.code
  const events = log?.events
  const rows = useMemo(() => (events?.length ? rowsOf(events, code ? { reason: { code } } : {}) : NO_ROWS), [events, code])
  const session = sessionOf(run) ?? turn?.session
  const quiet = !!turn && isQuiet(turn)
  const note = line.kind === 'note' && !(log && stoppedIn(log.events)) ? line : undefined
  const mark = useModelMarks((all) => (all[bot.id]?.after === run.id ? all[bot.id]!.words : undefined))
  const unread = !!session && !quiet && !live(run) && (!steps || steps.broke)
  const reading = asked && !!steps && !log && !steps.broke
  return (
    <article aria-label={run.message ? 'Message and run' : 'Triggered run'} className={first ? undefined : 'pt-7'}>
      {turn && turn.kind !== 'message' ? (
        // The card of a session says that it ended, where the bot started it.
        turn.kind !== 'worker_end' && <EventRow run={run} turn={turn} faint={quiet} />
      ) : run.message ? (
        <div className="flex flex-col items-end gap-1">
          <Said body={run.message} session={run.id} id="message" />
        </div>
      ) : (
        <Between>A trigger started this run.</Between>
      )}
      {rows.length > 0 && !quiet && (
        <div className="pt-3.5">
          <StoredRows rows={rows} session={session!} busy={live(run)} />
        </div>
      )}
      <NowLine run={run} line={line} rows={rows} />
      <div className="flex flex-col gap-1 pt-2.5 empty:hidden">
        {quiet && <Faint>{quietLine(turn)}</Faint>}
        {run.outcome && !rows.length && !quiet && !note && !live(run) && <p className="selectable text-base text-foreground">{run.outcome}</p>}
        {note && <NoteView bot={bot} run={run} note={note} chat={chat} />}
        {log?.kind === 'closed' && (
          <p className="flex items-center gap-2 text-sm text-muted-foreground">
            <Icon icon={Lock} size={14} className="text-faint" />
            {closedLine(log.why ?? 'refused', bot.owner === 'company' ? orgName || 'Your organization' : undefined, live(run))}
          </p>
        )}
        {!!turn?.posted.length && <Faint>Also posted in {turn.posted.join(', ')}.</Faint>}
        {run.alone && <Faint>{aloneLine(run.alone)}</Faint>}
        {(run.readOnly || unread || reading) && (
          <div className="flex items-center gap-2">
            {run.readOnly && (
              <span className="flex h-5 items-center gap-1 rounded-sm bg-well px-1.5 text-xs text-muted-foreground">
                <Icon icon={Lock} size={12} /> Read-only
              </span>
            )}
            {(unread || reading) && (
              <Button
                size="sm"
                variant="ghost"
                loading={reading}
                className="ml-auto text-muted-foreground"
                onClick={() => {
                  setAsked(true)
                  show()
                  steps?.again()
                }}
              >
                Show this run
              </Button>
            )}
          </div>
        )}
      </div>
      {/* Once the run ended: until then its steps come in above and would move the button under a press. */}
      {proposal && !live(run) && <SetupCard bot={bot} proposal={proposal} />}
      {!live(run) && newBots.map((one) => <NewBotCard key={one.id} proposal={one} />)}
      {noTrigger && <NoTrigger bot={bot} />}
      <Workers run={run} runs={runs} steps={all} />
      {mark && (
        <div className="pt-3.5">
          <Between>Future runs use {mark}</Between>
        </div>
      )}
    </article>
  )
}

/** Something about the chat itself, between two hairlines. */
const Between = ({ children }: { children: React.ReactNode }) => (
  <div className="flex items-center gap-3 text-xs text-muted-foreground before:h-px before:flex-1 before:bg-border after:h-px after:flex-1 after:bg-border">
    <span className="max-w-[80%] text-center">{children}</span>
  </div>
)

/** What the bot does right now. */
function NowLine({ run, line, rows }: { run: Run; line: Line; rows: readonly Row[] }) {
  if (line.kind !== 'starting' && line.kind !== 'working') return null
  const last = rows.at(-1)
  // The row above it says what it runs.
  const calls = last?.kind === 'tool' && last.state === 'running'
  // Its agent did not read the message yet.
  const starting = line.kind === 'starting' || !rows.length
  return (
    <div role="status" className="flex h-7 items-center gap-2 pt-2">
      <Spinner size={12} className="-ml-5 shrink-0 phone:ml-0" />
      <span className="shimmer shrink-0">{starting ? 'Starting…' : calls ? 'Working…' : 'Thinking…'}</span>
      <Since at={(starting ? run.queuedAt : undefined) ?? run.startedAt} />
    </div>
  )
}
function Since({ at }: { at: number | undefined }) {
  useTick(1000)
  return at === undefined ? null : <span className="shrink-0 text-xs text-faint tabular-nums">{clock(now() - at)}</span>
}

const ACTS: Record<Act, string> = { 'take-back': 'Cancel message', 'send-again': 'Send again', 'switch-account': 'Change billing', connect: 'Change billing' }

/** What happened to a run, or what it waits for, with the one thing to do about it. */
function NoteView({ bot, run, note, chat }: { bot: Bot; run: Run; note: Note; chat: string | undefined }) {
  const admin = useAdmin()
  const pays = usePays(bot)
  const [busy, setBusy] = useState(false)
  const mine = canChange(bot, admin)
  const { act } = note
  const offered = act && (act === 'send-again' ? !!chat && !refuses(bot) : act === 'take-back' ? mine : mine && !!pays)
  const press = async () => {
    if (act === 'switch-account' || act === 'connect') return useGauge.setState({ open: true })
    setBusy(true)
    if (act === 'take-back') await takeBack(bot, run)
    else await sendTo(bot.id, chat!, run.message!).catch(failed("Couldn't send it again"))
    setBusy(false)
  }
  return (
    <div role={note.trouble ? 'alert' : 'status'} className="flex items-center gap-2 text-sm">
      <Icon icon={note.trouble ? TriangleAlert : Clock} size={14} className={note.trouble ? 'text-destructive' : 'text-faint'} />
      <p className="selectable min-w-0 flex-1">
        <span className="text-foreground">{note.title}</span>
        {note.detail && <span className="text-muted-foreground"> · {note.detail}</span>}
      </p>
      {offered && (
        <Button size="sm" loading={busy} onClick={() => void press()}>
          {ACTS[act]}
        </Button>
      )}
    </div>
  )
}
