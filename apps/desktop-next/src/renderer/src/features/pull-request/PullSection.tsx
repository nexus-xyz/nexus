import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { ChevronRight, ExternalLink, RotateCw } from 'lucide-react'
import { navigate } from '@/models/navigation'
import { sendMessage, updateSession, useSessionRow } from '@/models/sessions'
import { call } from '@/services/platform'
import { cn } from '@/lib/cn'
import { Badge, Button, Icon, IconButton, Skeleton, Switch } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { type Note, reviewLine, toFix } from './gh'
import { readPull, trouble } from './read'
import { usePulls, useSource } from './source'
import { setWatch, useWatches } from '@/models/pullWatch'
import { covers, useCovers } from './follow'
import { took } from './watch'
import { badgeOf } from './tone'

/** The session's pull requests in the Agents tab: what is wrong, and telling the agent. */
export function PullSection({ session }: { session: string }) {
  const row = useSessionRow(session)
  return row && row.kind !== 'chat' ? <Pulls session={session} /> : null
}

function Pulls({ session }: { session: string }) {
  const pulls = usePulls(session)
  const source = useSource(session)
  const [picked, setPicked] = useState<number>()
  const one = pulls.find(({ number }) => number === picked) ?? pulls.find(({ state }) => state === 'open' || state === 'draft') ?? pulls.at(-1)
  // A machine that is too old for it still has a pull request to open on GitHub.
  if (!one || (!source && one.state)) return null
  return (
    <section aria-label="Pull request" className="scroll-y flex max-h-[60%] shrink-0 flex-col gap-2 border-b border-border px-6 py-3 text-sm">
      {pulls.length > 1 && (
        <div className="flex flex-wrap gap-1">
          {pulls.map(({ number }) => (
            <Button key={number} size="sm" variant={number === one.number ? undefined : 'ghost'} aria-pressed={number === one.number} onClick={() => setPicked(number)}>
              #{number}
            </Button>
          ))}
        </div>
      )}
      <Card key={one.number} session={session} number={String(one.number)} brief={one} />
    </section>
  )
}

