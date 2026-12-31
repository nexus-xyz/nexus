import { useQuery } from '@tanstack/react-query'
import { Cloud } from 'lucide-react'
import { cn } from '@/lib/cn'
import { modelName } from '@/lib/format'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { AgentMark, Button, Icon, markOfModel } from '@/ui'
import type { Group, Report } from '@shared/rest/usage'
import { usd } from './format'
import { span } from './usageDays'
import { foldMachines, MACHINES } from './usageGroups'

const TONES = ['bg-chart-1', 'bg-chart-2', 'bg-chart-3', 'bg-chart-4']

/** The models that cost the most, and one part for the others. */
export function topOf({ groups, spentUsd }: Pick<Report, 'groups' | 'spentUsd'>) {
  const top = [...groups].filter((one) => one.spentUsd > 0 && one.key !== 'others').sort((a, b) => b.spentUsd - a.spentUsd).slice(0, groups.length > TONES.length ? TONES.length - 1 : TONES.length)
  const rest = spentUsd - top.reduce((sum, one) => sum + one.spentUsd, 0)
  return { top, rest: rest >= 0.01 ? rest : 0 }
}

const Mark = ({ of }: { of: Group }) => (of.key === MACHINES ? <Icon icon={Cloud} size={14} className="shrink-0 text-icon" /> : <AgentMark of={markOfModel(of.key)} size={14} />)

/** What this month's money went to: one bar, and under it the models by their marks. Usage has the rest. */
export function Spent() {
  const all = useAccess().can('spend.read_all')
  const report = useQuery({ queryKey: ['usage', 'month', 'model', undefined, false], queryFn: () => call('usage.report', { ...month(), groupBy: 'model' }), select: foldMachines, enabled: all })
  if (!report.data || report.data.spentUsd < 0.01) return null
  const { spentUsd } = report.data
  const { top, rest } = topOf(report.data)
  const parts = [...top.map((one, at) => ({ key: one.key, name: one.key === MACHINES ? one.label : modelName(one.label), usd: one.spentUsd, tone: TONES[at]!, mark: <Mark of={one} /> })), ...(rest ? [{ key: 'rest', name: 'Other', usd: rest, tone: 'bg-icon', mark: null }] : [])]
  return (
    <section aria-label="Spent this month" data-anchor="spent" className="animate-fade rounded-lg bg-well p-6">
      <div className="-my-1 flex items-center justify-between gap-3">
        <h3 className="text-base text-muted-foreground">
          <span className="font-semibold text-foreground tabular-nums">{usd(spentUsd)}</span> spent this month
        </h3>
        <Button size="sm" variant="ghost" className="-mr-2" onClick={() => navigate('settings', { section: 'usage' })}>
          View usage
        </Button>
      </div>
      <div aria-hidden className="mt-4 flex h-2.5 gap-0.5 overflow-hidden rounded-full">
        {parts.map((one) => (
          <span key={one.key} className={cn('min-w-1 rounded-xs', one.tone)} style={{ flexGrow: one.usd }} />
        ))}
      </div>
      <ul className="mt-4 grid grid-cols-[repeat(auto-fit,minmax(9.5rem,1fr))] gap-x-4 gap-y-3 text-sm">
        {parts.map((one) => (
          <li key={one.key} className="flex min-w-0 gap-2.5">
            <span aria-hidden className={cn('w-[3px] shrink-0 rounded-full', one.tone)} />
            <span className="min-w-0">
              <span className="flex items-center gap-1.5 text-foreground">
                {one.mark}
                <span className="truncate">{one.name}</span>
              </span>
              <span className="text-muted-foreground tabular-nums">{usd(one.usd)}</span>
            </span>
          </li>
        ))}
      </ul>
    </section>
  )
}
const month = () => {
  const { from, to } = span('month')
  return { from, to }
}
