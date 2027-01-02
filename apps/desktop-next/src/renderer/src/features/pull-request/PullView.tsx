import { useEffect, useState } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { ArrowLeft, Check, CircleDashed, ExternalLink, MinusCircle, RotateCw, X } from 'lucide-react'
import { addToDraft } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { notify } from '@/models/notices'
import { OLDER, useIsOlder } from '@/models/older'
import { setMaximized } from '@/models/pane'
import { setWatch, useWatches } from '@/models/pullWatch'
import { useSessionRow } from '@/models/sessions'
import { sayError } from '@/models/workbench/server'
import { call } from '@/services/platform'
import { age } from '@/lib/format'
import { now } from '@/services/core'
import { cn } from '@/lib/cn'
import { Badge, Button, Dialog, EmptyState, Icon, IconButton, MenuCheckItem, Skeleton, SplitButton, Switch, Textarea, ViewBar } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { comment, merge, stopAutoMerge } from './act'
import type { MergeAction, Offer, Talk } from './details'
import { type Check as CheckRow, type MergeMethod, type Note, type Pull, toFix } from './gh'
import { readDetails, readPull, talkOf, trouble } from './read'
import { PULL_CALLS, usePulls, useSource } from './source'
import { Threads } from './Threads'
import { badgeOf } from './tone'

const METHODS: Record<MergeMethod, string> = { squash: 'Squash and merge', merge: 'Merge', rebase: 'Rebase and merge' }
/** What each one leaves on the branch. */
const RESULT: Record<MergeMethod, (base: string) => string> = {
  squash: (base) => `All its commits are combined into one commit on ${base}.`,
  merge: (base) => `All its commits are added to ${base}, with a merge commit.`,
  rebase: (base) => `All its commits are added to ${base} one by one, without a merge commit.`,
}

/** One pull request of a session: what it is, its checks and reviews, and merging it. */
export function PullView({ session, number }: { session: string; number: string }) {
  const known = useSessionRow(session) !== undefined
  const source = useSource(session)
  const able = known && !!source
  const older = useIsOlder(session, ...PULL_CALLS)
  const brief = usePulls(session).find((p) => String(p.number) === number)
  const read = useQuery({
    queryKey: ['workbench', session, 'pull', number],
    enabled: able,
    staleTime: 30_000,
    retry: false,
    queryFn: () => readPull(session, number, brief?.url),
  })
  const pull = read.data
  const more = useQuery({
    queryKey: ['workbench', session, 'pull', number, 'details'],
    enabled: able && !!pull && !pull.talk,
    staleTime: 30_000,
    retry: false,
    queryFn: () => readDetails(session, pull!.url),
  })
  const reload = () => Promise.all([read.refetch(), !!pull && !pull.talk && more.refetch()])
  const title = pull?.title || brief?.title
  const url = pull?.url ?? brief?.url
  const badge = badgeOf(pull?.state ?? brief?.state ?? '')
  const back = () => navigate('session', { session })
  const github = () => url && void call('app.openExternal', { url })

  // A pane over the whole page would hide what was just opened.
  useEffect(() => setMaximized(session, false), [session, number])

  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !e.defaultPrevented && !document.querySelector('[role="dialog"],[role="menu"]')) back()
    }
    window.addEventListener('keydown', press)
    return () => window.removeEventListener('keydown', press)
  })

  const wrong = read.error ? trouble(read.error) : undefined
  return (
    <>
      <ViewBar border className="@container">
        <IconButton icon={ArrowLeft} label="Back" className="@md:hidden" onClick={back} />
        <Button size="sm" variant="ghost" icon={ArrowLeft} onClick={back} className="@max-md:hidden">
          Back
        </Button>
        <h1 className="min-w-0 flex-1 truncate text-sm font-medium" title={`#${number}${title ? ` · ${title}` : ''}`}>
          #{number} {title && <span className="max-sm:hidden">· {title}</span>}
        </h1>
        {badge && <Badge tone={badge[1]}>{badge[0]}</Badge>}
        <IconButton icon={RotateCw} label="Refresh" disabled={!able} onClick={() => void reload()} busy={read.isFetching || more.isFetching} />
        {url && (
          <>
            <IconButton icon={ExternalLink} label="Open on GitHub" className="@md:hidden" onClick={github} />
            <Button size="sm" icon={ExternalLink} onClick={github} className="@max-md:hidden">
              Open on GitHub
            </Button>
          </>
        )}
      </ViewBar>
      <div className="scroll-y min-h-0 flex-1">
        <div className="mx-auto flex max-w-lane flex-col gap-3 px-6 py-4">
          {title && <p className="text-sm font-medium wrap-anywhere sm:hidden">{title}</p>}
          {!known ? (
            <EmptyState title="This session isn't available" />
          ) : older ? (
            <EmptyState title={OLDER} description={url ? 'Open the pull request on GitHub.' : undefined} />
          ) : !able ? (
            <EmptyState title="Can't show checks and reviews" description="Update Nexus on the computer that runs this session, or open the pull request on GitHub." />
          ) : wrong ? (
            <EmptyState icon={X} title={wrong.title} description={wrong.detail.slice(0, 600)} action={<Button onClick={() => void read.refetch()}>Try again</Button>} />
          ) : !pull ? (
            <div aria-busy aria-label="Loading the pull request…" className="flex flex-col gap-3">
              <p className="text-sm text-muted-foreground">Loading the pull request…</p>
              {[80, 60, 70, 40].map((w) => (
                <Skeleton key={w} width={`${w}%`} />
              ))}
            </div>
          ) : (
            <Body session={session} number={number} pull={pull} talk={talkOf(pull, more.data)} failure={more.error ? trouble(more.error).detail.slice(0, 300) : undefined} comments={source === 'core'} gh={source === 'gh'} reload={reload} />
          )}
        </div>
      </div>
    </>
  )
}

