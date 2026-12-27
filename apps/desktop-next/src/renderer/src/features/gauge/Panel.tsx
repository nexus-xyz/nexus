import { ArrowLeftRight } from 'lucide-react'
import { type ReactNode, useState } from 'react'
import { nearLimit } from '@/features/model-picker'
import { namesAccounts, useAgents } from '@/models/agents'
import { navigate } from '@/models/navigation'
import { useAccess } from '@/models/access'
import { compact, dollarsOf } from '@/lib/format'
import type { Budget } from './budget'
import { IconButton } from '@/ui'
import { LeftText, Meter } from '@/ui/Meter'
import { type OfSession, planOf } from './Gauge'
import type { PlanUse } from './plan'
import { WhoPays } from './WhoPays'

export interface PanelProps {
  agent: string | null | undefined
  via: 'gateway' | 'subscription' | undefined
  session?: OfSession
  /** What was picked for this start. */
  provider?: string | null
  onRoute?(): void
  /** Undefined: it is still read, or `noBudget`: it cannot be. */
  budget: Budget | undefined
  noBudget: boolean
  /** Undefined: nobody says what is left of the plan. */
  plan: PlanUse | undefined
  /** Before a start: the account that was picked for it. */
  picked?: string
  onClose(): void
}

/** What the ring means: who pays, what is left of it, and what this session took. */
export function Panel({ agent, provider, onRoute, via, session, budget, noBudget, plan: use, picked, onClose }: PanelProps) {
  const access = useAccess()
  // The box has its height from the first moment: who opens it before the budget is here sees the room for all of it.
  const [early] = useState(!budget)
  const plan = planOf(agent)
  const pays = via === 'subscription' ? `${plan} plan` : access.personal || !access.orgName ? 'Your Nexus budget' : `${access.orgName} budget`
  const share = session?.context && Math.round((session.context.used / session.context.of) * 100)
  const status = useAgents((s) => s.agents?.find((one) => one.agent === agent))
  const switches = use && nearLimit(status, use.account.id, !!session, { stays: namesAccounts(), usual: !!session || picked === undefined })
  const go = (section: string) => (onClose(), navigate('settings', { section }))
  return (
    <>
      {/* In a low window this scrolls, and the links under it stay. */}
      <div className="scroll-y scroll-edges flex min-h-0 flex-col gap-1 *:shrink-0 [--color-sidebar-fade:var(--color-menu)] [--edge:0px] before:-mb-1.25! after:-mt-10!">
        <Head>Billed to</Head>
        {session || !agent ? (
          <Part>
            <p className="text-foreground">{pays}</p>
            {session?.email && !use?.account.name && <p className="fade-end text-xs text-muted-foreground">{session.email}</p>}
            <p className="text-xs text-muted-foreground">{session ? 'Set when the session started' : 'These models run on Nexus'}</p>
          </Part>
        ) : (
          <WhoPays agent={agent} provider={provider} onRoute={onRoute} />
        )}
        {via === 'subscription' && (
          <>
            <Head>Limits</Head>
            <Part>
              {use?.account.name && (
                <p className="flex items-center gap-2 pb-1">
                  <span className="fade-end min-w-0 text-foreground">{use.account.name}</span>
                  <span className="ml-auto shrink-0 text-xs text-muted-foreground">{use.account.plan}</span>
                  {switches && <IconButton icon={ArrowLeftRight} size="sm" label={switches} className="-my-1 -mr-1" onClick={() => go('agents')} />}
                </p>
              )}
              {session?.limited && <p className="text-xs text-muted-foreground">The plan's limit is used up.</p>}
              {use?.limits.map((one, at, all) => (
                <div key={one.name} className="pb-1.5 last:pb-0">
                  <p className="flex justify-between gap-3">
                    <span className="text-foreground">{one.name}</span>
                    <span className="tabular-nums">
                      <LeftText of={one} />
                    </span>
                  </p>
                  <Meter label={`${one.name} left`} {...one} className="my-1" />
                  {one.resets && one.resets !== all[at + 1]?.resets && (
                    <p className="text-xs text-muted-foreground">
                      {one.resets === all[at - 1]?.resets ? (one.resets === all[at - 2]?.resets ? 'These reset' : 'Both reset') : 'Resets'} {one.resets}
                    </p>
                  )}
                </div>
              ))}
              {use?.read && <p className="text-xs text-muted-foreground">Last read {use.read}</p>}
              {!use && !session?.limited && <p className="text-xs text-muted-foreground">{`Usage of your ${plan} plan isn't available.`}</p>}
            </Part>
          </>
        )}
        {(access.signedIn || via === 'gateway') && (
          <>
            <Head>{via === 'gateway' ? 'Your budget' : 'Nexus budget'}</Head>
            <Part>
              <BudgetCard budget={budget ?? (noBudget ? NONE : LOADING)} room={early} />
              {via === 'gateway' && <p className="text-xs text-muted-foreground">Limits on your own plans are separate.</p>}
            </Part>
          </>
        )}
        {session && ((via === 'gateway' && !!session.costUsd) || session.context) && (
          <div className="mt-1 flex flex-col gap-1 border-t border-border px-2.5 pt-2 pb-1 text-xs">
            {via === 'gateway' && !!session.costUsd && <Fact name="This session">{dollarsOf(session.costUsd)}</Fact>}
            {session.context && <Fact name="Context">{`${compact(session.context.used)} of ${compact(session.context.of)} (${share}%)`}</Fact>}
          </div>
        )}
      </div>
      <div className="mt-2 flex shrink-0 justify-end gap-3 border-t border-border px-2.5 pt-2 pb-1 text-xs">
        <Link onClick={() => go('agents')}>Plans in Settings</Link>
        <Link onClick={() => go('usage')}>Usage in Settings</Link>
      </div>
    </>
  )
}

const Head = ({ children }: { children: ReactNode }) => <h3 className="px-2.5 pt-1.5 text-xs text-faint">{children}</h3>
const Part = ({ children }: { children: ReactNode }) => <div className="flex flex-col gap-1 px-2.5 py-1">{children}</div>
const Fact = ({ name, children }: { name: string; children: ReactNode }) => (
  <p className="flex justify-between gap-3">
    <span className="text-muted-foreground">{name}</span>
    <span className="text-foreground tabular-nums">{children}</span>
  </p>
)
const Link = ({ onClick, children }: { onClick(): void; children: ReactNode }) => (
  <button type="button" onClick={onClick} className="transition-state rounded-xs text-muted-foreground hover:text-foreground hover:underline">
    {children}
  </button>
)

const LOADING: Budget = { figure: '', rest: 'Loading your budget…', caption: '\u00a0' }
const NONE: Budget = { figure: '', rest: "Your budget isn't available right now.", caption: '\u00a0' }

/** `room`: as high without a bar as with one. */
const BudgetCard = ({ budget: { figure, rest, left, caption }, room }: { budget: Budget; room: boolean }) => (
  <>
    <p className="text-muted-foreground">
      <span className="font-medium text-foreground tabular-nums">{figure}</span> {rest}
    </p>
    {left !== undefined ? <Meter label="Budget left" left={left} low={left <= 15} className="my-1" /> : room && <div className="my-1 h-[3px]" />}
    <p className="text-xs text-muted-foreground">{caption}</p>
  </>
)
