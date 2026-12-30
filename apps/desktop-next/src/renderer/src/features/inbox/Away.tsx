import { AlarmClock, Check } from 'lucide-react'
import { pageRow } from '@/features/settings'
import { cn } from '@/lib/cn'
import { wakeText } from '@/models/snooze'
import { now } from '@/services/core'
import { AgentMark, AnimatedList, Button, EmptyState } from '@/ui'
import { open, putBack, wake } from './act'
import type { Card } from './cards'

/** The cards that the person put away: until a time, or for good. */
export function Away({ cards, view }: { cards: readonly Card[]; view: 'later' | 'done' }) {
  if (cards.length === 0) return view === 'later' ? <EmptyState icon={AlarmClock} title="Nothing for later" /> : <EmptyState icon={Check} title="Nothing done this week" />
  return (
    <AnimatedList as="ul" className="animate-fade flex flex-col gap-px">
      {cards.map((card) => (
        <li key={card.session} className={cn(pageRow, 'group/item min-h-10')}>
          <AgentMark of={card.row.agent} />
          <button type="button" onClick={() => open(card)} className="min-w-0 flex-1 truncate py-1.5 text-left text-sm text-foreground">
            {card.row.title || 'Untitled session'}
          </button>
          <Button size="sm" variant="ghost" className="opacity-0 group-focus-within/item:opacity-100 group-hover/item:opacity-100 [@media(hover:none)]:opacity-100" onClick={() => (view === 'later' ? wake(card) : putBack(card))}>
            Put back
          </Button>
          {view === 'later' && <span className="shrink-0 text-xs text-faint tabular-nums">{wakeText(Date.parse(card.row.listing!.snoozedUntil!), now())}</span>}
        </li>
      ))}
    </AnimatedList>
  )
}