const Card = ({ title, children, action }: { title: string; children: React.ReactNode; action?: React.ReactNode }) => (
  <section aria-label={title} className="flex flex-col gap-2 rounded-md bg-card p-4 ring-1 ring-ring-panel">
    <div className="flex items-center gap-2">
      <h2 className="flex-1 text-sm font-semibold">{title}</h2>
      {action}
    </div>
    {children}
  </section>
)

type Body = { session: string; number: string; pull: Pull; talk?: Talk; failure?: string; /** The person can comment here. */ comments: boolean; /** Read through `gh` on this computer: the app watches it. */ gh: boolean; reload(): Promise<unknown> }

function Body({ session, number, pull, talk, failure, comments, gh, reload }: Body) {
  const fix = toFix(pull)
  const passed = pull.checks.filter((c) => c.state === 'passed' || c.state === 'skipped').length
  const unresolved = talk?.threads.filter((t) => !t.resolved).length
  const unread = failure ? (
    <div className="flex items-center gap-2 text-sm text-muted-foreground">
      <span className="selectable min-w-0 flex-1">{failure}</span>
      <Button size="sm" onClick={() => void reload()}>
        Try again
      </Button>
    </div>
  ) : (
    <Skeleton width="60%" />
  )
  return (
    <>
      <p className="text-xs text-muted-foreground">
        {pull.head} into {pull.base}
      </p>
      {pull.body && (
        <Card title="Description">
          <div className="selectable">
            <Markdown text={pull.body} />
          </div>
        </Card>
      )}
      <Card
        title="Merge"
        action={
          fix && (
            <Button
              size="sm"
              onClick={() => {
                addToDraft(session, fix)
                navigate('session', { session })
              }}
            >
              Draft message to agent
            </Button>
          )
        }
      >
        {pull.state === 'merged' ? (
          <p className="text-sm text-muted-foreground">Merged.</p>
        ) : pull.state === 'closed' ? (
          <p className="text-sm text-muted-foreground">Closed without merging.</p>
        ) : talk ? (
          <Merge session={session} number={number} pull={pull} offer={talk.offer} reload={reload} />
        ) : (
          unread
        )}
      </Card>
      <Watch session={session} pull={pull} gh={gh} />
      <Card title={pull.checks.length ? `Checks: ${passed} of ${pull.checks.length} passed` : 'Checks'}>
        {pull.checks.length === 0 ? (
          <p className="text-sm text-muted-foreground">No checks reported.</p>
        ) : (
          <ul>
            {pull.checks.map((check, i) => (
              <CheckLine key={i} check={check} required={talk?.required.includes(check.name)} />
            ))}
          </ul>
        )}
      </Card>
      <Notes title="Reviews" notes={pull.reviews} empty="No reviews yet." />
      <Card title={talk?.threads.length ? `Review comments: ${unresolved} open of ${talk.threads.length}` : 'Review comments'}>
        {!talk ? unread : talk.threads.length === 0 ? <p className="text-sm text-muted-foreground">No review comments.</p> : <Threads session={session} url={pull.url} threads={talk.threads} reload={reload} />}
      </Card>
      <Notes title="Comments" notes={pull.comments} empty="No comments.">
        {comments && <NewComment session={session} url={pull.url} reload={reload} />}
      </Notes>
    </>
  )
}

