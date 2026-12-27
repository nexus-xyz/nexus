import { useQuery } from '@tanstack/react-query'
import { LoaderCircle, Wallet } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useAccess } from '@/models/access'
import { lookAtAgents, useAgents } from '@/models/agents'
import { part } from '@/models/registry'
import { call } from '@/services/platform'
import { agentName, duration } from '@/lib/format'
import { useTick } from '@/lib/useTick'
import { Icon, Popover, PopoverContent, PopoverTrigger, Tooltip, Turning } from '@/ui'
import { useBudget } from './useBudget'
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
  costUsd?: number
  context?: { used: number; of: number }
  /** The plan's limit stopped it, until then if that is known. */
  limited?: { resetsAt?: string | null }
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
  return { via, plan, found, loading: routes.isLoading }
}

/**
 * Who pays, and what is left of it: a small ring that empties, in the tray under the message box, with its number once little is left. A press says it in full. Before
 * a start (no `session`) it also changes who pays: `provider` is what was picked for it, and `onRoute` drops that. `checking`: nobody knows it yet.
 * `agent` null: the cloud's own models, which Nexus always bills. `here`: it runs on this computer, whose engine knows
 * what is left of a plan.
 */
export function Gauge({ onRoute, ...pays }: Paying & { onRoute?(): void }) {
  const { agent, session, provider } = pays
  const [open, setOpen] = useState(false)
  const signedIn = useAccess().signedIn
  const { via, plan, found, loading } = usePaying(pays, open)
  const { budget, none: noBudget } = useBudget(via === 'gateway' || open)
  const back = session?.limited?.resetsAt
  if (!signedIn && !via) return null
  // An agent that Gateway does not list has no one to name.
  if (!session && agent && !found && !loading) return null
  if (session && !via) return null
  const look = lookOf({ via, plan: planOf(agent), use: plan, budget, limited: !!session?.limited })
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Tooltip label={look.hint}>
        <PopoverTrigger asChild>
          <button type="button" data-gauge aria-label={look.hint} className="transition-state press flex h-7 min-w-7 shrink-0 items-center justify-center gap-[5px] rounded-control px-1.5 text-sm text-faint tabular-nums hover:text-foreground data-[state=open]:bg-hover data-[state=open]:text-foreground">
            <Mark {...look} />
            {back ? <Back at={back} /> : look.low && look.text && <span className="@max-[440px]:hidden">{look.text}</span>}
          </button>
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent align="end" className="flex max-h-(--radix-popover-content-available-height) w-80 flex-col p-1.5">
        <Panel agent={agent} provider={provider} onRoute={onRoute} via={via} session={session} budget={budget} noBudget={noBudget} plan={plan} picked={pays.account} onClose={() => setOpen(false)} />
      </PopoverContent>
    </Popover>
  )
}

/** "Claude" of Claude Code: the plan's name. */
export const planOf = (agent: string | null | undefined) => (agent === 'claude' ? 'Claude' : agent === 'codex' ? 'ChatGPT' : agentName(agent))

function Back({ at }: { at: string }) {
  useTick(30_000)
  // eslint-disable-next-line react-hooks/purity -- a clock
  const left = Date.parse(at) - Date.now()
  return left > 0 ? <span className="text-destructive @max-[440px]:hidden">{duration(left)}</span> : null
}

function Mark({ mark, left, low }: GaugeLook) {
  if (mark === 'checking') return <Turning><Icon icon={LoaderCircle} size={14} /></Turning>
  if (mark === 'budget') return <Icon icon={Wallet} size={14} />
  const round = 2 * Math.PI * 5.5
  return (
    <svg data-left={left} width="14" height="14" viewBox="0 0 14 14" fill="none" strokeWidth="2" aria-hidden className="shrink-0 -rotate-90">
      <circle cx="7" cy="7" r="5.5" className={left === 0 ? 'stroke-destructive/30' : low ? 'stroke-waiting/30' : 'stroke-border'} />
      {!!left && <circle cx="7" cy="7" r="5.5" strokeDasharray={`${(left / 100) * round} ${round}`} className={low ? 'stroke-waiting' : 'stroke-muted-foreground'} />}
    </svg>
  )
}
