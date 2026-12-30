import { Cloud, type LucideIcon, Sparkles } from 'lucide-react'
import type { ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Badge, Icon } from '@/ui'

/** One plan of a few beside each other: its name, its price as the largest thing, what it includes, and its one button. */
export function PlanCard({ name, price, per, gives, mark, raised, children }: { name: string; price?: string; per?: string; gives: readonly [LucideIcon, string][]; /** "Current": the card is lifted off the page. */ mark?: string; /** It lies on a soft block, and not on the page. */ raised?: boolean; children?: ReactNode }) {
  return (
    <div role="group" aria-label={name} className={cn('flex min-w-0 flex-col gap-4 rounded-lg p-5', mark || raised ? 'bg-card shadow-panel' : 'bg-well')}>
      <div className="flex h-5 items-center justify-between gap-2">
        <h4 className="truncate text-base font-medium text-foreground">{name}</h4>
        {mark && <Badge tone="neutral">{mark}</Badge>}
      </div>
      {(price || per) && (
        <p className="flex flex-wrap items-baseline gap-x-1.5 text-sm text-muted-foreground">
          {price && <span className="text-xl font-semibold tracking-[-0.02em] text-foreground tabular-nums">{price}</span>}
          {per}
        </p>
      )}
      <ul className="flex flex-col gap-1.5 text-sm text-secondary">
        {gives.map(([icon, words]) => (
          <li key={words} className="flex gap-2">
            <Icon icon={icon} size={15} className="mt-0.5 shrink-0 text-icon" />
            {words}
          </li>
        ))}
      </ul>
      {children && <div className="mt-auto pt-1 [&>button]:w-full">{children}</div>}
    </div>
  )
}

/** What a plan includes, with a mark each. */
export const includes = (hours: number, aiUsd: string, per: string): [LucideIcon, string][] => [
  ...(hours > 0 ? [[Cloud, `${hours} cloud hours${per}`] as [LucideIcon, string]] : []),
  ...(aiUsd ? [[Sparkles, `${aiUsd} of AI${per}`] as [LucideIcon, string]] : []),
]
/** Cards beside each other while they have the room, under each other on a phone. */
export const PlanCards = ({ children }: { children: ReactNode }) => <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,13rem),1fr))] gap-3">{children}</div>