/** Whether the app watches the pull request, and whether what goes wrong goes to the agent by itself. A cloud session has no watch. */
function Watch({ session, pull, gh }: { session: string; pull: Pull; gh: boolean }) {
  const row = useSessionRow(session)
  const watch = useWatches((s) => s[session])
  const watched = (pull.state === 'open' || pull.state === 'draft') && row?.where.kind === 'local'
  if (!gh && !watched) return null
  return (
    <Card title="Watch">
      <div className="flex flex-col gap-2 text-sm">
        {watched && (
          <label className="flex items-center gap-2" title="Nexus notifies you and the agent when this pull request changes.">
            <Switch label="Watch this pull request" checked={!watch?.off} onCheckedChange={(on) => setWatch(session, { off: !on, seen: undefined })} />
            Watch this pull request
          </label>
        )}
        {gh && (
          <label className="flex items-center gap-2">
            <Switch label="Send automatically" checked={!!watch?.send} onCheckedChange={(send) => setWatch(session, { send })} />
            Send what needs fixing to the agent automatically
          </label>
        )}
      </div>
    </Card>
  )
}

const PRESS: Record<Exclude<MergeAction, 'merge'>, string> = { auto: 'when checks pass', queue: 'Add to merge queue' }

/** The person's own words on the whole pull request. */
function NewComment({ session, url, reload }: { session: string; url: string; reload(): Promise<unknown> }) {
  const [body, setBody] = useState('')
  const send = useMutation({
    mutationFn: async () => {
      await comment(session, url, body.trim())
      setBody('')
      await reload()
    },
    // One with no clear end may be there: the page says so.
    onError: () => void reload(),
  })
  return (
    <div className="flex flex-col gap-2">
      <Textarea aria-label="Comment" placeholder="Comment on GitHub…" rows={2} maxLength={4000} value={body} onChange={(e) => setBody(e.target.value)} />
      {send.error && (
        <p role="alert" className="selectable text-xs whitespace-pre-wrap text-destructive">
          {sayError(send.error)}
        </p>
      )}
      <Button size="sm" className="self-end" loading={send.isPending} disabled={!body.trim()} onClick={() => send.mutate()}>
        Comment
      </Button>
    </div>
  )
}

