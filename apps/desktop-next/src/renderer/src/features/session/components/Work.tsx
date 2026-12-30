import { type ReactNode, useState } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import type { NexusCard, Offer, Seen } from '@shared/nexus-agent/cards'
import type { Look } from '@shared/nexus-agent/settings'
import { hourOf, LOOK_AT } from '@shared/nexus-agent/words'
import { showHidden } from '@shared/links'
import { cn } from '@/lib/cn'
import { writeDraft } from '@/models/drafts'
import { kept } from '@/models/kept'
import { navigate } from '@/models/navigation'
import { useScopeEpoch } from '@/models/scope'
import { sendMessage, useLive } from '@/models/sessions'
import { call } from '@/services/platform'
import { AgentMark, Button, Spinner } from '@/ui'
import { ServiceGlyph } from '@/ui/ServiceMark'
import { offerGaveResult } from '../offered'

// Nexus looks for work it can take on: its greeting, what it saw, and what it offers. Nothing starts before the person
// says so, and each offer names the places it comes from.

type Of<Type extends NexusCard['type']> = Extract<NexusCard, { type: Type }>

const NAMES: Record<string, string> = { github: 'GitHub', linear: 'Linear', slack: 'Slack', gmail: 'Gmail', 'google-calendar': 'Google Calendar', 'google-drive': 'Google Drive', notion: 'Notion', jira: 'Jira' }
const nameOf = (id: string) => NAMES[id] ?? id.charAt(0).toUpperCase() + id.slice(1).replaceAll('-', ' ')

export const Panel = ({ children, className }: { children: ReactNode; className?: string }) => <div className={cn('rounded-md bg-card ring-1 ring-ring-panel', className)}>{children}</div>

/** The places that something was seen in. */
function Places({ of }: { of: readonly string[] }) {
  if (!of.length) return null
  return (
    <span role="img" aria-label={`From ${of.map(nameOf).join(', ')}`} title={of.map(nameOf).join(', ')} className="flex shrink-0 gap-1">
      {of.map((id) => (
        <span key={id} className="flex size-[22px] items-center justify-center rounded-full bg-control text-xs">
          {id === 'github' ? <AgentMark of={id} size={13} /> : <ServiceGlyph id={id} name={nameOf(id)} size="size-[13px]" />}
        </span>
      ))}
    </span>
  )
}

const Row = ({ children, of, added }: { of: ReactNode; children: ReactNode; added?: boolean }) => (
  <li className={cn('col-span-2 grid min-h-10 grid-cols-subgrid items-center px-3.5 py-1.5', added && 'animate-arrive')}>
    <span className="flex">{of}</span>
    {children}
  </li>
)
export function SeenCard({ card: { seen, now }, session, at }: { card: Of<'seen'>; session: string; at: string }) {
  const first = useLive(session, ({ rows }) => rows.slice(0, rows.findIndex(({ key }) => key === at)).every((row) => row.kind === 'user'))
  // Older cards mount again as they come back into view.
  const [earlier] = useState(() => new Set(seen.map((one) => one.text)))
  if (!seen.length && !now) return null
  return (
    <div className="flex flex-col gap-3">
      {first && <p className="selectable text-foreground">{now ? 'I’m reading across what you connected to see where you could use a hand. You can start typing any time.' : 'I read across what you connected to see where you could use a hand.'}</p>}
      <Panel>
        <ul aria-label="What Nexus saw" className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 py-1.5">
          {seen.map((one: Seen) => (
            <Row key={one.text} added={!earlier.has(one.text)} of={<Places of={one.connectors.slice(0, 3)} />}>
              <span className="selectable text-row text-pretty text-foreground">{showHidden(one.text)}</span>
            </Row>
          ))}
          {now && (
            <Row of={<span className="pl-1"><Spinner size={14} /></span>}>
              <span role="status" className="text-row text-muted-foreground">
                {showHidden(now)}
              </span>
            </Row>
          )}
        </ul>
      </Panel>
    </div>
  )
}

/** Offers that the person does not want, by their session and title. */
const useNotNow = kept<true>('offers-not-now', { session: (id) => id.split('/', 1)[0] })

export function Offers({ card: { offers }, session, at }: { card: Of<'offers'>; session: string; at: string }) {
  const off = useNotNow()
  const open = offers.filter(({ title }) => !off[`${session}/${title}`])
  if (!open.length) return null
  return (
    <div className="flex flex-col gap-3">
      {open.map((one, place) => (
        <OfferCard key={one.title} offer={one} first={place === 0} session={session} at={at} />
      ))}
      <p className="text-sm text-muted-foreground">I ask before I send or merge anything. Something else on your mind? Just tell me.</p>
    </div>
  )
}

