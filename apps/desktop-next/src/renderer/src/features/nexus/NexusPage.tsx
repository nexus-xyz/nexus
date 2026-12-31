import { type ReactNode, Suspense, useEffect, useMemo, useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Brain, Calendar, CloudOff, Ellipsis, Lightbulb, MessageCircle, Pause, Play, ShieldCheck } from 'lucide-react'
import { showHidden } from '@shared/links'
import type { Brief, Intro } from '@shared/nexus-agent/settings'
import { attentionOf, markOf } from '@shared/view-models/attention'
import { Composer, StartBox } from '@/features/composer'
import { age, timeOfDay } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { useAccess } from '@/models/access'
import { readBegin } from '@/features/home'
import { useMeetingsOn } from '@/features/meetings'
import { writeDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { askPauseNexus, nexusSessions, resumeNexus, useNexusAway, useNexusPaused, useNexusThere } from '@/models/nexusState'
import { part } from '@/models/registry'
import { Slot } from '@/models/registry/Slot'
import { useScopeEpoch } from '@/models/scope'
import { useLists } from '@/models/sessions'
import { now } from '@/services/core'
import { call } from '@/services/platform'
import { Button, EmptyState, Icon, IconButton, ListRow, LogoMark, LogoMarkSmall, Menu, MenuContent, MenuTrigger, StatusMark, ViewBar } from '@/ui'
import { StartHead } from '@/ui/StartHead'
import { useBrief } from './brief'
import { ideasFor, readsLine } from './ideaList'
import { NexusModelChip } from './Model'
import { NexusItems } from './NexusItems'
import { RoutineRows } from './Routines'
import { useConnectorCatalog } from './useConnectorCatalog'
import { useRoutines } from './useRoutines'

const RoutinePage = part(() => import('./Routines').then((m) => m.RoutinePage))
const Ideas = part(() => import('./Ideas').then((m) => m.Ideas))

/** Whose words these are among the drafts: as those of a bot. */
const DRAFT = 'bot:nexus'
const SESSIONS = 6
/** How long what is under the message box waits for what it does not know yet, in ms: it comes whole, and nothing moves. */
const PATIENCE = 1000

/** Nexus, the person's own agent and the first of their bots: ask it, what it wrote this morning, and what was asked before.
 * Each question starts a session like any other. */
export function NexusPage({ routine }: { routine?: string }) {
  const there = useNexusThere()
  if (!there)
    return (
      <>
        <ViewBar border />
        <div className="flex min-h-0 flex-1 items-center justify-center">
          <EmptyState title="Nexus isn't available here" description="Your account has no agent of its own, or it can't be reached now." action={<Button size="sm" onClick={() => navigate('home')}>New session</Button>} />
        </div>
      </>
    )
  if (routine) return <Suspense><RoutinePage key={routine} id={routine} /></Suspense>
  return (
    <>
      <Head />
      <div className="scroll-y min-h-0 flex-1 phone:flex phone:flex-col">
        <StartHead mark={<LogoMark className="size-8 text-foreground" />} name="Nexus" line="Ask about your work, or hand something over." />
        <div className="mx-auto flex w-full max-w-lane flex-col px-6 pb-16 phone:px-3 phone:pb-0">
          <Ask />
          <Under />
        </div>
      </div>
    </>
  )
}

function Head() {
  const paused = useNexusPaused()
  const meetings = useMeetingsOn()
  return (
    <ViewBar border className="@container">
      <LogoMarkSmall className="size-5 shrink-0 text-foreground" />
      <div className="flex min-w-0 flex-1 items-center gap-2">
        <h1 className="min-w-0 truncate text-row font-semibold text-foreground">Nexus</h1>
        {paused && <span className="flex h-5 shrink-0 items-center rounded-sm bg-well px-1.5 text-xs text-muted-foreground">Paused</span>}
      </div>
      <div className="no-drag flex shrink-0 items-center gap-1 @max-[560px]:hidden">
        {meetings && (
          <Button size="sm" variant="ghost" icon={Calendar} onClick={() => navigate('meetings')}>
            Meetings
          </Button>
        )}
        <Button size="sm" variant="ghost" icon={ShieldCheck} onClick={() => navigate('settings', { section: 'assistant' })}>
          Permissions
        </Button>
        <Button size="sm" variant="ghost" icon={Brain} onClick={() => navigate('settings', { section: 'memory' })}>
          Memory
        </Button>
        {paused !== undefined && (
          <Button size="sm" variant="ghost" icon={paused ? Play : Pause} onClick={() => (paused ? void resumeNexus() : askPauseNexus())}>
            {paused ? 'Resume' : 'Pause'}
          </Button>
        )}
      </div>
      <div className="no-drag hidden shrink-0 @max-[560px]:block">
        <Menu>
          <MenuTrigger asChild>
            <IconButton icon={Ellipsis} label="More for Nexus" tooltip={false} />
          </MenuTrigger>
          <MenuContent align="end">
            <NexusItems meetings={meetings} />
          </MenuContent>
        </Menu>
      </div>
    </ViewBar>
  )
}

/** The session's page opens with the words in it, and says there how the start goes. */
const begins = async (text: string) => {
  const { begin } = await readBegin()
  begin({ text, server: 'nexus', chat: true }, { way: 'nexus', draft: DRAFT, words: text })
  return true
}

function Ask() {
  const paused = useNexusPaused()
  const away = useNexusAway()
  return (
    <>
      <StartBox>
        <Composer draft={DRAFT} nexus blocked={paused} why={paused ? 'Nexus is paused. Resume it to send.' : undefined} placeholder="Message Nexus" onSend={begins}>
          <NexusModelChip />
        </Composer>
      </StartBox>
      {paused ? (
        <Line icon={Pause} action={<Button size="sm" onClick={() => void resumeNexus()}>Resume</Button>}>
          Nexus is paused. It answers nothing and sends nothing until you resume.
        </Line>
      ) : (
        away && (
          <Line icon={CloudOff}>
            Nexus can&apos;t be reached right now. Your words stay here.
          </Line>
        )
      )}
    </>
  )
}

const Line = ({ icon, action, children }: { icon: typeof Pause; action?: ReactNode; children: ReactNode }) => (
  <div role="status" className="mt-2 flex flex-wrap items-center gap-2 rounded-lg bg-card py-2.5 pr-2.5 pl-3 text-sm ring-1 ring-ring-panel">
    <Icon icon={icon} className="text-muted-foreground" />
    <span className="min-w-0 flex-1 basis-60 break-words text-secondary">{children}</span>
    {action}
  </div>
)

/** The first time, what Nexus can read and three things to ask. Later the brief and the sessions, or three ideas while
 * there is neither. A part with nothing in it is not there. */
function Under() {
  const { intro, known } = useIntro()
  const { brief, known: briefKnown } = useBrief()
  const { known: catalogKnown } = useConnectorCatalog()
  const listed = useLists((s) => s.loaded.nexus || !!s.failed.nexus)
  const rows = useRecent()
  const { routines = [], known: routinesKnown } = useRoutines()
  const away = useNexusAway()
  const [late, setLate] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setLate(true), PATIENCE)
    return () => clearTimeout(timer)
  }, [])
  if (!late && !(known && briefKnown && catalogKnown && listed && routinesKnown)) return null
  return (
    <div className="flex animate-fade flex-col gap-8 pt-8">
      {intro && <FirstTime intro={intro} />}
      {brief && <MorningBrief brief={brief} />}
      {routines.length > 0 && (
        <Part title="Schedules">
          <RoutineRows routines={routines} />
        </Part>
      )}
      {rows.length > 0 && <Sessions rows={rows} />}
      <Slot name="nexus.below" />
      {!intro && !away && <MoreIdeas some={!brief && rows.length === 0} />}
    </div>
  )
}

