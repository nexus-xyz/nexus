import { useQueryClient } from '@tanstack/react-query'
import { MousePointerClick, X } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { confirm, useSave } from '@/features/settings'
import { cn } from '@/lib/cn'
import { age } from '@/lib/format'
import { OLDER, useIsOlder } from '@/models/older'
import { setCommenting } from '@/models/workbench/follow'
import { now } from '@/services/core'
import { keyCaps } from '@/models/keys'
import { call, platform } from '@/services/platform'
import { Button, Checkbox, EmptyState, IconButton, Skeleton, Textarea } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { type Anchor, MAX_COMMENT, type PageComment } from '@shared/rest/pages'
import type { useThreads } from './api'
import { Reads } from './Listen'
import { useAsked } from './asked'
import { askNexus, isLeft, setSendsToNexus, useAnswers, useSendsToNexus } from './nexus'
import { POINTED } from './spots'
import { refusal, type Thread } from './threads'

/** What the comments are on, as the person sees it. */
export interface Commented {
  id: string
  title: string
  /** The version on screen. */
  version: number
  /** The session that made the page: Nexus answers there. */
  session?: string
}
interface Place {
  spot?: Anchor
  onSpot(spot: Anchor | undefined): void
  active?: string
  onActive(thread: string | undefined): void
}

/** The comments on a page, as threads, and the box for a new one: about the spot the person marked, or the whole page. */
export function Comments({ page, comments, place, pointing, onPointing, close, className }: { page: Commented; comments: ReturnType<typeof useThreads>; place: Place; pointing: boolean; onPointing(on: boolean): void; close(): void; className?: string }) {
  const { id, session, version } = page
  const { threads, owner, pending, error, again } = comments
  const [resolved, setResolved] = useState(false)
  // A pin that the person pressed opens its thread, also a resolved one.
  const shown = threads.filter(({ root }) => resolved || !root.resolved || root.id === place.active)
  // While a comment is being written, following the agent does not take the page away.
  const { spot } = place
  useEffect(() => {
    if (!session) return
    setCommenting(session, !!spot)
    return () => void setCommenting(session, false)
  }, [session, spot])
  /** Only the owner may ask Nexus to change a page. */
  const nexus = session && owner ? session : undefined
  const ask = (comment: string, thread: string, text: string, anchor?: Anchor, made = version) => nexus && void askNexus(nexus, { id, title: page.title, version: made }, { id: comment, thread, text, anchor })
  return (
    <aside aria-label="Comments" className={cn('flex min-h-0 shrink-0 flex-col border-border', className)}>
      {session && <Reads session={session} page={id} />}
      <div className="flex h-10 shrink-0 items-center gap-1 pr-2 pl-3 text-sm font-medium text-foreground">
        <span className="flex-1">Comments</span>
        {threads.some(({ root }) => root.resolved) && (
          <Button size="sm" variant="ghost" aria-pressed={resolved} onClick={() => setResolved(!resolved)}>
            {resolved ? 'Hide resolved' : 'Show resolved'}
          </Button>
        )}
        {platform().has.pointing && <IconButton size="sm" icon={MousePointerClick} label={pointing ? 'Stop picking parts of the page' : 'Pick a part of the page to comment on'} shortcut={keyCaps('Alt+C')} active={pointing} onClick={() => onPointing(!pointing)} />}
        <IconButton size="sm" icon={X} label="Close the comments" onClick={close} />
      </div>
      <div className="scroll-y min-h-0 flex-1 scroll-py-px px-3 py-px">
        {pending ? (
          <div role="status" aria-label="Loading the comments" className="flex flex-col gap-3 py-2">
            <Skeleton width="40%" />
            <Skeleton width="85%" />
            <Skeleton width="60%" />
          </div>
        ) : error ? (
          <EmptyState title="Couldn't load the comments" description={refusal(error)} action={<Button size="sm" onClick={again}>Try again</Button>} />
        ) : shown.length === 0 ? (
          <p className="text-sm text-muted-foreground">{threads.length ? 'No open comments.' : 'No comments yet.'}</p>
        ) : (
          shown.map((thread) => <ThreadCard key={thread.root.id} page={page} thread={thread} owner={owner} place={place} ask={nexus ? ask : undefined} />)
        )}
      </div>
      <Write
        // A spot of its own is a comment of its own, with the words that are there already.
        key={id}
        label={spot?.quote ? 'Comment on the selected text' : spot?.pin ? 'Comment on this spot' : 'Comment on this page'}
        spot={spot}
        onDrop={() => place.onSpot(undefined)}
        toNexus={!!nexus}
        send={async (body, asks) => {
          const { id: made } = await call('pages.comment', { id, body, version, anchor: spot })
          place.onSpot(undefined)
          place.onActive(made)
          if (asks) ask(made, made, body, spot)
        }}
      />
    </aside>
  )
}

