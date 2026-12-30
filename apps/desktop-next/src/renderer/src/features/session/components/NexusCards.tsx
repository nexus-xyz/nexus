import { type ReactNode, Suspense, useRef, useState } from 'react'
import { type QueryClient, useQuery, useQueryClient } from '@tanstack/react-query'
import { Bell, Brain, CalendarClock, Check, CircleAlert, Clock3, ExternalLink, type LucideIcon, Mail, SquareTerminal, X } from 'lucide-react'
import type { Consent, Hold, NexusCard } from '@shared/nexus-agent/cards'
import { showHidden } from '@shared/links'
import { cn } from '@/lib/cn'
import { connect } from '@/models/consent'
import { useScopeEpoch } from '@/models/scope'
import { navigate } from '@/models/navigation'
import { failed } from '@/models/notices'
import { part } from '@/models/registry'
import { sendMessage, useLive, useSessionRow } from '@/models/sessions'
import { call } from '@/services/platform'
import { Button, Icon } from '@/ui'
import { keptFrom } from '@shared/nexus-agent/routines'
import { GETS_STARTED, LOOKS_AGAIN } from '@shared/nexus-agent/words'
import { useHold } from '../hold'
import { CATALOG, ServiceLogo } from './ServiceLogo'
import { SubsessionCard } from './Subsession'
import { Offers, OtherWays, Panel, SeenCard } from './Work'

// What Nexus adds under an answer: what it did elsewhere, what it remembered, what it needs, the sessions it started.

/** Rare, and only on a Mac. */
const TextCard = part(() => import('./TextCard').then((m) => m.TextCard))

const openUrl = (url: string) => void call('app.openExternal', { url }).catch(failed("Couldn't open the browser"))
type Of<Type extends NexusCard['type']> = Extract<NexusCard, { type: Type }>

export function NexusCards({ card, session, at }: { card: NexusCard; session: string; at: string }) {
  switch (card.type) {
    case 'write':
      return <WriteLine card={card} session={session} at={at} />
    case 'held':
      return (
        <Line icon={Mail} words={card.text}>
          <Held hold={card.hold} />
        </Line>
      )
    case 'remembered':
      return card.notes.map((note) => <Remembered key={note.id} note={note} />)
    case 'connect':
      return <Connects card={card} session={session} at={at} />
    case 'seen':
      return <SeenCard card={card} session={session} at={at} />
    case 'offers':
      return <Offers card={card} session={session} at={at} />
    case 'session':
      return <Started card={card} session={session} />
    case 'draft':
      return (
        <Suspense>
          <TextCard card={card} />
        </Suspense>
      )
    case 'refused':
      return (
        <Line icon={CircleAlert} bad service={card.consent?.connector} words={card.text}>
          {card.url && <Out url={card.url} />}
          {card.consent && <AllowWrites consent={card.consent} session={session} at={at} />}
        </Line>
      )
    case 'link':
      return (
        <Line icon={ExternalLink} words={card.text}>
          <Out url={card.url} />
        </Line>
      )
    case 'replies':
      return <Replies replies={card.replies} session={session} at={at} />
    case 'watch':
      return <Alert card={card} />
    case 'routine':
      return <Schedule card={card} />
  }
}

interface LineProps {
  icon: LucideIcon
  /** The connector it is about: its logo leads, and the icon goes to what became of it. */
  service?: string
  bad?: boolean
  words: string
  /** The words no longer hold. */
  gone?: boolean
  /** Under the words. */
  detail?: string
  children?: ReactNode
}
/** A line with a mark, words, and what can be done about it. That stands in the middle of the whole line, however many lines the words take. */
function Line({ icon, service, bad, words, gone, detail, children }: LineProps) {
  const mark = <Icon icon={icon} size={14} className={cn('shrink-0', bad ? 'text-destructive' : 'text-icon')} />
  return (
    <div className="mt-1 flex flex-wrap items-center gap-x-2.5 gap-y-1 rounded-md bg-card py-1.5 pr-1.5 pl-3 text-sm ring-1 ring-ring-panel first:mt-0">
      <span className="flex h-7 w-4 shrink-0 items-center justify-center self-start">{service ? <ServiceLogo connector={service} /> : mark}</span>
      <div className="selectable min-w-32 flex-1 py-1 break-words">
        <p className={gone ? 'text-faint line-through' : 'text-foreground'}>{showHidden(words)}</p>
        {detail && <p className="text-xs text-pretty text-muted-foreground">{detail}</p>}
      </div>
      <div className="ml-auto flex flex-wrap items-center justify-end gap-x-2.5 gap-y-1 empty:hidden">
        {service && mark}
        {children}
      </div>
    </div>
  )
}
const Out = ({ url }: { url: string }) => (
  <Button size="sm" variant="ghost" icon={ExternalLink} onClick={() => openUrl(url)}>
    Open
  </Button>
)
const State = ({ children, bad, live }: { children: ReactNode; bad?: boolean; live?: boolean }) => (
  <span role={live ? 'status' : undefined} className={cn('pr-1.5 text-xs tabular-nums', bad ? 'text-destructive' : 'text-muted-foreground')}>
    {children}
  </span>
)

