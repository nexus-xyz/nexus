import { Fragment, memo, type ReactNode, Suspense, useMemo, useState } from 'react'
import { showHidden } from '@shared/links'
import { thoughtLabel } from '@shared/nexus-kit/protocol/steps'
import { useEditing } from '../editing'
import { PageCard } from '@/features/artifacts'
import { giveFiles, Refs } from '@/features/composer'
import { splitRefs } from '@/lib/artifactRefs'
import { useFoundAt } from '../find'
import { setFold, useOpened } from '../foldState'
import { splitSent } from '../sent'
import { discardMessage, readBack, retryMessage, type Row, sendMessage, type Silent, takeBack, useLive } from '@/models/sessions'
import { navigate } from '@/models/navigation'
import { openTool } from '@/models/pane'
import { failureOf } from '../failure'
import { askAgain } from '../again'
import { startFresh } from '../fresh'
import { questionOf } from '../conversation'
import { useCanGoBack } from './States'
import { plainError } from '@/lib/errorWords'
import { useAccess } from '@/models/access'
import { useSignedIn } from '@/models/account'
import { part, type ToolRow } from '@/models/registry'
import { openPicker } from '@/features/model-picker'
import { StopLine, stopOf } from '@/features/pay'
import { cn } from '@/lib/cn'
import { segments } from '@/lib/quote'
import { useAfterDraw } from '@/lib/useAfterDraw'
import { compact, duration, estimateOf, exactTime, modelName, timeOfDay } from '@/lib/format'
import { Button, Collapse, Details, Swap } from '@/ui'
import { FileChip, Markdown } from '@/ui/Markdown'
import { mentions } from '@/lib/fileLinks'
import { GETS_STARTED, STEP } from '@shared/nexus-agent/words'
import { CitedAnswer, quotesPages } from '@/features/pdf'
import { serviceNamed } from '@/lib/toolWords'
import { CallPicture } from './CallLogo'
import { CardRow, StepRow, UNDER } from './StepRow'
import { isAgentCall } from '../callWords'
import { startedOf } from '../subsessions'
import { writtenPage } from '@/lib/writtenPage'
import { Made } from './Made'
import { OnItsWay } from './OnItsWay'
import { CopyButton, MessageActions, TurnActions, Versions } from './Actions'
import { TRUST_NOTE } from './trustWords'

/** Not needed while every card is folded. Its place has the height of a row until it is here. */
const ToolCall = part(() => import('./ToolCall').then((m) => m.ToolCall), 'first')
/** Most sessions have none. Closed it is one line, as high as its place. */
const AgentCard = part(() => import('./AgentCard').then((m) => m.AgentCard), 'first')
const CallCard = part(() => import('./CallCard').then((m) => m.CallCard))
const NexusCards = part(() => import('./NexusCards').then((m) => m.NexusCards))
const StartedRow = part<{ row: ToolRow; session: string }>(() => import('./Subsession').then((m) => m.StartedRow))
const SentFiles = part(() => import('./SentFiles').then((m) => m.SentFiles), 'first')
const StartFiles = part(() => import('./SentFiles').then((m) => m.StartFiles), 'first')
const EditMessage = part(() => import('./EditMessage').then((m) => m.EditMessage))
const TrustNote = part<{ session: string; text: string }>(() => import('./TrustNote').then((m) => m.TrustNote))
const SilentStep = part<{ row: Extract<Row, { kind: 'note' }>; silent: Silent; session: string }>(() => import('./SilentStep').then((m) => m.SilentStep))

const AfterResult = part(() => import('./Work').then((m) => m.AfterResult))

/** Under the last turn of a session in which Nexus offered work. */
function Offered({ session }: { session: string }) {
  const offered = useLive(session, ({ settled }) => settled.some((row) => row.kind === 'nexus' && row.card.type === 'offers'))
  return offered ? <Suspense><AfterResult session={session} /></Suspense> : null
}

