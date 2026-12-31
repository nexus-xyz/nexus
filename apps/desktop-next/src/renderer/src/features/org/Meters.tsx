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
      <div role="meter" aria-label={one.label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.floor(one.part * 100)} aria-valuetext={one.text} className="h-1.5 overflow-hidden rounded-full bg-selected">
        {/* The whole bar slides in from the left and the track cuts it: its round end keeps its shape at every value. */}
        <div className={cn('slide-mark h-full rounded-full', !stops || one.part < 0.8 ? 'bg-primary' : one.part >= 1 ? 'bg-destructive' : 'bg-waiting')} style={{ translate: `${((Math.min(1, one.part) - 1) * 100).toFixed(2)}% 0` }} />
      </div>
    </div>
  ))