function Card({ session, number, brief }: { session: string; number: string; brief: { title: string; url: string; state: string } }) {
  const row = useSessionRow(session)!
  const watch = useWatches((s) => s[session])
  const [all, setAll] = useState(false)
  const source = useSource(session)
  const covered = useCovers(session)
  const read = useQuery({
    enabled: !!source,
    queryKey: ['workbench', session, 'pull', number],
    queryFn: async () => {
      const pull = await readPull(session, number, brief.url)
      // A cloud session has no watch: nothing goes to its agent by itself. Where the engine tells the news, it sends them too.
      if (source === 'gh' && !covers(session)) took(session, row, pull)
      return pull
    },
    staleTime: 30_000,
    refetchInterval: watch?.off || covered || source !== 'gh' ? false : 120_000,
    retry: false,
  })
  const pull = read.data
  const state = pull?.state ?? brief.state
  const badge = state !== 'open' && badgeOf(state)
  const wrong = pull?.checks.filter((c) => c.state === 'failed' || c.state === 'running') ?? []
  const names = (state: string) => wrong.filter((c) => c.state === state).map((c) => c.name).join(', ')
  const fine = (pull?.checks.length ?? 0) - wrong.length
  const asked = pull?.reviews.filter((r) => r.did === 'requested changes') ?? []
  const fix = pull && toFix(pull)
  const watched = (pull?.state === 'open' || pull?.state === 'draft') && row.where.kind === 'local'
  const open = () => navigate('pull', { session, number })

  return (
    <>
      <div className="flex items-start gap-2">
        <p className="min-w-0 flex-1 font-medium">
          {[`#${number}`, pull?.title || brief.title].filter(Boolean).join(' · ')}
          {badge && <span className="ml-1"><Badge tone={badge[1]}>{badge[0]}</Badge></span>}
          {pull && <span className="ml-1 text-xs font-normal text-muted-foreground">into {pull.base}</span>}
        </p>
        {source && <IconButton size="sm" icon={RotateCw} label="Refresh" busy={read.isFetching} onClick={() => void read.refetch()} />}
      </div>
      {source && read.isPending && <Skeleton className="h-10" />}
      {source && read.error && <p className="text-xs text-muted-foreground">{source === 'core' ? trouble(read.error).detail : `Checks unavailable: ${trouble(read.error).title}`}</p>}
      {pull && (
        <dl className="grid grid-cols-[3.5rem_1fr] gap-x-2 gap-y-1 text-xs">
          <dt className="text-muted-foreground">Checks</dt>
          <dd className="min-w-0">
            <div className="flex flex-col items-start gap-0.5">
              {names('failed') && <span className="text-destructive">Failed: {names('failed')}</span>}
              {names('running') && <span className="text-info">Running: {names('running')}</span>}
              {fine > 0 ? (
                <button type="button" aria-expanded={all} onClick={() => setAll(!all)} className="focus-ring rounded-sm text-muted-foreground hover:text-foreground">
                  {fine} passed or skipped
                </button>
              ) : (
                !wrong.length && <span className="text-muted-foreground">No checks</span>
              )}
            </div>
            {all && pull.checks.filter((c) => !wrong.includes(c)).map((c) => <p key={c.name} className="truncate text-muted-foreground">{c.name}</p>)}
          </dd>
          <dt className="text-muted-foreground">Review</dt>
          <dd className="flex min-w-0 flex-col gap-1">
            {asked.length ? asked.map((review) => <Review key={`${review.author}${review.at}`} review={review} held={!!watch?.send && review.from !== 'member'} />) : <p>{reviewLine(pull)}</p>}
            {pull.conflicts && <p className="text-destructive">The branch has merge conflicts.</p>}
          </dd>
        </dl>
      )}
      {(fix || watched) && (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
          {fix && (
            <>
              <Button size="sm" onClick={() => sendMessage(session, fix)}>
                Send to agent
              </Button>
              {source === 'gh' && (
                <label className="flex items-center gap-2 text-xs text-muted-foreground">
                  <Switch label="Send automatically" checked={!!watch?.send} onCheckedChange={(send) => setWatch(session, { send })} />
                  Send automatically
                </label>
              )}
            </>
          )}
          {watched && (
            <label className="flex items-center gap-2 text-xs text-muted-foreground" title="Nexus notifies you and the agent when this pull request changes.">
              <Switch label="Watch this pull request" checked={!watch?.off} onCheckedChange={(on) => setWatch(session, { off: !on, seen: undefined })} />
              Watch
            </label>
          )}
        </div>
      )}
      {pull?.state === 'merged' && row.listing && !row.listing.settled && (
        <p className="flex items-center gap-2 text-xs text-muted-foreground">
          Merged.
          <Button size="sm" onClick={() => void updateSession(session, { settled: true })}>
            Mark session as done
          </Button>
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {source ? (
          <>
            <Button size="sm" variant="ghost" className="-ml-2.5" onClick={open}>
              Checks, comments and merge
              <Icon icon={ChevronRight} size={14} className="-mr-1 text-icon" />
            </Button>
            <IconButton size="sm" icon={ExternalLink} label="Open on GitHub" onClick={() => void call('app.openExternal', { url: brief.url })} />
          </>
        ) : (
          <Button size="sm" icon={ExternalLink} onClick={() => void call('app.openExternal', { url: brief.url })}>
            Open on GitHub
          </Button>
        )}
      </div>
    </>
  )
}

function Review({ review, held }: { review: Note; held: boolean }) {
  const [whole, setWhole] = useState(false)
  const long = review.body.length > 200 || review.body.split('\n').length > 4
  return (
    <div className="rounded-md bg-well px-2 py-1.5 text-xs">
      <p className="font-medium">{review.author} requested changes</p>
      {held && <p className="text-muted-foreground">Not sent automatically: {review.from === 'outside' ? "this person isn't a member of the repository" : "GitHub didn't say if this person is a member of the repository"}. Read it before you send it.</p>}
      {review.body && (
        <div className={cn(long && !whole && 'max-h-16 overflow-hidden')}>
          <Markdown text={review.body} />
        </div>
      )}
      {long && (
        <button type="button" onClick={() => setWhole(!whole)} className="focus-ring rounded-sm text-muted-foreground hover:text-foreground">
          {whole ? 'Show less' : 'Show the whole review'}
        </button>
      )}
    </div>
  )
}