const STATES: Record<Of<'write'>['state'], [LucideIcon, string]> = {
  waiting: [Clock3, 'Waiting for your answer'],
  written: [Check, 'Done'],
  held: [Mail, ''],
  running: [Clock3, 'Working on it'],
  declined: [X, 'Declined'],
  failed: [CircleAlert, 'Failed'],
  expired: [Clock3, 'Expired. Nothing was done'],
  replaced: [Clock3, 'Closed'],
}

/** What became of something that Nexus asked to do. */
function WriteLine({ card: { write, state, text, url, hold, always, consent }, session, at }: { card: Of<'write'> } & At) {
  const [icon, word] = STATES[state]
  const bad = state === 'failed'
  // The service says why in words of its own, when there is more than the state to say.
  const detail = [(bad || state === 'replaced') && text, always && 'Nexus will not ask for this kind again. Change it in Settings, under Permissions.'].filter(Boolean).join(' ')
  return (
    <Line icon={icon} bad={bad} service={write.connector} words={write.summary} detail={detail && showHidden(detail)}>
      {hold ? <Held hold={hold} /> : <State bad={bad}>{word}</State>}
      {url && <Out url={url} />}
      {bad && consent && <AllowWrites consent={consent} session={session} at={at} />}
      {state === 'expired' && <AskAgain session={session} at={at} />}
    </Line>
  )
}

/** A card's place in the session. */
interface At {
  session: string
  at: string
}

/** The person's own words that this card came from, once more. Nexus then asks for its approval again. Gone when they said it again since. */
function AskAgain({ session, at }: At) {
  const words = useLive(session, ({ rows }) => {
    const here = rows.findIndex(({ key }) => key === at)
    const question = rows.slice(0, Math.max(here, 0)).findLast((row) => row.kind === 'user')
    return question && !rows.slice(here).some((row) => row.kind === 'user' && row.text === question.text) ? question.text : undefined
  })
  if (!words) return null
  return (
    <Button size="sm" onClick={() => sendMessage(session, words)}>
      Ask again
    </Button>
  )
}

/** Nexus may only read this account. The person allows more at the service, and then asks again: nothing goes out by itself. */
function AllowWrites({ consent: { connector, org }, session, at }: { consent: Consent } & At) {
  const client = useQueryClient()
  const [state, setState] = useState<'new' | 'busy' | 'opened'>('new')
  const allow = () => {
    setState('busy')
    connectorOf(client, connector)
      .then((known) => connect(client, known ?? { id: connector, name: connector }, org ? 'org' : 'user', { write: true }))
      .then(() => setState('opened'), (error: unknown) => (setState('new'), failed("Couldn't open the approval page")(error)))
  }
  return (
    <>
      <Button size="sm" loading={state === 'busy'} onClick={allow}>
        Allow changes
      </Button>
      {state === 'opened' && <AskAgain session={session} at={at} />}
    </>
  )
}

/** Read at the press: one that comes early waits for the list. */
const connectorOf = async (client: QueryClient, id: string) => (await client.ensureQueryData(CATALOG)).find((one) => one.id === id)

/** On the screen, with nothing over it. */
function inSight(element: Element): boolean {
  const { left, top, width, height } = element.getBoundingClientRect()
  return document.visibilityState === 'visible' && element.contains(document.elementFromPoint(left + width / 2, top + height / 2))
}

const useMine = () => useQuery({ queryKey: ['connections', 'mine'], queryFn: () => call('connections.list') }).data
const active = (mine: ReturnType<typeof useMine>, connector: string) => !!mine?.some((one) => one.connector === connector && one.status === 'active')

