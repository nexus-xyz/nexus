import { Row, Section } from '@/features/settings'
import { useBudget } from '@/models/budget'
import { navigate } from '@/models/navigation'
import { AgentMark } from '@/ui'
import { LimitBars } from '@/ui/Meter'

/** What Nexus itself gives the person, beside how much of their plans is used. Without a limit there is nothing to run out. */
export function NexusBudget() {
  const budget = useBudget()
  if (!budget?.resets) return null
  const { figure, rest, used, resets } = budget
  return (
    <Section title="Nexus" anchor="nexus-budget">
      <Row
        lead={
          <span className="flex w-7 shrink-0 justify-center">
            <AgentMark of="nexus" size={18} />
          </span>
        }
        label="Nexus budget"
        hint={
          <>
            {[`${figure} ${rest}`, used === undefined && `Resets ${resets}`].filter(Boolean).join(' · ')}
            {used !== undefined && <LimitBars of={[{ name: 'Month', left: 100 - used, used, low: used >= 85, resets, back: resets }]} className="pointer-events-none mt-2" />}
          </>
        }
        open={() => navigate('settings', { section: 'usage' })}
      />
    </Section>
  )
}
