import { type ReactNode, type RefObject, Suspense, useContext, useEffect, useMemo, useRef, useState } from 'react'
import { Undo2 } from 'lucide-react'
import { showHidden } from '@shared/links'
import type { AskedAction, AskedSchedule, AskedStart, SessionAction, SessionRequestAnswer } from '@shared/nexus-kit/protocol/types'
import { useTick } from '@/lib/useTick'
import { part } from '@/models/registry'
import { answerRequest, stopTurn, undoAction, useLive, useProject, useServerOf, useSessionRow } from '@/models/sessions'
import { now } from '@/services/core'
import { Button, Icon, Switch } from '@/ui'
import { useAim } from '@/ui/aim'
import { askedAction, askedStart, asksFor, shortQuestion } from '../asked'
import { askedSchedule } from '../askedSchedule'
import { useSending } from '../sending'
import { Card, OnPage, useWhole } from './Card'
import { Request } from './Request'
import { ScheduleLines } from './ScheduleLines'

const OwnAgent = part(() => import('./OwnAgent').then((m) => m.OwnAgent))

/**
 * What the agent asks of the app, from a server that lists it: a session to start, or a change to the app. One card at
 * a time, the oldest first. Under it, what the agent changed that can still be undone. A card goes when the server
 * says so.
 */
export function Asked({ session }: { session: string }) {
  const requests = useLive(session, (s) => s.requests)
  const actions = useLive(session, (s) => s.actions)
  const mine = useMemo(() => (requests ?? []).filter(asksFor), [requests])
  const unknown = (requests?.length ?? 0) - mine.length
  const unsaid = useUnsaid(session, requests?.length === 0)
  const first = mine[0]
  const page = useContext(OnPage) !== undefined
  return (
    <>
      {actions.length > 0 && !page && <Undos session={session} actions={actions} />}
      {first ? (
        first.kind === 'startSession' ? (
          <Start key={first.id} session={session} request={first.id} start={first.start!} more={mine.length - 1} />
        ) : first.kind === 'customAgent' ? (
          <Suspense key={first.id}>
            <OwnAgent session={session} request={first.id} more={mine.length - 1} />
          </Suspense>
        ) : first.action!.schedule ? (
          <TurnOn key={first.id} session={session} request={first.id} action={{ ...first.action!, schedule: first.action!.schedule }} more={mine.length - 1} />
        ) : (
          <Action key={first.id} session={session} request={first.id} action={first.action!} more={mine.length - 1} />
        )
      ) : (
        unknown + unsaid > 0 && <Unlisted session={session} count={unknown + unsaid} />
      )}
    </>
  )
}

/** How many requests the session counts while its server lists none. After an answer the count is late for a moment, so it has to last. */
function useUnsaid(session: string, none: boolean): number {
  const row = useSessionRow(session)
  const count = none ? (row?.details?.openRequests ?? 0) : 0
  const [lasting, setLasting] = useState(0)
  useEffect(() => {
    const timer = setTimeout(() => setLasting(count), count ? 2000 : 0)
    return () => clearTimeout(timer)
  }, [count, session])
  return Math.min(count, lasting)
}

/**
 * A request that can't be shown, so that the agent never waits in silence. Stop ends a turn that is held on it. It does
 * not take back a request to change something in the app: only an answer does.
 */
export function Unlisted({ session, count }: { session: string; count: number }) {
  const running = useLive(session, (s) => s.turn !== undefined)
  return (
    <div role="status" className="flex items-center gap-3 rounded-lg bg-card py-2.5 pr-2.5 pl-3 text-sm ring-1 ring-ring-panel">
      <span className="size-2 shrink-0 rounded-full bg-waiting" />
      <div className="min-w-0 flex-1">
        <p className="font-medium text-foreground">{count === 1 ? "The agent needs your approval, but this app can't show the request yet." : `The agent needs your approval ${count} times, but this app can't show these requests yet.`}</p>
        <p className="text-muted-foreground">
          Nothing happens until you approve. {running ? 'To cancel, press Stop.' : 'Send a message to continue without it.'} To approve, open this session in the other Nexus app.
        </p>
      </div>
      {running && (
        <Button size="sm" onClick={() => stopTurn(session)}>
          Stop
        </Button>
      )}
    </div>
  )
}

/** One answer goes out. The card stays until the server takes the request away, and a failed one can be tried again. */
function useReply(session: string, request: string) {
  const [sent, setSent] = useState(false)
  const [error, setError] = useState<string>()
  const busy = useRef(false)
  const reply = (answer: SessionRequestAnswer) => {
    if (busy.current) return
    busy.current = true
    setSent(true)
    setError(undefined)
    void answerRequest(session, request, answer).then((failed) => {
      if (!failed) return
      busy.current = false
      setSent(false)
      setError(failed)
    })
  }
  return { sent, error, reply, sending: useSending(session) }
}

/** All that the request says, in one part that scrolls, and the button that shows the rest of it. */
export function useAll(input: object) {
  const region = useRef<HTMLDivElement>(null)
  const whole = useWhole(region, JSON.stringify(input))
  const rest = !whole && (
    <Button
      onClick={() => {
        region.current?.scrollBy({ top: region.current.clientHeight - 24 })
        region.current?.focus({ preventScroll: true })
      }}
    >
      Show the rest
    </Button>
  )
  return { region, whole, rest }
}

