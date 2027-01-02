import { useEffect, useState } from 'react'
import { limitWords } from '@/lib/limits'
import { lookAtAgents, useAgents } from '@/models/agents'
import { navigate } from '@/models/navigation'
import { AgentMark, MenuItem, MenuLabel, MenuSeparator } from '@/ui'
import { LimitBars, Meter } from '@/ui/Meter'
import { type MenuPlan, menuPlans, nearLimit } from './planRows'

/** More than this many, and the rest are one row that opens the settings. */
const SHOWN = 4
const openPlans = (agent?: string) => navigate('settings', { section: 'agents', ...(agent && { row: `plan-${agent}` }) })

/** The person menu's head: each plan account and how much of it is used. Nothing without a plan. */
export function MenuPlans() {
  const statuses = useAgents((s) => s.agents)
  const [now] = useState(Date.now)
  useEffect(lookAtAgents, [])
  const plans = menuPlans(statuses, now)
  if (!plans.length) return null
  return (
    <>
      <MenuLabel>Plans</MenuLabel>
      {plans.slice(0, SHOWN).map((one) => (
        <PlanItem key={one.key} one={one} />
      ))}
      {plans.length > SHOWN && <MenuItem onSelect={() => openPlans()}>{plans.length - SHOWN} more</MenuItem>}
      <MenuSeparator />
    </>
  )
}

/** The limit that ends first as a bar. Pointed at, every limit and when it resets. */
function PlanItem({ one }: { one: MenuPlan }) {
  const { first } = one
  const detail = first ? (
    <>
      {/* One folds away as the other folds out, so the menu grows and shrinks instead of jumping. */}
      <span className="highlight-fold" data-shows="rest">
        <span className="block pt-1.5 pb-0.5">
          <Meter used={first.used} low={first.low} label={first.name} text={limitWords(first)} />
        </span>
      </span>
      <span className="highlight-fold" data-shows="highlighted">
        <LimitBars of={one.limits} old={!!one.read} className="pt-1" />
      </span>
    </>
  ) : one.failed ? (
    "Couldn't read the limits"
  ) : (
    'Limits not available'
  )
  return (
    <MenuItem mark={<AgentMark of={one.agent} />} hint={first && <span className="transition-state in-data-[highlighted]:opacity-0">{first.left ? `${first.used}%` : 'Used up'}</span>} detail={detail} onSelect={() => openPlans(one.agent)}>
      {one.name}
    </MenuItem>
  )
}

/** On the person menu's button while some account is near a limit. */
export function PlanDot() {
  const statuses = useAgents((s) => s.agents)
  // A limit that resets takes the dot away without a new read.
  const [now, setNow] = useState(Date.now)
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000)
    return () => clearInterval(timer)
  }, [])
  if (!nearLimit(menuPlans(statuses, now))) return null
  return <span aria-hidden className="absolute -top-0.5 -right-0.5 size-2 rounded-full bg-waiting ring-2 ring-sidebar" />
}