const Part = ({ title, aside, children }: { title: string; aside?: ReactNode; children: ReactNode }) => (
  <section aria-label={title} className="flex flex-col gap-1.5">
    <header className="flex items-baseline gap-3 px-2">
      <h2 className="flex-1 text-sm font-semibold text-muted-foreground">{title}</h2>
      {aside}
    </header>
    {children}
  </section>
)

/** What Nexus wrote this morning, as it also sends it in Slack. */
const MorningBrief = ({ brief }: { brief: Brief }) => (
  <Part title="Morning brief" aside={<time dateTime={brief.at} className="text-xs text-faint">{timeOfDay(brief.at)}</time>}>
    <div className="selectable flex flex-col gap-1.5 px-2 text-sm break-words text-foreground">
      <p>{showHidden(brief.head)}</p>
      {brief.lines.length > 0 && (
        <ul className="flex list-disc flex-col gap-1 pl-4 marker:text-faint">
          {brief.lines.map((line, at) => (
            <li key={at}>{showHidden(line)}</li>
          ))}
        </ul>
      )}
    </div>
  </Part>
)

function useRecent() {
  const sessions = useLists((s) => s.sessions)
  return useMemo(
    () =>
      nexusSessions({ sessions })
        .filter((row) => !row.archived)
        .sort((a, b) => Date.parse(b.actedAt ?? b.updatedAt) - Date.parse(a.actedAt ?? a.updatedAt))
        .slice(0, SESSIONS),
    [sessions],
  )
}

