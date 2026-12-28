import { Row, Section } from '@/features/settings'
import { useBudget } from '@/models/budget'
import { navigate } from '@/models/navigation'
import { AgentMark } from '@/ui'
import { LimitBars } from '@/ui/Meter'

/** What Nexus itself gives the person, beside what is left of their plans. Without a limit there is nothing to run out. */
export function NexusBudget() {
  const budget = useBudget()
  if (!budget?.resets) return null
  const { figure, rest, left, resets } = budget
  return (
    <Section title="Nexus" anchor="nexus-budget">
      <Row
        lead={
          <span className="flex w-7 shrink-0 justify-center">
            <AgentMark of="nexus" size={18} />
          </span>
        }
        label="Nexus budget"
        hint={[`${figure} ${rest}`, left === undefined && `Resets ${resets}`].filter(Boolean).join(' · ')}
        open={() => navigate('settings', { section: 'usage' })}
      />
      {left !== undefined && <LimitBars of={[{ name: 'Month', left, low: left <= 15, resets, back: resets }]} className="-mt-0.5 ml-11 pb-3" />}
    </Section>
  )
}
