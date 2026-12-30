import { ArrowLeftRight } from 'lucide-react'
import { nearLimit } from '@/features/model-picker'
import { namesAccounts, useAgents } from '@/models/agents'
import { navigate } from '@/models/navigation'
import { compact, planOf } from '@/lib/format'
import { IconButton, Tooltip } from '@/ui'
import { Meter, UsedText } from '@/ui/Meter'
import type { OfSession } from './Gauge'
import type { PlanUse } from './plan'

export interface PanelProps {
  agent: string | null | undefined
  session?: OfSession
  /** Undefined: nobody says what is left of the plan. */
  plan: PlanUse | undefined
  /** Before a start: the account that was picked for it. */
  picked?: string
  onClose(): void
}

/** What the ring means: each limit of the plan. */
export function Panel({ agent, session, plan: use, picked, onClose }: PanelProps) {
  const share = session?.context && Math.round((session.context.used / session.context.of) * 100)
  const status = useAgents((s) => s.agents?.find((one) => one.agent === agent))
  const switches = use && nearLimit(status, use.account.id, !!session, { stays: namesAccounts(), usual: !!session || picked === undefined })
  const settings = () => (onClose(), navigate('settings', { section: 'agents' }))
  return (
    <>
      {/* In a low window this scrolls, and the link under it stays. */}
      <div className="scroll-y scroll-edges flex min-h-0 flex-col gap-1 *:shrink-0 [--color-sidebar-fade:var(--color-menu)] [--edge:0px] before:-mb-1.25! after:-mt-10!">
        <h3 className="px-2.5 pt-1.5 text-xs text-faint">{`${planOf(agent)} plan`}</h3>
        <div className="flex flex-col gap-1 px-2.5 py-1">
          {use?.account.name && (
            <p className="flex items-center gap-2 pb-1">
              <Tooltip label={use.account.name}>
                <span className="fade-end min-w-0 text-foreground">{use.account.name}</span>
              </Tooltip>
              <span className="ml-auto shrink-0 text-xs text-muted-foreground">{use.account.plan}</span>
              {switches && <IconButton icon={ArrowLeftRight} size="sm" label={switches} className="-my-1 -mr-1" onClick={settings} />}
            </p>
          )}
          {session?.limited && <p className="text-xs text-muted-foreground">The plan's limit is used up.</p>}
          {use?.limits.map((one, at, all) => (
            <div key={one.name} className="pb-1.5 last:pb-0">
              <p className="flex justify-between gap-3">
                <span className="text-foreground">{one.name}</span>
                <span className="tabular-nums">
                  <UsedText of={one} />
                </span>
              </p>
              <Meter label={`${one.name} used`} {...one} className="my-1" />
              {one.resets && one.resets !== all[at + 1]?.resets && (
                <p className="text-xs text-muted-foreground">
                  {one.resets === all[at - 1]?.resets ? (one.resets === all[at - 2]?.resets ? 'These reset' : 'Both reset') : 'Resets'} {one.resets}
                </p>
              )}
            </div>
          ))}
          {use?.read && <p className="text-xs text-muted-foreground">Last read {use.read}</p>}
        </div>
        {session?.context && (
          <p className="mt-1 flex justify-between gap-3 border-t border-border px-2.5 pt-2 pb-1 text-xs">
            <span className="text-muted-foreground">Context</span>
            <span className="text-foreground tabular-nums">{`${compact(session.context.used)} of ${compact(session.context.of)} (${share}%)`}</span>
          </p>
        )}
      </div>
      <div className="mt-2 flex shrink-0 justify-end border-t border-border px-2.5 pt-2 pb-1 text-xs">
        <button type="button" onClick={settings} className="transition-state rounded-xs text-muted-foreground hover:text-foreground hover:underline">
          Plans in Settings
        </button>
      </div>
    </>
  )
}