/** One row of the transcript. A row that did not change is the same object, so it does not draw again. */
export const RowView = memo(function RowView({ row, session, latest, live }: { row: Row; session: string; latest?: boolean; /** Its card is still being worked on. */ live?: boolean }) {
  switch (row.kind) {
    case 'user':
      return <UserMessage row={row} session={session} />
    case 'text':
      // Only a finished answer can be quoted.
      return (
        <div data-answer={row.streaming ? undefined : ''}>
          {!row.streaming && quotesPages(row.text) ? (
            <Suspense fallback={<Markdown text={row.text} />}>
              <CitedAnswer session={session} at={row.key} text={row.text} />
            </Suspense>
          ) : (
            <Markdown text={row.text} streaming={row.streaming} />
          )}
        </div>
      )
    case 'thinking':
      return <Thinking id={row.key} text={row.text} ms={row.ms} now={live && row.streaming} />
    case 'tool':
      if (row.name === STEP) return <Step row={row} />
      if (startedOf(row))
        return (
          <Suspense fallback={<div className="h-16" />}>
            <StartedRow row={row} session={session} />
          </Suspense>
        )
      if (isAgentCall(row))
        return (
          <Suspense fallback={<div className="h-9" />}>
            <AgentCard row={row} session={session} />
          </Suspense>
        )
      return row.name === 'AskUserQuestion' ? <Asked row={row} /> : <Call row={row} session={session} />
    case 'inbox':
      return <Inbox row={row} />
    case 'end':
      return (
        <>
          <TurnEnd row={row} session={session} latest={latest ?? false} />
          {latest && <Offered session={session} />}
        </>
      )
    case 'call':
      return (
        <Suspense fallback={<div className="h-32" />}>
          <CallCard row={row} session={session} />
        </Suspense>
      )
    case 'nexus':
      return (
        <Suspense fallback={<div className="h-10" />}>
          <NexusCards card={row.card} session={session} at={row.key} />
        </Suspense>
      )
    case 'note':
      if (row.tone === 'error') return <Problem text={row.text} detail={row.detail} />
      // A watched command that went quiet is a step with its state now, not a line between hairlines.
      if (row.silent)
        return (
          <Suspense fallback={<div className="min-h-7" />}>
            <SilentStep row={row} silent={row.silent} session={session} />
          </Suspense>
        )
      // The engine's line about a project's own settings, which it words for the desktop.
      return TRUST_NOTE.test(row.text) ? (
        <Suspense>
          <TrustNote session={session} text={row.text} />
        </Suspense>
      ) : (
        <Notice text={row.text} />
      )
  }
})

/** One line of what Nexus did. There is nothing more of it to open. */
function Step({ row }: { row: Extract<Row, { kind: 'tool' }> }) {
  const line = String(row.input.description ?? '')
  const service = serviceNamed(line)
  return (
    <CardRow picture={<CallPicture of={service ? `@${service}` : 'other'} />} run={row.state === 'running' ? 'running' : row.state === 'done' ? 'done' : 'over'}>
      <span className="selectable min-w-0 break-words text-foreground">{showHidden(line)}</span>
    </CardRow>
  )
}

/** A tool call, and under it the page that it published. */
function Call({ row, session }: { row: Extract<Row, { kind: 'tool' }>; session: string }) {
  const page = useMemo(() => writtenPage(row), [row])
  const line = (
    <Suspense fallback={<div className="h-9" />}>
      <ToolCall row={row} session={session} />
    </Suspense>
  )
  return (
    <>
      {page ? <div className="mb-2 rounded-lg bg-well p-1 shadow-panel">{line}</div> : line}
      {page && <PageCard session={session} id={page.id} title={page.title && showHidden(page.title)} />}
    </>
  )
}

/** Something the session did, between two hairlines. */
function Notice({ text }: { text: string }) {
  return (
    <div className="flex items-center gap-3 text-xs text-muted-foreground before:h-px before:flex-1 before:bg-border after:h-px after:flex-1 after:bg-border">
      <span className="selectable max-w-[80%] text-center">{text}</span>
    </div>
  )
}

/** A question of the agent and what was answered, where it was asked. */
function Asked({ row }: { row: Extract<Row, { kind: 'tool' }> }) {
  const asked = (Array.isArray(row.input.questions) ? row.input.questions : []).map((one) => String((one as { question?: unknown }).question ?? ''))
  // Several answers come with their questions (questions.ts `receipt`).
  const several = asked.length > 1 && row.answer !== undefined
  return (
    <div className="selectable flex flex-col gap-0.5 border-l-2 border-border pl-3 text-sm break-words whitespace-pre-wrap">
      {!several && <span className="text-muted-foreground">{showHidden(asked.join('\n'))}</span>}
      <span className={row.answer === undefined ? 'text-faint' : 'text-foreground'}>{row.answer !== undefined ? showHidden(row.answer) : row.state === 'denied' ? 'Skipped' : 'Not answered'}</span>
    </div>
  )
}

