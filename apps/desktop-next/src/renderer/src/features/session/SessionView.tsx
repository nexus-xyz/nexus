import { Suspense, useEffect, useState } from 'react'
import { X } from 'lucide-react'
import { limitBar } from '@shared/view-models'
import { FileLinks } from '@/features/files'
import { LocalBanner } from '@/features/local-banner'
import { OfflineStrip } from '@/features/safety'
import { useStanding } from '@/models/account'
import { answered, cue, inView } from '@/models/cue'
import { placeOf } from '@/models/places'
import { arrivedAs, hasEnded, isStart, readBack, useHeldBack, useLists, useFamily, useLive, useLost, useNeverRan, useProject, useServerOf, useSessionRow, retryLists, useMoved, viewOf } from '@/models/sessions'
import { holdParts, part } from '@/models/registry'
import { Slot } from '@/models/registry/Slot'
import { navigate, replaceRoute } from '@/models/navigation'
import { useSaysProject } from '@/models/workbench/place'
import { toggleIdeSession, useIsIde } from '@/models/ide'
import { BoxSide, Button, EmptyState, IconButton, Pills, ViewBar } from '@/ui'
import { useTitle } from '@/lib/useTitle'
import { call, platform } from '@/services/platform'
import { AllowBar } from './components/AllowBar'
import { usePaid } from './components/SessionPickers'
import { LowPlan } from '@/features/gauge'
import { Prompts } from './components/PromptCard'
import { SessionComposer } from './components/SessionComposer'
import { SessionHeader } from './components/SessionHeader'
import { SessionLinks } from './components/SessionLinks'
import { useClosed } from './components/States'
import { Transcript, TranscriptSkeleton } from './components/Transcript'
import { closeFind, useTarget } from './find'
import { ContinueBar } from './components/ContinueBar'
import { LANE } from './lane'

/** These load when there is something to say. */
const Closed = part(() => import('./components/Closed').then((m) => m.Closed))
const LimitBar = part(() => import('./components/LimitBar').then((m) => m.LimitBar))
const MovedBar = part(() => import('./components/MovedBar').then((m) => m.MovedBar))
const Queue = part(() => import('./components/Queue').then((m) => m.Queue))
const NotSent = part(() => import('./components/NotSent').then((m) => m.NotSent))
const Subsessions = part(() => import('./components/Family').then((m) => m.Subsessions))
/** Fetched ahead when the app is idle, so the keys after Ctrl+F reach it. */
const FindBar = part<{ session: string }>(() => import('./components/FindBar').then((m) => m.FindBar))

const GoToMessage = part(() => import('./components/GoToMessage').then((m) => m.GoToMessage))

function Waiting({ session }: { session: string }) {
  const queue = useLive(session, (s) => s.queue)
  const over = hasEnded(useServerOf(session), useSessionRow(session)?.state)
  const lost = useLost(session).length > 0
  const back = useHeldBack(session).length > 0
  // No Resume and no Send now for what waits in one that ended, whatever its server says holds it.
  const never = useNeverRan(session, over ? queue : undefined)
  return (
    <Suspense>
      {never.length > 0 && <NotSent session={session} all={never} queue={queue} />}
      {((queue.length > 0 && !over) || lost || back) && <Queue session={session} over={over} />}
    </Suspense>
  )
}

function LowBar({ session }: { session: string }) {
  const paid = usePaid(session)
  return paid ? <LowPlan {...paid} /> : null
}

/** One session: its bar, its transcript, what waits on the person, and the composer. `compact`: Ask Nexus has a bar of its own. */
export function SessionView({ session, message, compact }: { session: string; message?: string; compact?: boolean }) {
  // A start that a server has named: an address of before leads to it.
  const real = arrivedAs(session)
  const known = useSessionRow(session) !== undefined
  const settled = useLists((s) => (s.loaded.local || s.loaded.cloud) && !s.unsure)
  const away = useLists((s) => !!s.failed.cloud || !!s.failed.local)
  // Until the app knows who the person is, it reads nothing that this device keeps for them, and a start is one of those.
  const checking = useStanding() === 'checking'
  const over = isStart(session) && !known && !checking
  useEffect(() => {
    if (real) replaceRoute('session', { session: real })
    else if (over) replaceRoute('home')
  }, [real, over])
  if (known)
    return (
      <>
        <Open key={viewOf(session)} session={session} compact={compact} />
        {message && (
          <Suspense>
            <GoToMessage session={session} message={message} />
          </Suspense>
        )}
      </>
    )
  if (over) return <ViewBar />
  return (
    <>
      <ViewBar />
      <OfflineStrip session={session} />
      {away ? (
        <EmptyState page className="flex-1" title="Couldn't load this session" description="Not all of your sessions could be loaded, and this may be one of them." action={<Button onClick={retryLists}>Try again</Button>} />
      ) : settled ? (
        <EmptyState page className="flex-1" title="This session isn't available" description="It was deleted, or it belongs to another organization." action={<Button onClick={() => navigate('home')}>New session</Button>} />
      ) : (
        <TranscriptSkeleton />
      )}
    </>
  )
}

