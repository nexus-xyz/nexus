import type { ReactNode } from 'react'
import { AlarmClock, Bot, CircleX, Clock, Cloud, GitBranch, GitPullRequest, Laptop, Link, ListChecks, Server, SquareTerminal, TriangleAlert, Workflow } from 'lucide-react'
import { useShallow } from 'zustand/react/shallow'
import type { PullRequestFacts, SessionRow } from '@shared/nexus-kit/protocol/types'
import type { Mark } from '@shared/view-models'
import { optionalMillis } from '@shared/view-models/time'
import { age, agentOf, modelName, timeOfDay } from '@/lib/format'
import { cn } from '@/lib/cn'
import { navigate } from '@/models/navigation'
import { knownSession, useLists, useProject, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { machineLine, useMachine } from '@/features/cloud-machines'
import { PullIcon, summaryOf, urlsOf, useWatched } from '@/features/pull-request'
import { isOpen, type PullFacts, usePullFacts } from '@/models/pullFacts'
import { AgentMark, Button, HoverCardFrame, HoverCardSection, HoverCardTitle, Icon, type IconType, ProjectIcon, StatusMark } from '@/ui'
import { checkedWords, until, wakeWords, type WorkLine, workOf } from '../peek'

// What the hover card of a session row says: what its one row has no room for. The same card as Nexus GPUI's
// (apps/desktop/src/workspace/session_peek.rs): a head with the title and the state, a body that scrolls, and a foot
// with the pull request's action.

const REVIEWS_SHOWN = 6
const WORK_ICONS: Record<WorkLine['kind'], IconType> = { agent: Bot, shell: SquareTerminal, session: Link }

/** One fact, with what it is about as an icon before it. */
const Fact = ({ icon, mark, meta, wraps, className, children }: { icon?: IconType; mark?: ReactNode; meta?: string; wraps?: boolean; className?: string; children: ReactNode }) => (
  <p className={cn('flex gap-2', wraps ? 'items-start' : 'items-center')}>
    <span className={cn('flex shrink-0', wraps && 'pt-0.5')}>{mark ?? <Icon icon={icon!} size={14} className="text-icon" />}</span>
    <span className={cn('min-w-0 flex-1', wraps ? 'line-clamp-3' : 'truncate', className)}>{children}</span>
    {meta && <span className="shrink-0 font-hint text-faint">{meta}</span>}
  </p>
)
const Note = ({ children }: { children: ReactNode }) => <p className="text-faint">{children}</p>
const ago = (at: number) => (age(at, now()) === 'now' ? 'now' : age(at, now()))

export function SessionPeek({ session, state, mark = 'idle' }: { session: string; state?: string; mark?: Mark }) {
  const row = useSessionRow(session)
  const project = useProject(row?.project)
  const parent = useSessionRow(row?.parent ?? undefined)
  const parentProject = useProject(parent?.project)
  const machine = useMachine(row?.where.kind === 'cloud' ? session : undefined)
  const watched = useWatched(session)
  // The newest read's state, as the row shows it: a page or `gh` can have read it after the engine.
  const facts = usePullFacts((s) => s[session])
  // A parent's subsessions that opened pull requests. The rows are the stored ones, so the list is the same while they are.
  const kids = useLists(useShallow((s) => [...s.sessions.values()].flatMap(({ row: kid }) => (kid.parent === session && !kid.archived && urlsOf(kid).length ? [kid] : []))))
  if (!row) return null
  const at = optionalMillis(row.actedAt ?? row.updatedAt)
  const code = row.kind !== 'chat'
  const cloud = machine && machineLine(machine, now())
  const scheduled = mark === 'scheduled' || mark === 'scheduledUnread'
  const wakeAt = optionalMillis(row.wake?.at)
  const word = cloud?.text ?? (scheduled && wakeAt !== undefined ? wakeWords(wakeAt, now(), (one) => timeOfDay(new Date(one).toISOString())) : state)
  const urls = urlsOf(row)
  const told = watched?.pullRequests.map((one) => latest(one, facts))
  const shown = told?.find((pull) => pull.url === (watched?.shown ?? row.details?.pullRequest)) ?? told?.[0]
  const url = shown?.url ?? row.details?.pullRequest ?? urls.at(-1)
  const number = url && /(\d+)\/?$/.exec(url)?.[1]
  const place = row.where.kind === 'server' ? (row.where.name ?? 'A server') : row.where.kind === 'cloud' ? (machine?.name ?? 'Cloud') : (row.where.name ?? 'This computer')
  const branch = row.details?.worktree?.branch
  const read = watched?.problem ? `Last read failed: ${watched.problem}` : watched?.readAt ? checkedWords(Date.parse(watched.readAt), now()) : undefined
  return (
    <HoverCardFrame
      wide={!!shown || kids.length > 0}
      head={
        <>
          <HoverCardTitle age={at === undefined ? undefined : ago(at)}>{row.name ? `${row.name} · ${row.title}` : row.title}</HoverCardTitle>
          {word && (
            <p className={cn('flex items-center gap-1.5 font-medium', cloud?.tone === 'failed' || row.state === 'failed' ? 'text-destructive' : 'text-muted-foreground')}>
              <StatusMark mark={mark} still className={mark === 'idle' ? 'hidden' : undefined} />
              {word}
            </p>
          )}
          {cloud?.detail && <Note>{cloud.detail}</Note>}
        </>
      }
      foot={
        number && (
          <>
            <span className="min-w-0 truncate text-faint">{read}</span>
            <Button size="sm" icon={GitPullRequest} className="shrink-0" onClick={() => navigate('pull', { session, number })}>
              Open pull request
            </Button>
          </>
        )
      }
    >
      {row.background && <Background session={row} mark={mark} />}
      {row.wake && !scheduled && wakeAt !== undefined && (
        <HoverCardSection>
          <Note>Also scheduled</Note>
          <Fact icon={AlarmClock} meta={[timeOfDay(new Date(wakeAt).toISOString()), until(wakeAt, now())].filter(Boolean).join(" · ")}>
            {row.wake.reason.trim() || 'The agent set a wake-up'}
          </Fact>
          <Note>The agent goes on by itself then.</Note>
        </HoverCardSection>
      )}
      {row.wake && scheduled && (
        <HoverCardSection>
          <Fact icon={AlarmClock}>{row.wake.reason.trim() || 'The agent set a wake-up'}</Fact>
          <Note>The agent goes on by itself then.</Note>
        </HoverCardSection>
      )}
      <div className="flex flex-col gap-1.5">
        {parent && (
          <Fact icon={Workflow} wraps>
            From “{parent.title}”{parent.project !== row.project && `, in ${parentProject?.name ?? 'another project'}`}
          </Fact>
        )}
        {code && project && <Fact icon={ProjectIcon}>{project.name}</Fact>}
        {code && <Fact icon={row.where.kind === 'server' ? Server : row.where.kind === 'cloud' ? Cloud : Laptop}>{place}</Fact>}
        {branch && (
          <Fact icon={GitBranch} className="font-hint">
            {branch}
          </Fact>
        )}
        {row.agent && <Fact mark={<AgentMark of={row.agent} size={14} />}>{[agentOf(row), row.model && modelName(row.model)].filter(Boolean).join(' · ')}</Fact>}
      </div>
      {shown && <Pull pull={shown} others={told!} />}
      {!shown && urls.length > 0 && (
        <HoverCardSection>
          {urls.map((one) => (
            <Fact key={one} mark={<PullIcon state={facts?.[one]?.state ?? ''} size={14} />} className="font-hint">
              {/(\d+)\/?$/.exec(one)?.[1] ? `#${/(\d+)\/?$/.exec(one)![1]}` : one}
            </Fact>
          ))}
        </HoverCardSection>
      )}
      {kids.length > 0 && (
        <HoverCardSection>
          {kids.map((kid) => (
            <KidPulls key={kid.id} kid={kid} />
          ))}
        </HoverCardSection>
      )}
    </HoverCardFrame>
  )
}

/** What the agent left running past its turn: what it waits on first, then the commands that only run. */
function Background({ session, mark }: { session: SessionRow; mark: Mark }) {
  const background = session.background!
  const { waiting, running } = workOf(background, now(), (id) => knownSession(id)?.row.title)
  if (!background.waits && !running.lines.length) return null
  const behind = mark === 'background' || mark === 'backgroundUnread'
  const line = (one: WorkLine, i: number) => (
    <Fact key={i} icon={WORK_ICONS[one.kind]} meta={one.meta || undefined} className={one.kind === 'shell' ? 'font-hint' : undefined}>
      {one.text}
    </Fact>
  )
  return (
    <HoverCardSection>
      {background.waits && (
        <>
          {!behind && <Note>Also waiting on</Note>}
          {!waiting.lines.length && <Note>This server doesn&apos;t list its background work. Update it to see the list.</Note>}
          {waiting.lines.map(line)}
          {waiting.more > 0 && <Note>+{waiting.more} more</Note>}
        </>
      )}
      {running.lines.length > 0 && (
        <>
          <Note>Running in background</Note>
          {running.lines.map(line)}
          {running.more > 0 && <Note>+{running.more} more</Note>}
        </>
      )}
      <Note>Stop them in the session&apos;s Agents tab.</Note>
    </HoverCardSection>
  )
}

/** One that the engine told of, with the state of the newest read. */
const latest = (pull: PullRequestFacts, facts: PullFacts | undefined) => (facts?.[pull.url] && facts[pull.url]!.state !== pull.state ? { ...pull, state: facts[pull.url]!.state } : pull)

/** The pull request to show: where it stands, its reviews and checks, and the session's others. */
function Pull({ pull, others }: { pull: PullRequestFacts; others: PullRequestFacts[] }) {
  const summary = summaryOf(pull)
  const failed = !!summary.checks?.failed.length
  return (
    <HoverCardSection className="gap-2.5">
      <div className="flex items-center justify-between gap-2">
        <span className="flex min-w-0 items-center gap-1 font-medium text-foreground">
          {/* Red only for what is broken, else the colour of its state. */}
          <PullIcon state={pull.state} trouble={isOpen(pull.state) && (summary.headline === 'Changes requested' || failed)} size={14} />
          {summary.headline}
        </span>
        <span className="shrink-0 font-hint text-faint">{summary.reference}</span>
      </div>
      <p className="text-sm text-foreground">{summary.title}</p>
      {summary.reviews.length > 0 && (
        <HoverCardSection className="gap-3">
          {summary.reviews.slice(0, REVIEWS_SHOWN).map((review, i) => (
            <div key={i} className="flex items-start gap-2">
              <span aria-hidden className={cn('mt-1.5 size-1.5 shrink-0 rounded-full', review.tone === 'changes' ? 'bg-destructive' : review.tone === 'approved' ? 'bg-foreground' : 'bg-faint')} />
              <div className="flex min-w-0 flex-1 flex-col gap-1">
                <p>
                  <span className="font-medium text-foreground">{review.author}</span> {review.said}
                </p>
                {review.excerpt && <Excerpt text={review.excerpt} />}
              </div>
            </div>
          ))}
          {summary.reviews.length > REVIEWS_SHOWN && <Note>+{summary.reviews.length - REVIEWS_SHOWN} more reviews</Note>}
        </HoverCardSection>
      )}
      {(summary.checks || summary.notes.length > 0) && (
        <HoverCardSection className="gap-1">
          {summary.checks && (
            <Fact wraps mark={<Icon icon={failed ? CircleX : ListChecks} size={12} className={failed ? 'text-destructive' : 'text-icon'} />}>
              Checks: {summary.checks.line}
              {failed && <span className="block truncate text-faint">Failed: {summary.checks.failed.join(', ')}</span>}
            </Fact>
          )}
          {summary.notes.map((note) => (
            <Fact key={note} wraps mark={<Icon icon={note.startsWith('Conflicts') ? TriangleAlert : Clock} size={12} className="text-icon" />}>
              {note}
            </Fact>
          ))}
        </HoverCardSection>
      )}
      {others.length > 1 && (
        <HoverCardSection className="gap-1">
          <Note>{others.length} pull requests</Note>
          {others.map((one) => (
            <PullLine key={one.url} pull={one} current={one.url === pull.url} />
          ))}
        </HoverCardSection>
      )}
    </HoverCardSection>
  )
}

const PullLine = ({ pull, current }: { pull: Pick<PullRequestFacts, 'number' | 'title' | 'state'>; current?: boolean }) => (
  <Fact mark={<PullIcon state={pull.state} />} meta={`#${pull.number}`} className={current ? 'font-medium text-foreground' : undefined}>
    {pull.title || `Pull request #${pull.number}`}
  </Fact>
)

/** A subsession's pull requests, open ones first, under its title. */
function KidPulls({ kid }: { kid: SessionRow }) {
  const told = useWatched(kid.id)?.pullRequests
  const facts = usePullFacts((s) => s[kid.id])
  const pulls = urlsOf(kid).map((url) => {
    const one = told?.find((pull) => pull.url === url)
    return one ? latest(one, facts) : { url, number: Number(/(\d+)\/?$/.exec(url)?.[1] ?? 0), title: '', state: facts?.[url]?.state ?? '' }
  })
  const open = (one: { state: string }) => one.state !== 'merged' && one.state !== 'closed'
  return (
    <div className="flex min-w-0 flex-col gap-0.5">
      <p className="truncate text-faint">{kid.title}</p>
      {[...pulls.filter(open), ...pulls.filter((one) => !open(one))].map((one) => (
        <PullLine key={one.url} pull={one} />
      ))}
    </div>
  )
}

/** A review's words, with its `code` set apart, at most four lines. */
function Excerpt({ text }: { text: string }) {
  return (
    <p className="line-clamp-4 break-words">
      {text.split(/(`[^`]+`)/).map((part, i) =>
        part.startsWith('`') && part.endsWith('`') && part.length > 2 ? (
          <code key={i} className="rounded-xs bg-muted px-1 font-mono text-foreground">
            {part.slice(1, -1)}
          </code>
        ) : (
          part
        ),
      )}
    </p>
  )
}