/** Where in the page: the passage, or the board and the part of it. */
const Spot = ({ anchor, n }: { anchor: Anchor; n?: number }) => (
  <span className="flex min-w-0 flex-1 items-start gap-1.5 text-xs text-muted-foreground">
    {n !== undefined && <span className="flex size-4 shrink-0 items-center justify-center rounded-full bg-primary text-xs text-primary-foreground tabular-nums">{n}</span>}
    {anchor.pin ? <span className="min-w-0 truncate">{[anchor.pin.board !== POINTED && anchor.pin.board, anchor.pin.layer].filter(Boolean).join(' › ')}</span> : <span className="line-clamp-2 min-w-0 border-l-2 border-border pl-2 text-left break-words">{anchor.quote}</span>}
  </span>
)

function ThreadCard({ page, thread, owner, place, ask }: { page: Commented; thread: Thread; owner: boolean; place: Place; ask?(comment: string, thread: string, text: string, anchor: Anchor | undefined, version: number): void }) {
  const { root, replies, n } = thread
  const { id } = page
  const save = useSave(['library', 'comments', id])
  const [replying, setReplying] = useState(false)
  const may = owner || root.mine
  const active = place.active === root.id
  const card = useRef<HTMLElement>(null)
  useEffect(() => {
    // A block: scrollIntoView answers a promise in new Chrome, which React would take for a cleanup.
    if (active) card.current?.scrollIntoView({ block: 'nearest' })
  }, [active])
  const anchor: Anchor | undefined = root.pin ? { pin: root.pin } : root.quote ? { quote: root.quote } : undefined
  return (
    <article ref={card} aria-current={active || undefined} className={cn('mb-3 rounded-md bg-card p-3 ring-1', active ? 'ring-ring-field' : 'ring-ring-panel')}>
      {(anchor || root.resolved) && (
        <div className="mb-2 flex items-start gap-2">
          {anchor && (root.pin && !root.resolved ? (
            <button type="button" className="focus-ring flex min-w-0 flex-1 rounded-sm" title="Show it on the page" onClick={() => place.onActive(root.id)}>
              <Spot anchor={anchor} n={n} />
            </button>
          ) : (
            <Spot anchor={anchor} n={n} />
          ))}
          {root.resolved && <span className="ml-auto shrink-0 text-xs text-faint">Resolved</span>}
        </div>
      )}
      {[root, ...replies].map((comment) => (
        <div key={comment.id} className="mb-2">
          <Said comment={comment} version={comment === root && comment.version && comment.version !== page.version ? comment.version : undefined} />
          <Answered comment={comment.id} />
        </div>
      ))}
      <div className="-ml-2 flex flex-wrap items-center gap-1">
        <Button size="sm" variant="ghost" onClick={() => setReplying(!replying)}>
          Reply
        </Button>
        {may && (
          <>
            <Button size="sm" variant="ghost" loading={save.busy} onClick={() => void save.save(() => call('pages.resolve', { id, comment: root.id, resolved: !root.resolved }).catch(inWords))}>
              {root.resolved ? 'Reopen' : 'Resolve'}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => confirm({ title: 'Delete this thread?', body: 'The comment and its replies are deleted.', action: 'Delete thread', danger: true, run: () => call('pages.deleteComment', { id, comment: root.id }).catch(inWords) })}>
              Delete
            </Button>
          </>
        )}
      </div>
      {save.error && save.status}
      {replying && (
        <Write
          label="Reply"
          focus
          // A resolved thread is over: nothing in it goes to Nexus.
          toNexus={!!ask && !root.resolved}
          send={async (body, asks) => {
            const { id: made } = await call('pages.comment', { id, body, threadId: root.id })
            setReplying(false)
            if (asks) ask?.(made, root.id, body, anchor, root.version)
          }}
        />
      )}
    </article>
  )
}

