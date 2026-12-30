import { planOf } from '@/lib/format'
import { navigate } from '@/models/navigation'
import { Button, Pill } from '@/ui'
import { type Paying, usePaying } from './Gauge'
import { closeWarning, useClosedWarnings, warningOf, warningWords } from './plan'

/**
 * Says that little of the plan is left. Closed, it stays away until that limit resets, or runs out. `onlyOut`: before a
 * session starts it speaks only once nothing is left, as the ring in the tray already shows the number.
 */
export function LowPlan({ onlyOut, ...of }: Paying & { onlyOut?: boolean }) {
  const { plan } = usePaying(of)
  const closed = useClosedWarnings()
  if (!plan?.low || !of.agent || of.session?.limited || of.session?.onCredits) return null
  if (onlyOut && plan.left > 0) return null
  const id = warningOf(of.agent, of.session ? of.session.account : of.account, plan)
  // eslint-disable-next-line react-hooks/purity -- a clock
  const now = Date.now()
  if ((closed[id] ?? 0) > now) return null
  return (
    <Pill role="status">
      <span className="min-w-0 flex-1 text-pretty">{warningWords(planOf(of.agent), plan, now)}</span>
      <Button size="sm" variant="ghost" onClick={() => closeWarning(id, plan, now)}>
        Dismiss
      </Button>
      <Button size="sm" onClick={() => navigate('settings', { section: 'agents' })}>
        View usage
      </Button>
    </Pill>
  )
}