/** The accounts that Nexus needs. The person connects them from here and stays in the conversation. */
function Connects({ card: { connects }, session, at }: { card: Of<'connect'> } & At) {
  const mine = useMine()
  const has = (connector: string) => active(mine, connector)
  // Nexus looked for work and saw nothing yet: one more look covers all that was connected meanwhile.
  const finds = useLive(session, ({ rows }) => rows.slice(0, Math.max(rows.findIndex(({ key }) => key === at), 0)).findLast((row) => row.kind === 'user')?.finds)
  const last = useLive(session, (s) => !s.turn && s.rows.findLast((row) => row.kind === 'nexus' || row.kind === 'user')?.key === at)
  return (
    <>
      <Panel className="divide-y divide-border">
        {connects.map((one) => (
          <Connect key={one.connector} {...one} connected={has(one.connector)}>
            {!finds && <AskAgain session={session} at={at} />}
          </Connect>
        ))}
      </Panel>
      {finds && last && connects.some(({ connector }) => has(connector)) ? (
        <Button size="sm" variant="primary" className="mt-3" onClick={() => sendMessage(session, LOOKS_AGAIN)}>
          Look for work now
        </Button>
      ) : (
        finds === GETS_STARTED && last && <OtherWays />
      )}
    </>
  )
}

/** One account by itself. The person connects it from here and stays in the conversation. */
export function ConnectLine(needs: Omit<Of<'connect'>['connects'][number], 'url'>) {
  const mine = useMine()
  return (
    <Panel className="mt-1.5">
      <Connect {...needs} connected={active(mine, needs.connector)} />
    </Panel>
  )
}

/** `children`: what comes after it is connected. */
function Connect({ connector, label, line, connected, children }: Omit<Of<'connect'>['connects'][number], 'url'> & { connected: boolean; children?: ReactNode }) {
  const client = useQueryClient()
  const [busy, setBusy] = useState(false)
  const card = useRef<HTMLDivElement>(null)
  const start = async () => {
    const known = await connectorOf(client, connector)
    // One that takes a key has a form there.
    if (!known?.oauth) return navigate('settings', { section: 'connections' })
    await connect(client, known, 'user', { shown: () => !!card.current && inSight(card.current) })
  }
  const press = () => {
    setBusy(true)
    start().catch(failed(`Couldn't connect ${label}`)).finally(() => setBusy(false))
  }
  return (
    <div ref={card} className="flex min-h-[54px] flex-wrap items-center gap-x-3 gap-y-1 py-2 pr-3 pl-3.5">
      <ServiceLogo connector={connector} tile />
      <span className="min-w-40 flex-1">
        <span className="selectable block leading-[19px] break-words text-foreground">{showHidden(label)}</span>
        <span className="selectable block text-hint text-pretty text-muted-foreground">{showHidden(line)}</span>
      </span>
      {connected ? (
        <>
          <State live>Connected</State>
          {children}
        </>
      ) : (
        <Button size="sm" loading={busy} aria-label={`Connect ${showHidden(label)}`} onClick={press}>
          Connect
        </Button>
      )}
    </div>
  )
}

function Held({ hold }: { hold: Hold }) {
  const { line, undo, trouble, state } = useHold(hold)
  return (
    <>
      <State bad={state === 'failed'} live>
        {trouble ? `${trouble} ` : ''}
        {line}
      </State>
      {undo && (
        <Button size="sm" onClick={() => void undo()}>
          Undo
        </Button>
      )}
    </>
  )
}

function Remembered({ note }: { note: { id: string; text: string } }) {
  const client = useQueryClient()
  const [state, setState] = useState<'kept' | 'busy' | 'gone' | 'failed'>('kept')
  const undo = async () => {
    setState('busy')
    try {
      await call('nexus.forgetNote', { id: note.id })
      setState('gone')
    } catch (error) {
      // Somebody removed it already, in Settings or by asking.
      setState((error as { status?: number }).status === 404 ? 'gone' : 'failed')
    }
    void client.invalidateQueries({ queryKey: ['nexus', 'memory'] })
  }
  return (
    <Line icon={Brain} words={note.text} gone={state === 'gone'}>
      <State live>{state === 'gone' ? 'Deleted' : state === 'failed' ? "Couldn't undo it" : 'Saved to memory'}</State>
      {state !== 'gone' && (
        <Button size="sm" variant="ghost" loading={state === 'busy'} onClick={() => void undo()}>
          Undo
        </Button>
      )}
    </Line>
  )
}

/** The service's own word for it, such as `needs-you`. */
const stateName = (state: string) => ({ 'needs-you': 'Needs input', working: 'Running' })[state] ?? state.charAt(0).toUpperCase() + state.slice(1).replaceAll('-', ' ')

/** A session that Nexus started. The app's own list says how it goes, and one it does not have opens on the web. */
function Started({ card, session }: { card: Of<'session'>; session: string }) {
  const known = useSessionRow(card.id ?? '')
  if (card.id && known) return <SubsessionCard child={card.id} more={<TakeOver child={card.id} session={session} />} />
  return (
    <Line icon={SquareTerminal} words={card.title} detail={card.detail && showHidden(card.detail)}>
      <State>{stateName(showHidden(card.state))}</State>
      <Out url={card.url} />
    </Line>
  )
}