function Sessions({ rows }: { rows: ReturnType<typeof useRecent> }) {
  useTick(60_000)
  return (
    <Part title="Recent sessions">
      <div className="flex flex-col">
        {rows.map((row) => {
          const mark = markOf(row, attentionOf(row, undefined))
          return (
            <ListRow
              key={row.id}
              icon={MessageCircle}
              label={row.title || 'New session'}
              onClick={() => navigate('session', { session: row.id })}
              trailing={mark === 'idle' ? <span className="text-xs text-faint tabular-nums">{age(Date.parse(row.actedAt ?? row.updatedAt), now('nexus'))}</span> : <StatusMark mark={mark} />}
            />
          )
        })}
      </div>
    </Part>
  )
}

/** `some`: the page has nothing else, so three of them stand there. */
function MoreIdeas({ some }: { some: boolean }) {
  const [open, setOpen] = useState(false)
  const { catalog } = useConnectorCatalog()
  return (
    <div className="flex flex-col items-start">
      {some && ideasFor(catalog).slice(0, 3).map(([title, line]) => <Starter key={title} line={line} />)}
      <Button size="sm" variant="ghost" className="text-muted-foreground" onClick={() => setOpen(true)}>
        {some ? 'More ideas' : 'See ideas'}
      </Button>
      {open && (
        <Suspense>
          <Ideas draft={DRAFT} close={() => setOpen(false)} />
        </Suspense>
      )}
    </div>
  )
}

/** The service says whether this person saw it before, in any app. It counts as seen from now on, and stays until they
 * have left this page for a minute. */
function useIntro() {
  const epoch = useScopeEpoch()
  const { data: intro, isPending } = useQuery({ queryKey: ['nexus', 'intro', epoch], queryFn: () => call('nexus.intro'), staleTime: Infinity, gcTime: 60_000, retry: false })
  const fresh = !!intro
  useEffect(() => {
    if (fresh) void call('nexus.introSeen').catch(() => {})
  }, [fresh])
  return { intro, known: !isPending }
}

/** Something to ask. A press puts it in the message box. */
const Starter = ({ line }: { line: string }) => (
  <button type="button" onClick={() => writeDraft(DRAFT, line)} className="focus-ring transition-state flex min-h-8 w-full items-center gap-2 rounded-sm px-2 py-1 text-left text-sm text-foreground hover:bg-hover active:bg-pressed">
    <Icon icon={Lightbulb} size={16} className="shrink-0 text-icon" />
    <span className="min-w-0 flex-1 break-words">{showHidden(line)}</span>
  </button>
)

/** What it can read, and three things to ask. A press fills the message box. */
function FirstTime({ intro }: { intro: Intro }) {
  const { known, orgName, personal } = useAccess()
  const reads = readsLine(intro.reads, known && !personal ? orgName : '')
  return (
    <section aria-label="Ask Nexus" className="flex flex-col">
      {reads && <p className="px-2 pb-2 text-xs text-muted-foreground">{showHidden(reads)}</p>}
      {intro.starters.map((line) => (
        <Starter key={line} line={line} />
      ))}
    </section>
  )
}