const inWords = (error: unknown): never => {
  throw new Error(refusal(error))
}

function Said({ comment, version }: { comment: PageComment; version?: number }) {
  return (
    <>
      <div className="text-xs text-faint">
        {[comment.mine ? 'You' : comment.author, comment.at && age(Date.parse(comment.at), now()), version && `on v${version}`].filter(Boolean).join(' · ')}
      </div>
      <p className="selectable text-sm break-words whitespace-pre-wrap text-foreground">{comment.body}</p>
    </>
  )
}

/** What Nexus said to a comment, read from the thread's side chat. */
function Answered({ comment }: { comment: string }) {
  const one = useAsked((all) => all[comment])
  const answer = useAnswers((all) => all[comment])
  const older = useIsOlder(one?.session ?? '', 'startFromSession')
  if (!one) return null
  const failed = answer?.state === 'failed' ? answer.why : !answer && isLeft(one) ? (older ? OLDER : "The side chat didn't start.") : undefined
  return (
    <div className="mt-2 border-l-2 border-border pl-2.5">
      <div className="text-xs text-faint">Nexus</div>
      {failed ? (
        <p className="text-sm break-words text-muted-foreground">I couldn't answer. {failed}</p>
      ) : answer?.state === 'answered' ? (
        <div className="[&_.prose]:text-sm!">
          <Markdown text={answer.text} />
        </div>
      ) : (
        <p role="status" className="text-sm text-muted-foreground">
          Working…
        </p>
      )}
      {one.change && <p className="mt-1 text-xs text-faint">Sent to the session to make this change.</p>}
    </div>
  )
}

/** Enter sends, Shift+Enter is a new line. The words stay if Gateway refuses them. */
function Write({ label, send, spot, onDrop, toNexus, focus }: { label: string; send(body: string, asks: boolean): Promise<unknown>; spot?: Anchor; onDrop?(): void; toNexus: boolean; focus?: boolean }) {
  const [text, setText] = useState('')
  const [state, setState] = useState<{ busy?: boolean; error?: string }>({})
  const client = useQueryClient()
  const box = useRef<HTMLTextAreaElement>(null)
  const sends = useSendsToNexus()
  // Marking a spot is the start of a comment.
  useEffect(() => {
    if (spot || focus) box.current?.focus()
  }, [spot, focus])
  const go = async () => {
    if (!text.trim() || state.busy) return
    setState({ busy: true })
    try {
      await send(text.trim(), toNexus && sends)
      setText('')
      setState({})
    } catch (error) {
      setState({ error: refusal(error) })
    }
    void client.invalidateQueries({ queryKey: ['library', 'comments'] })
  }
  return (
    <div className="flex shrink-0 flex-col gap-1.5 p-2">
      {spot && (
        <div className="flex items-start gap-1 px-1">
          <Spot anchor={spot} />
          <IconButton size="sm" icon={X} label="Comment on the whole page instead" onClick={onDrop} />
        </div>
      )}
      <Textarea
        ref={box}
        aria-label={label}
        placeholder={label}
        rows={2}
        maxLength={MAX_COMMENT}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Escape' && spot && onDrop) {
            e.preventDefault()
            return onDrop()
          }
          if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault()
            void go()
          }
        }}
      />
      <div className="flex min-h-7 items-center gap-2 px-1">
        {toNexus && (
          <label className="flex flex-1 items-center gap-2 text-xs text-muted-foreground" title="Nexus answers in this thread, and changes the page in this session when you ask for it.">
            <Checkbox checked={sends} onCheckedChange={setSendsToNexus} label="Send to Nexus" />
            Send to Nexus
          </label>
        )}
        <Button size="sm" className="ml-auto" loading={state.busy} disabled={!text.trim()} onClick={() => void go()}>
          {label === 'Reply' ? 'Reply' : 'Comment'}
        </Button>
      </div>
      {state.error && (
        <p role="alert" className="px-1 text-xs text-destructive">
          Not sent. {state.error}
        </p>
      )}
    </div>
  )
}