/** A failure in words. One that money or a limit explains says what to do about it. */
function Problem({ text, detail }: { text: string; detail?: string }) {
  const { orgName } = useAccess()
  const stop = stopOf(text, orgName)
  if (stop) return <StopLine stop={stop} />
  const plain = plainError(text)
  /** "Codex is not installed on this computer. Install it with `…`, then try again." */
  const install = /not installed[^`]*`([^`]+)`/.exec(plain.words)?.[1]
  const raw = [plain.details, detail && plainError(detail).details, detail && !plainError(detail).details ? detail : undefined].filter(Boolean).join('\n')
  return (
    <div className="flex items-start gap-2 rounded-control border border-destructive/20 bg-destructive/5 py-1.5 pr-1.5 pl-3 text-sm text-destructive">
      <div className="selectable min-w-0 flex-1 py-0.5">
        {plain.words}
        {raw && <Details text={raw} />}
      </div>
      {install && <CopyButton label="Copy the install command" text={() => install} />}
      <CopyButton label="Copy error" text={() => [plain.words, raw].filter(Boolean).join('\n')} />
    </div>
  )
}

/** The first message of a session that has not begun. */
const FIRST = 'sent:first'

/** In place of the words that the app sent for the person. */
function Greeting() {
  const name = useSignedIn()?.userName?.trim().split(/\s+/)[0]
  return <p className="selectable self-start text-foreground">{name ? `Hi ${showHidden(name)}, I’m Nexus.` : 'Hi, I’m Nexus.'}</p>
}


function UserMessage({ row, session }: { row: Extract<Row, { kind: 'user' }>; session: string }) {
  const { key, text, images, from, sending, error } = row
  const editing = useEditing((all) => all[session]?.seq)
  // Never drawn as the person's own.
  if (from) return <Inbox row={{ from, text, session: row.fromSession }} />
  const sent = splitSent(text)
  const said = splitRefs(sent.text)
  if (editing !== undefined && editing === row.seq) return (
      <Suspense>
        <EditMessage session={session} />
      </Suspense>
    )
  return (
    <div className="group/message flex flex-col items-end gap-1">
      <Suspense>{key === FIRST && sending ? <StartFiles session={session} /> : (images.length > 0 || sent.files.length > 0) && <SentFiles session={session} images={images} files={sent.files} sending={!!sending} />}</Suspense>
      {said.refs.length > 0 && (
        <div className="flex max-w-[80%] justify-end">
          <Refs refs={said.refs} />
        </div>
      )}
      {row.finds === GETS_STARTED ? <Greeting /> : said.body && <Said body={said.body} session={session} id={key} />}
      {row.earlier && <Versions earlier={row.earlier} />}
      {sending === 'sending' && <OnItsWay id={key.slice(5)} session={session} />}
      {!sending && row.finds !== GETS_STARTED && <div className="-mb-0.5 h-[22px] phone:h-8"><Late><MessageActions session={session} text={text} images={images} seq={row.seq} at={row.at} /></Late></div>}
      {(sending === 'failed' || sending === 'unanswered') && (
        <div role="alert" className={cn('flex items-center gap-2 text-xs', sending === 'failed' ? 'text-destructive' : 'text-muted-foreground')}>
          {sending === 'failed' ? `Not sent. ${error}` : "No reply from Nexus yet, so your message may have been sent. You can safely try again: it won't be sent twice."}
          <button type="button" className="font-medium text-foreground hover:underline" onClick={() => retryMessage(key.slice(5))}>
            Try again
          </button>
          {sending === 'failed' && (
            <button type="button" className="text-muted-foreground hover:underline" onClick={() => giveFiles(session, takeBack(key.slice(5))?.files ?? [])}>
              Edit
            </button>
          )}
          <button type="button" className="text-muted-foreground hover:underline" onClick={() => discardMessage(key.slice(5))}>
            Discard
          </button>
        </div>
      )}
    </div>
  )
}

/** After the row's own first draw, without drawing the row again: rows come in while the person scrolls. */
function Late({ children }: { children: ReactNode }) {
  return useAfterDraw() && children
}

/** The files that the person named with "@" open in Files. */
const named = (text: string) => mentions(text).map((part, at) => (typeof part === 'string' ? part : <FileChip key={at} file={part.file}>{part.text}</FileChip>))

/** `code` between ticks reads as code, as in an answer. Nothing else of Markdown is drawn in the person's words. */
const ticked = (text: string) =>
  text.split(/(`[^`\n]+`)/).map((part, at) => (at % 2 ? <code key={at} className="rounded-xs bg-well px-1 font-mono text-sm">{part.slice(1, -1)}</code> : <Fragment key={at}>{named(part)}</Fragment>))

/** The person's words. A long paste is cut short, so that it does not push the answers away; find opens it. */
export function Said({ body, session, id }: { body: string; session: string; id: string }) {
  const long = body.length > 1500 || body.split('\n', 17).length > 16
  const opened = useOpened(session).open.has(`long:${id}`)
  const found = useFoundAt(id)
  const open = !long || opened || found !== undefined
  return (
    <>
      <div data-said className={cn('selectable flex max-w-[80%] flex-col gap-2 rounded-md bg-bubble px-3.5 py-2 leading-[22px] break-words whitespace-pre-wrap text-foreground', !open && 'max-h-80 overflow-hidden [mask-image:linear-gradient(black_calc(100%-3rem),transparent)]')}>
        {segments(body).map((part, at) => (part.quote ? <blockquote key={at} className="border-l-2 border-border pl-2.5 text-muted-foreground">{ticked(part.text)}</blockquote> : <div key={at}>{ticked(part.text)}</div>))}
      </div>
      {long && found === undefined && (
        <Button variant="ghost" size="sm" aria-expanded={open} onClick={() => setFold(session, `long:${id}`, !opened)}>
          {opened ? 'Show less' : 'Show all'}
        </Button>
      )}
    </>
  )
}

const INBOX: Record<string, string> = { pending: 'Waiting', delivered: 'Delivered', read: 'Read', cancelled: 'Cancelled', expired: 'Expired' }

/** Another session's message: one folded line, opened to read it. */
function Inbox({ row: { from, relation, text, state, session } }: { row: { from: string; text: string; relation?: string; state?: string; session?: string } }) {
  const [open, setOpen] = useState(false)
  const who = relation === 'notice' ? `Nexus notice about ${from}` : `Message from ${from}`
  return (
    <div>
      <StepRow open={open} onPress={() => setOpen(!open)}>
        <span className="shrink-0 text-foreground">{who}</span>
        {!open && <span className="min-w-0 truncate">{text.split('\n')[0]}</span>}
        {state && <span className="ml-auto shrink-0 text-xs text-faint">{INBOX[state] ?? state}</span>}
      </StepRow>
      <Collapse open={open} room="at-once">
        <div className="flex flex-col items-start gap-1 py-1">
          <div className="selectable text-sm whitespace-pre-wrap text-foreground">{text}</div>
          {session && (
            <button type="button" className="focus-ring rounded-sm text-xs text-muted-foreground hover:text-foreground" onClick={() => navigate('session', { session })}>
              Open {from}
            </button>
          )}
        </div>
      </Collapse>
    </div>
  )
}

function Thinking({ id, text, ms, now }: { id: string; text: string; ms?: number; now?: boolean }) {
  const [open, setOpen] = useState(false)
  const found = useFoundAt(id)
  const [seen, setSeen] = useState<number>()
  if (found && found !== seen) {
    setSeen(found)
    setOpen(true)
  }
  return (
    <div>
      <CardRow picture={<CallPicture of="thought" />} open={open} onPress={() => setOpen(!open)}>
        <Swap of={!!now} soft>
          <span className={now ? 'shimmer' : undefined}>{now ? 'Thinking' : thoughtLabel(ms)}</span>
        </Swap>
      </CardRow>
      <Collapse open={open} room="at-once" className={cn(UNDER, 'selectable pb-2 text-sm leading-5 whitespace-pre-wrap text-muted-foreground')}>
        {text}
      </Collapse>
    </div>
  )
}

function TurnEnd({ row: { key, seq, status, at, durationMs, costUsd, used, error }, session, latest }: { row: Extract<Row, { kind: 'end' }>; session: string; latest: boolean }) {
  const ready = useAfterDraw() || latest
  const wrong = status === 'error' || status === 'failed'
  const { orgName } = useAccess()
  const stop = error ? stopOf(error, orgName) : undefined
  const [listed, setListed] = useState(false)
  const help = error && !stop ? failureOf(error) : undefined
  const failed = wrong && !help?.waits
  const plain = error && !stop && !help ? plainError(error) : undefined
  const back = useCanGoBack(session)
  const question = async () => questionOf((await readBack(session, (live) => !!questionOf(live.rows, key)))?.rows ?? [], key)
  const retry = async () => {
    const asked = await question()
    if (!asked) return
    if (back && asked.seq !== undefined) void askAgain(session, { seq: asked.seq, text: asked.text, images: asked.images })
    else void sendMessage(session, asked.text)
  }
  const sources = used?.sources ?? []
  // The engine reports a plan's cost at API prices: an estimate, not billed spend.
  const took = [used?.model && modelName(used.model), costUsd ? estimateOf(costUsd) : undefined, used?.tokens ? `${compact(used.tokens)} tokens` : undefined]
  // What money or a limit stops is no fault: the notice above says it, once, and this stays calm.
  const words = [status === 'interrupted' || help?.waits || stop ? 'Stopped' : failed ? 'Failed' : durationMs ? `Worked for ${duration(durationMs)}` : 'Done', stop ? undefined : (help?.words.replaceAll('`', '') ?? plain?.words)].filter(Boolean).join(' · ')
  // A turn that ended well needs no words: how long it took and what it cost are at its time, which shows with the pointer.
  const well = !failed && status !== 'interrupted' && !help
  const facts = [at && exactTime(at), well && words, ...took].filter(Boolean).join(' · ')
  return (
    <div className="flex flex-col gap-1">
      {stop && <StopLine stop={stop} onRetry={latest && failed && !stop.fresh ? () => void retry() : undefined} onPickModel={latest ? () => openPicker(true) : undefined} onStartNew={latest ? () => void question().then((asked) => startFresh(session, asked?.text)) : undefined} />}
      <Made session={session} turn={key} seq={seq} />
      <div className={cn('group/turn flex min-h-7 flex-wrap items-center gap-x-2 text-xs', failed && !stop ? 'text-destructive' : 'text-faint')}>
        {sources.length > 0 && (
          <button type="button" aria-expanded={listed} onClick={() => setListed(!listed)} className="transition-state focus-ring rounded-full px-2 py-1 text-muted-foreground ring-1 ring-ring-control ring-inset hover:bg-hover">
            {sources.length === 1 ? '1 source' : `${sources.length} sources`}
          </button>
        )}
        {/* One who cannot see the page still hears that the turn has ended. */}
        <span className={well ? 'sr-only' : 'selectable'}>{words}</span>
        {plain?.details && <Details text={plain.details} />}
        {failed && latest && !stop && (
          <Button size="sm" onClick={() => void retry()}>
            Try again
          </Button>
        )}
        {help?.signIn && latest && (
          <Button size="sm" onClick={() => navigate('settings', { section: 'agents' })}>
            Sign in
          </Button>
        )}
        {help?.terminal && latest && (
          <Button size="sm" onClick={() => openTool(session, 'terminal')}>
            Open a terminal
          </Button>
        )}
        <div className={cn('transition-state flex gap-0.5', well && sources.length === 0 && '-ml-1', !latest && 'opacity-0 group-focus-within/turn:opacity-100 group-hover/turn:opacity-100 finger:opacity-100')}>
          {ready && <TurnActions session={session} turn={key} seq={seq} latest={latest} />}
        </div>
        {at && ready && <span className="transition-state opacity-0 group-focus-within/turn:opacity-100 group-hover/turn:opacity-100 finger:opacity-100" title={facts}>{timeOfDay(at)}</span>}
      </div>
      {listed && (
        <ol className="flex flex-col gap-0.5 text-xs">
          {sources.map(({ url, title }) => (
            <li key={url} className="truncate">
              <a href={url} target="_blank" rel="noreferrer" className="text-muted-foreground hover:text-foreground hover:underline">
                {title}
              </a>
            </li>
          ))}
        </ol>
      )}
    </div>
  )
}