/** The person goes on in it themselves, and Nexus stays out until they hand it back. Only for what Gateway knows as started by Nexus. */
function TakeOver({ child, session }: { child: string; session: string }) {
  const [busy, setBusy] = useState(false)
  // Another device can take it over too.
  const { data, refetch } = useQuery({ queryKey: ['nexus', 'children', session], refetchInterval: 15_000, retry: false, queryFn: () => call('nexus.children', { session }) })
  const taken = data?.find(({ id }) => id === child)?.taken
  if (taken === undefined) return null
  const turn = () => {
    setBusy(true)
    void call('nexus.takeOver', { id: child, back: taken })
      .then(() => refetch())
      .then(() => taken || navigate('session', { session: child }), failed(taken ? "Couldn't hand it back" : "Couldn't take it over"))
      .finally(() => setBusy(false))
  }
  return (
    <>
      <Button size="sm" variant="ghost" disabled={busy} title={taken ? 'Nexus tells you about it here again.' : 'You go on in the session. Nexus stops asking you about it here.'} onClick={turn}>
        {taken ? 'Hand back to Nexus' : 'Take over'}
      </Button>
      {taken && <span className="ml-auto text-xs text-faint">You took over</span>}
    </>
  )
}

/** Short answers to pick from. They go once the conversation went on. */
function Replies({ replies, session, at }: { replies: readonly string[]; session: string; at: string }) {
  const last = useLive(session, (s) => !s.turn && s.rows.findLast((row) => row.kind === 'nexus' || row.kind === 'user')?.key === at)
  if (!last) return null
  return (
    <div className="flex flex-wrap gap-1.5" role="group" aria-label="Suggested replies">
      {replies.map((reply) => (
        <Button key={reply} size="sm" className="max-w-full font-normal!" onClick={() => sendMessage(session, reply)}>
          <span className="truncate">{showHidden(reply)}</span>
        </Button>
      ))}
    </div>
  )
}

/** Nexus offers to tell the person when something happens. Nothing is watched before they say so. */
function Alert({ card }: { card: Of<'watch'> }) {
  const client = useQueryClient()
  const epoch = useScopeEpoch()
  const offered = useQuery({ queryKey: ['nexus', 'watches', epoch], queryFn: () => call('nexus.watches'), retry: false }).data
  const [state, setState] = useState<'new' | 'busy' | 'on'>('new')
  const [error, setError] = useState<string>()
  const create = async () => {
    setState('busy')
    setError(undefined)
    try {
      await call('nexus.keepWatch', { proposal: card.proposal })
      setState('on')
      void client.invalidateQueries({ queryKey: ['nexus', 'watches'] })
    } catch (problem) {
      setError((problem as Error).message)
      setState('new')
    }
  }
  return (
    <Line icon={Bell} words={card.text} detail={error} bad={!!error}>
      {state === 'on' ? (
        <State live>Alert on</State>
      ) : (
        offered && (
          <Button size="sm" loading={state === 'busy'} onClick={() => void create()}>
            Create alert
          </Button>
        )
      )}
    </Line>
  )
}

/** Nexus offers to do something at set times. Nothing runs before the person says so, and one that is kept is not offered again. */
function Schedule({ card }: { card: Of<'routine'> }) {
  const client = useQueryClient()
  const epoch = useScopeEpoch()
  const view = useQuery({ queryKey: ['nexus', 'routines', epoch], queryFn: () => call('nexus.routines'), retry: false }).data
  const [made, setMade] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string>()
  const id = made ?? (view && keptFrom(view.routines, card.proposal)?.id)
  const keep = async () => {
    setBusy(true)
    setError(undefined)
    try {
      setMade((await call('nexus.keepRoutine', { proposal: card.proposal, timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC' })).id)
      void client.invalidateQueries({ queryKey: ['nexus', 'routines'] })
    } catch (problem) {
      setError((problem as Error).message)
    }
    setBusy(false)
  }
  return (
    <Line icon={CalendarClock} words={id ? card.proposal.title : card.text} detail={error} bad={!!error}>
      {id ? (
        <>
          <State live>Schedule on</State>
          <Button size="sm" onClick={() => navigate('nexus', { routine: id })}>
            Open
          </Button>
        </>
      ) : (
        view && (
          <Button size="sm" loading={busy} onClick={() => void keep()}>
            Keep
          </Button>
        )
      )}
    </Line>
  )
}
