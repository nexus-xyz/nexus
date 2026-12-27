import { cn } from '@/lib/cn'
import type { Meter } from './freeUsage'

/** What a plan includes and what of it is used. `stops`: nothing pays past it, so it warns near the end. */
export const Meters = ({ meters, stops }: { meters: readonly Meter[]; stops: boolean }) =>
  meters.map((one) => (
    <div key={one.label} className="flex flex-col gap-2 py-3">
      <div className="flex items-baseline justify-between gap-2 text-sm">
        <span className="text-foreground">{one.label}</span>
        <span className="text-hint text-muted-foreground tabular-nums">{one.text}</span>
      </div>
      <div role="meter" aria-label={one.label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(one.part * 100)} className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div className={cn('h-full rounded-full', stops && one.part >= 0.8 ? 'bg-waiting' : 'bg-primary')} style={{ width: `${one.part * 100}%` }} />
      </div>
    </div>
  ))