/** Whether the transcript can show: with the row where the person was, which can be far up. */
function usePlace(session: string): boolean {
  const [key] = useState(() => placeOf(session).transcript?.key.replace(/^(?:earlier:|card:|fold:|agents:)+/, ''))
  const [shown, setShown] = useState(false)
  const loaded = useLive(session, (s) => s.loaded)
  const here = useLive(session, (s) => shown || (s.loaded && (!key || s.from === 0 || !!s.stuck || s.rows.some((row) => row.key === key))))
  if (here && !shown) setShown(true)
  useEffect(() => {
    if (loaded && !shown) void readBack(session, ({ rows }) => rows.some((row) => row.key === key))
  }, [loaded, shown, session, key])
  return here
}

function Open({ session, compact }: { session: string; compact?: boolean }) {
  const loaded = usePlace(session)
  const ended = useLive(session, (s) => (s.phase.kind === 'ended' ? s.phase.error.message : undefined))
  const row = useSessionRow(session)
  const moved = useMoved(session)
  const handed = useFamily(session).some((one) => one.parent === session)
  // Then the transcript says it, with a way to try again, and a message can still go.
  const unread = useLive(session, (s) => s.rows.length === 0) && row?.where.kind === 'cloud'
  const finding = useTarget((s) => s.finding)
  const closed = useClosed(session)
  const here = row?.where.kind === 'local'
  const ide = useIsIde(session)
  const begins = isStart(session)
  const project = useProject(row?.project)
  // A start has no name of its own yet. Ask Nexus is beside another view, which names the window.
  useTitle(compact || begins ? undefined : row?.title)

  useEffect(() => closeFind, [])

  // Its first picture comes before all that the app gets ready for later.
  useEffect(() => (loaded ? undefined : holdParts()), [loaded])

  useEffect(() => inView(session), [session])

  useEffect(() => {
    if (here && platform().has.localEngine) void call('local.opened', { session }).catch(() => {})
  }, [here, session])

  // An answer that lands in the session on the screen. The others tell with a notification.
  useEffect(
    () =>
      useLists.subscribe(({ sessions }, was) => {
        if (answered(was.sessions.get(session)?.row, sessions.get(session)?.row)) cue('answer', session)
      }),
    [session],
  )

  useEffect(() => {
    performance.mark('session-open')
  }, [])

  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      {!compact &&
        (ide ? (
          // Beside the editor. The session's own bar is over both (features/ide).
          <div className="flex h-head shrink-0 items-center border-b border-border pr-2 pl-3">
            <h2 className="min-w-0 flex-1 truncate text-sm font-medium">{row?.parent ? 'Agent' : 'Session'}</h2>
            <IconButton size="sm" icon={X} label="Hide the session" onClick={toggleIdeSession} />
          </div>
        ) : (
          <SessionHeader session={session} />
        ))}
      {begins && <Says project={project} />}
      {!compact && <OfflineStrip session={session} />}
      {finding && (
        <Suspense>
          <FindBar session={session} />
        </Suspense>
      )}
      {loaded ? (
        <SessionLinks session={session}>
          <FileLinks session={session}>
            <Transcript session={session} />
          </FileLinks>
        </SessionLinks>
      ) : (
        <TranscriptSkeleton />
      )}
      {/* Notices stay above it, with the bars that have buttons. */}
      <BoxSide value="top">
        <div data-bottom-bar className={`${LANE} flex shrink-0 flex-col gap-2 pt-1 pb-(--page-foot,16px)`}>
          {!begins && (
            <>
              <Suspense>{handed && <Subsessions session={session} />}</Suspense>
              <Pills>
                {/* One whose plan was stopped has nothing to wake. */}
                {closed !== 'stopped' && <Slot name="session.tray" session={session} />}
                <Suspense>{moved && <MovedBar session={session} />}</Suspense>
                {row?.where.kind === 'cloud' && <AllowBar session={session} />}
                <Suspense>{row && limitBar(row) && <LimitBar session={session} />}</Suspense>
                {here && !closed && !ended && row?.agent && <LowBar session={session} />}
                {!closed && !ended && <ContinueBar session={session} />}
                {/* A session of this computer says it when the service here cannot run it. */}
                {here && !closed && <LocalBanner />}
              </Pills>
              {closed !== 'person' && <Waiting session={session} />}
              {closed !== 'person' && <Prompts session={session} />}
            </>
          )}
          {closed ? (
            // As high as it is: the transcript above does not move.
            <Suspense fallback={<div className="h-10" />}>
              <Closed session={session} why={closed} />
            </Suspense>
          ) : ended && !unread ? (
            <p role="status" className="py-2 text-center text-sm text-muted-foreground">
              {ended}
            </p>
          ) : (
            <SessionComposer session={session} />
          )}
        </div>
      </BoxSide>
    </div>
  )
}

/** The folder that it starts in: what stands beside New session stays (models/ide.ts). */
function Says({ project }: { project: ReturnType<typeof useProject> }) {
  useSaysProject(project)
  return null
}