function Merge({ session, number, pull, offer, reload }: { session: string; number: string; pull: Pull; offer: Offer; reload(): Promise<unknown> }) {
  const [picked, setPicked] = useState<MergeMethod>()
  const [asking, setAsking] = useState(false)
  const method = picked && offer.methods.includes(picked) ? picked : (offer.method ?? 'squash')
  const { action, blocked } = offer
  const run = useMutation({
    mutationFn: async (what: MergeAction | 'off') => {
      await (what === 'off' ? stopAutoMerge(session, pull) : merge(session, pull, offer, what, method))
      if (what === 'merge') notify(`Merged #${number}`, { tone: 'success' })
      await reload()
    },
    // A refusal is often about what is new there. The next press is about what the person sees then.
    onError: () => void reload(),
    onSettled: () => setAsking(false),
  })
  const label = action === 'auto' ? `${METHODS[method]} ${PRESS.auto}` : action === 'queue' ? PRESS.queue : METHODS[method]
  const note = offer.queued
    ? `In the merge queue${offer.position ? `, at position ${offer.position}` : ''}.`
    : offer.automatic
      ? `Auto-merge is on (${METHODS[offer.automatic.method].toLowerCase()}, by ${offer.automatic.by}). It merges when the required checks pass.`
      : blocked.length
        ? `Can't merge yet. ${blocked.join(' ')}`
        : action === 'auto'
          ? 'Required checks have not passed yet.'
          : 'Ready to merge.'
  return (
    <>
      <p className="text-sm text-muted-foreground">{note}</p>
      {!offer.queued && (
        <div className="flex flex-wrap items-center gap-2">
          {offer.automatic ? (
            <Button size="sm" loading={run.isPending} onClick={() => run.mutate('off')}>
              Turn off auto-merge
            </Button>
          ) : (
            <SplitButton
              size="sm"
              variant="primary"
              disabled={!action}
              onClick={() => setAsking(true)}
              more="Other ways to merge"
              side="bottom"
              align="start"
              menu={
                action !== 'queue' &&
                offer.methods.length > 1 &&
                offer.methods.map((m) => (
                  <MenuCheckItem key={m} checked={m === method} detail={RESULT[m](pull.base)} onSelect={() => setPicked(m)}>
                    {METHODS[m]}
                  </MenuCheckItem>
                ))
              }
            >
              {label}…
            </SplitButton>
          )}
        </div>
      )}
      {run.error && (
        <p role="alert" className="selectable text-sm whitespace-pre-wrap text-destructive">
          {sayError(run.error)}
        </p>
      )}
      {asking && action && (
        <Dialog
          open
          onOpenChange={(next) => !next && setAsking(false)}
          title={action === 'queue' ? `Add #${number} to the merge queue?` : action === 'auto' ? `Merge #${number} into ${pull.base} when its checks pass?` : `Merge #${number} into ${pull.base} now?`}
          description={action === 'queue' ? `The queue merges it into ${pull.base} when its checks pass.` : `${RESULT[method](pull.base)} ${action === 'auto' ? 'A new push turns this off.' : "This can't be undone here."}`}
          footer={
            <>
              <Button onClick={() => setAsking(false)}>Cancel</Button>
              <Button variant="primary" loading={run.isPending} onClick={() => run.mutate(action)}>
                {label}
              </Button>
            </>
          }
        />
      )}
    </>
  )
}

const MARKS = { passed: [Check, 'text-success'], failed: [X, 'text-destructive'], running: [CircleDashed, 'text-waiting'], skipped: [MinusCircle, 'text-faint'] } as const

function CheckLine({ check: { name, state, url }, required }: { check: CheckRow; required?: boolean }) {
  const [mark, tone] = MARKS[state]
  return (
    <li className="flex h-7 items-center gap-2 text-sm">
      <Icon icon={mark} size={14} className={cn(tone)} />
      <span className="min-w-0 flex-1 truncate">{name}</span>
      {required && <Badge>Required</Badge>}
      <span className="text-xs text-faint">{state}</span>
      {url && <IconButton size="sm" icon={ExternalLink} label={`Open the log of ${name}`} onClick={() => void call('app.openExternal', { url })} />}
    </li>
  )
}

function Notes({ title, notes, empty, children }: { title: string; notes: Note[]; empty: string; children?: React.ReactNode }) {
  return (
    <Card title={title}>
      {notes.length === 0 ? (
        <p className="text-sm text-muted-foreground">{empty}</p>
      ) : (
        notes.map((note, i) => (
          <article key={i} className={cn('flex flex-col gap-1 border-t border-border pt-2 first:border-0 first:pt-0', note.did === 'requested changes' && 'border-l-2 border-l-destructive pl-3')}>
            <p className="text-xs text-muted-foreground">
              <span className="font-medium text-foreground">{note.author}</span> {note.did}
              {note.at && <> · {age(Date.parse(note.at), now())}</>}
            </p>
            {note.body && (
              <div className="selectable">
                <Markdown text={note.body} />
              </div>
            )}
          </article>
        ))
      )}
      {children}
    </Card>
  )
}
