import { useQuery } from '@tanstack/react-query'
import { useEffect, useState } from 'react'
import { useAccess } from '@/models/access'
import { lookAtAgents, useAgents } from '@/models/agents'
import { part } from '@/models/registry'
import { call } from '@/services/platform'
import { duration, planOf } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { Popover, PopoverContent, PopoverTrigger, Tooltip } from '@/ui'
import { type GaugeLook, lookOf } from './look'
import type { PanelProps } from './Panel'
import { routeOf } from './pays'
import { planUse } from './plan'

const Panel = part<PanelProps>(() => import('./Panel').then((m) => m.Panel))

export interface OfSession {
  /** Undefined while the agent has not said. */
  via?: 'gateway' | 'subscription'
  /** The engine's id of its plan account. Empty: the agent's own sign-in. */
  account?: string
  /** The account that it runs as. */
  email?: string
  context?: { used: number; of: number }
  /** The plan's limit stopped it, until then if that is known. */
  limited?: { resetsAt?: string | null }
  /** The person let the plan's paid credits go on past its limit. */
  onCredits?: boolean
}

export interface Paying {
  agent: string | null | undefined
  session?: OfSession
  here?: boolean
  provider?: string | null
  /** Before a start: the account that was picked for it. */
  account?: string
  checking?: boolean
  /** The one that answers. */
  model?: string | null
}

/** Who pays, and what is left of a plan. `looks` changes when somebody looks at it. */
export function usePaying({ agent, session, here, provider, account, checking, model }: Paying, looks = false) {
  const signedIn = useAccess().signedIn
  const routes = useQuery({ queryKey: ['agents-access'], queryFn: () => call('agents.access'), enabled: signedIn && !session && !!agent, retry: false })
  const found = routes.data?.agents.find((one) => one.agent === agent)
  const via = session ? session.via : checking ? undefined : agent ? (routeOf(provider) ?? found?.route) : 'gateway'
  const ofPlan = !!here && via === 'subscription'
  const agents = useAgents((s) => (ofPlan ? s.agents : undefined))
  // The engine reads it while somebody looks, and for a little longer. After that the last answer stays.
  useEffect(() => {
    if (ofPlan) lookAtAgents()
  }, [ofPlan, looks])
  // eslint-disable-next-line react-hooks/purity -- a clock
  const plan = ofPlan ? planUse(agents, agent, session ? session.account : account, Date.now(), model) : undefined
  return { via, plan }
}

/**
 * How much of the plan that pays is used: a small ring that fills, in the tray under the message box, with its number once
 * little is left. A press says it in full. Nothing shows on Nexus credits, or where nobody knows what is left. Who pays
 * is picked with the model, and only there. `here`: it runs on this computer, whose engine knows what is left.
 */
export function Gauge(pays: Paying) {
  const { agent, session } = pays
  const [open, setOpen] = useState(false)
  const { via, plan } = usePaying(pays, open)
  const back = session?.limited?.resetsAt
  const look = via === 'subscription' ? lookOf({ plan: planOf(agent), use: plan, limited: !!session?.limited }) : undefined
  if (!look) return null
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Tooltip label={look.hint}>
        <PopoverTrigger asChild>
          <button type="button" data-gauge aria-label={look.hint} className="transition-state press flex h-7 min-w-7 shrink-0 items-center justify-center gap-[5px] rounded-control px-1.5 text-sm text-faint tabular-nums hover:text-foreground data-[state=open]:bg-hover data-[state=open]:text-foreground">
            <Ring {...look} />
            {back ? <Back at={back} /> : look.low && <span className="@max-[440px]:hidden">{look.text}</span>}
          </button>
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent align="end" className="flex max-h-(--radix-popover-content-available-height) w-80 flex-col p-1.5">
        <Panel agent={agent} session={session} plan={plan} picked={pays.account} onClose={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}

function Back({ at }: { at: string }) {
  useTick(30_000)
  // eslint-disable-next-line react-hooks/purity -- a clock
  const left = Date.parse(at) - Date.now()
  return left > 0 ? <span className="text-destructive @max-[440px]:hidden">{duration(left)}</span> : null
}

/** Fills with what is used, from the top and counterclockwise: full and red once it is used up. */
function Ring({ left, used, low }: GaugeLook) {
  const round = 2 * Math.PI * 5.5
  return (
    <svg data-used={used} width="14" height="14" viewBox="0 0 14 14" fill="none" strokeWidth="2" aria-hidden className="shrink-0">
      <circle cx="7" cy="7" r="5.5" className={left === 0 ? 'stroke-destructive/30' : low ? 'stroke-waiting/30' : 'stroke-border'} />
      {/* A stroke starts at 3 o'clock and runs clockwise. Turn its start to the top, then mirror it so it runs counterclockwise. */}
      {used > 0 && <circle cx="7" cy="7" r="5.5" transform="translate(14 0) scale(-1 1) rotate(-90 7 7)" strokeDasharray={`${(Math.min(100, used) / 100) * round} ${round}`} className={left === 0 ? 'stroke-destructive' : low ? 'stroke-waiting' : 'stroke-muted-foreground'} />}
    </svg>
  )
}
