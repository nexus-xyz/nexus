import { AlarmClock, ArrowLeft, ArrowUp, Check, ChevronLeft, ChevronRight, CircleAlert, CircleCheck, GitPullRequest } from 'lucide-react'
import { type KeyboardEvent, useRef, useState } from 'react'
import { factsOf, TONE, usePulls, useTold } from '@/features/pull-request'
import { PageView, usePage, useThreads, Waiting } from '@/features/library'
import { DiffLines, type Outcome, source, useOutcome } from '@/features/session'
import { useWeb } from '@/features/settings'
import { cn } from '@/lib/cn'
import { agentOf } from '@/lib/format'
import { keepDraft, readDraft, takeSent } from '@/models/drafts'
import { navigate } from '@/models/navigation'
import { useProject } from '@/models/sessions'
import { AgentMark, Button, Icon, IconButton, Segmented, Skeleton, Spinner, TextBox, ViewBar } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { done, open, press, tell } from './act'
import type { Card } from './cards'
import { LaterMenu } from './LaterMenu'
import { ResultError, useWord } from './Ready'

type Side = 'page' | 'picture' | 'changes'
const SIDES: Record<Side, string> = { page: 'Preview', picture: 'Picture', changes: 'Changes' }
const sidesOf = ({ pages, picture, edits }: Outcome): Side[] => [...(pages.length ? (['page'] as const) : []), ...(picture ? (['picture'] as const) : []), ...(edits.length ? (['changes'] as const) : [])]

/** One piece of finished work, to look at and send on. What comes next is the next card, so a morning's work goes by without the list. */
export function Review({ card, cards }: { card: Card; cards: readonly Card[] }) {
  const { data: outcome, isPending, isError, refetch } = useOutcome(card.session, card.at)
  const unread = isError && !outcome
  const [picked, setPicked] = useState<Side>()
  const word = useWord(card, outcome)
  const at = cards.findIndex(({ session }) => session === card.session)
  const go = (to: Card | undefined) => navigate('inbox', to ? { open: to.session } : {})
  const next = cards[at + 1] ?? (at > 0 ? cards[0] : undefined)
  const sides = outcome ? sidesOf(outcome) : []
  const side = picked && sides.includes(picked) ? picked : sides[0]
  const title = card.row.title || 'Untitled session'
  return (
    <>
      <ViewBar border>
        <IconButton icon={ArrowLeft} label="Back to the Inbox" className="no-drag -ml-1.5" onClick={() => go(undefined)} />
        <h1 className="min-w-0 flex-1 truncate text-sm font-medium text-foreground max-sm:hidden">{title}</h1>
        <div className="no-drag ml-auto flex items-center gap-2 max-sm:gap-1">
          {sides.length > 1 && <Segmented<Side> size="sm" label="What to look at" value={side!} onValueChange={setPicked} options={sides.map((value) => ({ value, label: SIDES[value] }))} />}
          <Button size="sm" variant="ghost" aria-label="Open session" onClick={() => open(card)}>
            <span>Open<span className="max-sm:hidden"> session</span></span>
          </Button>
          {cards.length > 1 && (
            <span className="flex items-center text-sm text-faint tabular-nums">
              <IconButton icon={ChevronLeft} label="Previous" disabled={at <= 0} onClick={() => go(cards[at - 1])} />
              <span className="px-1 whitespace-nowrap max-sm:hidden">
                {at + 1} of {cards.length}
              </span>
              <IconButton icon={ChevronRight} label="Next" disabled={at >= cards.length - 1} onClick={() => go(cards[at + 1])} />
            </span>
          )}
        </div>
      </ViewBar>
      <div className="@container min-h-0 flex-1">
        <div key={card.session} className="animate-fade flex h-full flex-col @3xl:flex-row">
          {(side || isPending) && (
            <div className="flex min-h-0 min-w-0 flex-1 flex-col bg-well">
              {isPending ? <Waiting /> : side === 'page' ? <Page outcome={outcome!} session={card.session} /> : side === 'picture' ? <img src={source(outcome!.picture!)} alt={`A picture from “${title}”`} className="m-auto max-h-full max-w-full object-contain p-8" /> : <Changes outcome={outcome!} />}
            </div>
          )}
          <aside className={cn('flex min-h-0 flex-col', side || isPending ? 'max-h-[60%] shrink-0 border-t border-border @3xl:max-h-none @3xl:w-88 @3xl:border-t-0 @3xl:border-l' : 'mx-auto w-full max-w-180 flex-1')}>
            <div className="scroll-y min-h-0 flex-1 px-6 pt-6 pb-4">
              <h1 className="mb-2 text-sm font-medium wrap-anywhere text-foreground sm:hidden">{title}</h1>
              <Who card={card} />
              {isPending ? (
                <div className="mt-4 flex flex-col gap-2.5">
                  <Skeleton />
                  <Skeleton width="80%" />
                </div>
              ) : unread ? (
                <div className="mt-3"><ResultError retry={() => void refetch()} /></div>
              ) : (
                <div className="selectable mt-3">
                  <Markdown text={outcome?.answer || 'The agent finished without a message.'} />
                </div>
              )}
              {outcome && <Facts session={card.session} outcome={outcome} />}
            </div>
            <div data-bottom-bar className="flex shrink-0 flex-col gap-3 px-6 pt-2 pb-6">
              <Change key={card.session} card={card} onSent={() => go(next)} />
              <div className="flex gap-2">
                {!unread && (
                  <Button
                    variant="primary"
                    className="flex-1"
                    disabled={isPending}
                    onClick={() => {
                      if (word) void press(card, word)
                      else done(card)
                      go(next)
                    }}
                  >
                    {word?.label ?? 'Done'}
                  </Button>
                )}
                <LaterMenu card={card} onPut={() => go(next)}>
                  <Button icon={AlarmClock}>Later</Button>
                </LaterMenu>
                {word && (
                  <Button icon={Check} onClick={() => (done(card), go(next))}>
                    Done
                  </Button>
                )}
              </div>
            </div>
          </aside>
        </div>
      </div>
    </>
  )
}