function Start({ session, request, start, more }: { session: string; request: string; start: AskedStart; more: number }) {
  const agent = useSessionRow(session)?.agent
  const input = useMemo(() => askedStart(start), [start])
  const { region, whole, rest } = useAll(input)
  const { sent, error, reply, sending } = useReply(session, request)
  const [remember, setRemember] = useState(false)
  // A new session spends and runs: all of it was in view, and a fresh press.
  const starting = useAim(`${request} new`, whole)
  const clouding = useAim(`${request} cloud`, whole)
  const staying = useAim(`${request} here`, whole)
  const kept = remember ? { remember: true } : {}
  return (
    <Card
      title="Start this in its own session?"
      more={more}
      error={error}
      note={sent ? sending : undefined}
      footer={
        <>
          {start.canRemember && (
            <label className="mr-auto flex items-center gap-2 text-sm text-muted-foreground">
              <Switch label="Don't ask again in this project" checked={remember} onCheckedChange={setRemember} />
              Don&apos;t ask again in this project
            </label>
          )}
          <Button variant="ghost" disabled={sent} onClick={() => reply({ kind: 'dismiss' })}>
            Dismiss
          </Button>
          {rest}
          {whole && (
            <>
              <Button disabled={sent} {...staying(() => reply({ kind: 'here', ...kept }))}>
                Do it here
              </Button>
              {start.cloud && start.place !== 'cloud' && (
                <Button disabled={sent} {...clouding(() => reply({ kind: 'new', place: 'cloud', ...kept }))}>
                  Start on a cloud machine
                </Button>
              )}
              <Button variant="primary" disabled={sent} {...starting(() => reply({ kind: 'new', ...kept }))}>
                New session
              </Button>
            </>
          )}
        </>
      }
    >
      <Request agent={agent} tool="request" input={input} region={region} prose />
    </Card>
  )
}

interface Asks {
  session: string
  request: string
  action: AskedAction
  more: number
}

function Action({ session, request, action, more }: Asks) {
  const agent = useSessionRow(session)?.agent
  const input = useMemo(() => askedAction(action), [action])
  const deleting = action.action === 'session.delete'
  return (
    <YesOrNo session={session} request={request} action={action} more={more} input={action} no={deleting ? 'Cancel' : 'Deny'} yes={deleting ? 'Delete session' : 'Allow'}>
      {(region) => <Request agent={agent} tool="request" input={input} region={region} prose />}
    </YesOrNo>
  )
}

/** A schedule that the agent wrote. It is off, and only this turns it on. */
function TurnOn({ session, request, action, more }: Asks & { action: { schedule: AskedSchedule } }) {
  const row = useSessionRow(session)
  const here = useServerOf(session) === 'local'
  const project = useProject(row?.project)?.name
  const on = row?.where.kind === 'cloud' ? 'cloud' : here ? 'here' : 'elsewhere'
  const asked = useMemo(() => askedSchedule(action, { project, on, zone: Intl.DateTimeFormat().resolvedOptions().timeZone }), [action, project, on])
  return (
    <YesOrNo session={session} request={request} action={action} more={more} input={asked} no="Not now" yes="Turn on">
      {(region) => <ScheduleLines asked={asked} agent={action.schedule.agent} region={region} />}
    </YesOrNo>
  )
}

/** `input`: all that the card shows. The yes comes once the end of it was in view. */
function YesOrNo({ session, request, action, more, input, no, yes, children }: Asks & { input: object; no: string; yes: string; children(region: RefObject<HTMLDivElement | null>): ReactNode }) {
  const { region, whole, rest } = useAll(input)
  const { sent, error, reply, sending } = useReply(session, request)
  const approving = useAim(`${request} approve`, whole)
  return (
    <Card
      title={showHidden(action.question)}
      fullTitle={shortQuestion(action.question)}
      more={more}
      error={error}
      note={sent ? sending : undefined}
      footer={
        <>
          <Button disabled={sent} onClick={() => reply({ kind: 'decline' })}>
            {no}
          </Button>
          {rest}
          {whole && (
            <Button variant={action.action === 'session.delete' ? 'danger' : 'primary'} disabled={sent} {...approving(() => reply({ kind: 'approve' }))}>
              {yes}
            </Button>
          )}
        </>
      }
    >
      {children(region)}
    </Card>
  )
}

function Undos({ session, actions }: { session: string; actions: readonly SessionAction[] }) {
  // An undo is gone after its time, and no push says so.
  useTick(15_000)
  const open = actions.filter(({ until }) => Date.parse(until) > now())
  if (open.length === 0) return null
  return (
    <ul aria-label="What the agent changed" className="flex max-h-24 flex-col overflow-y-auto rounded-lg bg-card px-3 py-1 text-sm ring-1 ring-ring-panel">
      {open.map((action) => (
        <Undo key={action.run} session={session} action={action} />
      ))}
    </ul>
  )
}

function Undo({ session, action }: { session: string; action: SessionAction }) {
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string>()
  const undo = () => {
    setSending(true)
    setError(undefined)
    void undoAction(session, action.run).then((failed) => {
      if (!failed) return
      setSending(false)
      setError(failed)
    })
  }
  return (
    <li className="flex min-h-7 items-center gap-2">
      <Icon icon={Undo2} size={14} className="shrink-0 text-faint" />
      <span role={error ? 'alert' : undefined} className="min-w-0 flex-1 break-words text-muted-foreground">
        {error ?? showHidden(`The agent ${action.text}`)}
      </span>
      <Button size="sm" variant="ghost" disabled={sending} onClick={undo}>
        Undo
      </Button>
    </li>
  )
}