/** Its title, sent as a message, is what starts it, so the session says what the person chose. */
function OfferCard({ offer: { title, why, how, connectors }, first, session, at }: { offer: Offer; first: boolean; session: string; at: string }) {
  const started = useLive(session, ({ rows }) => rows.slice(rows.findIndex(({ key }) => key === at) + 1).some((row) => row.kind === 'user' && row.text === title && row.sending !== 'failed'))
  const [pressed, setPressed] = useState(false)
  const start = () => {
    setPressed(true)
    sendMessage(session, title)
  }
  return (
    <Panel className="flex flex-col pt-3.5 pr-3.5 pb-3 pl-4">
      <h3 className="selectable leading-5 font-medium text-pretty text-foreground">{showHidden(title)}</h3>
      {why && <p className="selectable mt-[3px] text-sm text-pretty text-secondary">{showHidden(why)}</p>}
      {how && <p className="selectable mt-0.5 text-sm text-pretty text-muted-foreground">{showHidden(how)}</p>}
      <div className="mt-2.5 flex min-h-7 items-center gap-1">
        <Places of={connectors} />
        <span className="flex-1" />
        {started ? (
          <span role="status" className="pr-1.5 text-xs text-muted-foreground">
            Started
          </span>
        ) : (
          <>
            <Button size="sm" variant="ghost" className="text-muted-foreground!" onClick={() => useNotNow.put(`${session}/${title}`, true)}>
              Not now
            </Button>
            <Button size="sm" variant={first ? 'primary' : 'secondary'} disabled={pressed} aria-label={`Start: ${title}`} onClick={start}>
              Start
            </Button>
          </>
        )}
      </div>
    </Panel>
  )
}

/** The person was asked once, and said not now. */
const useNoLook = kept<true>('no-morning-look')

/** Once work that Nexus offered gave something, it asks whether to look for more. */
export function AfterResult({ session }: { session: string }) {
  return useLive(session, ({ rows }) => offerGaveResult(rows)) ? <MorningLook session={session} /> : null
}

/** Asked after the first result, never before, and nothing runs until the first morning. */
function MorningLook({ session }: { session: string }) {
  const client = useQueryClient()
  const key = ['nexus', 'look', useScopeEpoch()]
  const look = useQuery({ queryKey: key, queryFn: () => call('nexus.look'), retry: false, staleTime: 60_000 }).data
  const no = useNoLook().asked
  const [state, setState] = useState<'asks' | 'busy' | 'on'>('asks')
  const [error, setError] = useState<string>()
  if (!look || (state !== 'on' && (no || look.on) && !error)) return null
  const change = async (to: 'asks' | 'on', work: () => Promise<Look | null>) => {
    const was = state
    setState('busy')
    setError(undefined)
    try {
      client.setQueryData(key, { on: await work() })
      setState(to)
    } catch (problem) {
      setError((problem as Error).message)
      setState(was)
    }
  }
  const start = () => change('on', () => call('nexus.keepLook', { session, timezone: Intl.DateTimeFormat().resolvedOptions().timeZone }))
  const stop = ({ id }: Look) => change('asks', () => call('nexus.stopLook', { id }).then(() => null))
  return (
    <Panel className="mt-2 flex min-h-[54px] flex-wrap items-center gap-x-3 gap-y-2 py-2 pr-3 pl-4">
      <span role={look.on ? 'status' : undefined} className="min-w-52 flex-1">
        <span className="block leading-5 text-pretty text-foreground">{look.on ? `I’ll look every weekday at ${hourOf(look.on.at)}` : 'Should I look for work like this every weekday morning?'}</span>
        <span className={cn('block text-sm text-pretty', error ? 'text-destructive' : 'text-muted-foreground')}>{error ?? (look.on ? 'What I find comes into this session.' : 'I only suggest. You decide what starts.')}</span>
      </span>
      <span className="ml-auto flex gap-1">
        {look.on ? (
          <Button size="sm" variant="ghost" className="text-muted-foreground!" loading={state === 'busy'} onClick={() => void stop(look.on!)}>
            Stop
          </Button>
        ) : (
          <>
            <Button size="sm" variant="ghost" className="text-muted-foreground!" disabled={state === 'busy'} onClick={() => (setError(undefined), useNoLook.put('asked', true))}>
              Not now
            </Button>
            <Button size="sm" loading={state === 'busy'} onClick={() => void start()}>
              Yes, at {hourOf(LOOK_AT)}
            </Button>
          </>
        )}
      </span>
    </Panel>
  )
}

/** For somebody who connected nothing: two ways on without it. Both only write in New session, and the person sends. */
export function OtherWays() {
  const write = (text: string) => {
    navigate('home', {})
    if (text) writeDraft('home', text)
  }
  return (
    <div className="mt-3 flex flex-wrap gap-1">
      <Button size="sm" onClick={() => write('Make a small sample project, a one-page site for a coffee shop, and show me what you did.')}>
        Show me on a sample project
      </Button>
      <Button size="sm" variant="ghost" className="text-muted-foreground!" onClick={() => write('')}>
        Start with an idea
      </Button>
    </div>
  )
}