function Who({ card: { row } }: { card: Card }) {
  const project = useProject(row.project)?.name
  return (
    <p className="flex items-center gap-2 text-sm text-muted-foreground">
      <AgentMark of={row.agent} size={15} />
      <span className="truncate">
        {agentOf(row)}
        {project && ` in ${project}`}
      </span>
    </p>
  )
}

/** The page itself, not a picture of it. */
function Page({ outcome, session }: { outcome: Outcome; session: string }) {
  const { id, title } = outcome.pages.at(-1)!
  const page = usePage(id)
  const comments = useThreads(id)
  const [asides, setAsides] = useState(false)
  if (page.isPending) return <Waiting />
  const latest = page.data?.version ?? 0
  return <PageView at={{ kind: 'page', id, title: page.data?.title || title || 'Nexus page', version: latest, latest }} page={id} comments={comments} session={session} open={asides} onOpen={setAsides} pointing={false} onPointing={() => {}} />
}

function Changes({ outcome: { edits } }: { outcome: Outcome }) {
  return (
    <div className="scroll-y flex min-h-0 flex-1 flex-col gap-4 p-6">
      {edits.map(({ path, input }, at) => (
        <section key={at} aria-label={path} className="shrink-0 overflow-hidden rounded-md bg-card shadow-panel">
          <h2 className="truncate border-b border-border px-4 py-2 text-left text-sm text-secondary" dir="rtl">
            <bdi>{path}</bdi>
          </h2>
          <div className="selectable scroll-x font-mono text-xs leading-5">
            <div className="w-max min-w-full py-1.5">
              <DiffLines input={input} />
            </div>
          </div>
        </section>
      ))}
    </div>
  )
}

const ROW = 'flex min-w-0 items-center gap-2 text-sm text-secondary'
function Facts({ session, outcome: { files } }: { session: string; outcome: Outcome }) {
  const pulls = usePulls(session)
  const told = useTold(session)
  const web = useWeb()
  const pull = pulls.at(-1)
  const facts = told?.find(({ url }) => url === pull?.url)
  const checks = facts ? factsOf(facts).checks.filter(({ state }) => state !== 'skipped') : []
  const [bad, busy] = [checks.filter(({ state }) => state === 'failed').length, checks.filter(({ state }) => state === 'running').length]
  const [added, removed] = [files.reduce((sum, one) => sum + one.added, 0), files.reduce((sum, one) => sum + one.removed, 0)]
  return (
    <div className="mt-5 flex flex-col gap-2.5 empty:hidden">
      {pull && (
        <button type="button" onClick={() => web.openUrl(pull.url)} className={cn(ROW, 'focus-ring self-start rounded-xs hover:text-foreground')}>
          <Icon icon={GitPullRequest} size={15} className={TONE[pull.state]} />
          Pull request #{pull.number}
        </button>
      )}
      {checks.length > 0 && (
        <span className={ROW}>
          {busy && !bad ? <Spinner size={15} /> : <Icon icon={bad ? CircleAlert : CircleCheck} size={15} className={bad ? 'text-destructive' : 'text-success'} />}
          {bad ? `${bad} of ${checks.length} checks failed` : busy ? `${checks.length - busy} of ${checks.length} checks passed` : checks.length === 1 ? 'The check passed' : `All ${checks.length} checks passed`}
        </span>
      )}
      {files.length > 0 && (
        <span className={cn(ROW, 'tabular-nums')}>
          {files.length === 1 ? '1 file' : `${files.length} files`} <span className="text-success">+{added}</span> <span className="text-destructive">−{removed}</span>
        </span>
      )}
    </div>
  )
}

/** The message box of the session, in short: what is typed here is there too. */
function Change({ card, onSent }: { card: Card; onSent(): void }) {
  const { session } = card
  const [text, setText] = useState(() => readDraft(session))
  const box = useRef<HTMLTextAreaElement>(null)
  const send = () => {
    const words = text.trim()
    if (!words) return
    void tell(card, words, 'Sent to')
    takeSent(session, text)
    onSent()
  }
  const keys = (event: KeyboardEvent) => {
    if (event.key !== 'Enter' || event.shiftKey || event.nativeEvent.isComposing) return
    event.preventDefault()
    if (!event.repeat) send()
  }
  return (
    <form
      className="flex items-end gap-2 rounded-lg bg-composer py-1.5 pr-2 pl-4 shadow-composer ring-1 ring-ring-composer"
      onSubmit={(event) => {
        event.preventDefault()
        send()
      }}
    >
      <TextBox
        ref={box}
        rows={1}
        aria-label="Ask for a change"
        placeholder="Ask for a change…"
        value={text}
        onChange={(event) => {
          setText(event.target.value)
          keepDraft(session, event.target.value)
        }}
        onKeyDown={keys}
        className="field-sizing-content max-h-40 min-w-0 flex-1 resize-none bg-transparent py-1.5 text-base text-foreground outline-none placeholder:text-faint"
      />
      <button type="submit" aria-label="Send" disabled={!text.trim()} className="transition-state press mb-0.5 flex size-7 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground disabled:bg-selected disabled:text-icon">
        <Icon icon={ArrowUp} size={15} />
      </button>
    </form>
  )
}
