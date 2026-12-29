import { cn } from '@/lib/cn'
import { setFold, showEarlier } from '../foldState'
import type { Item } from '../folds'
import { CallLogo } from './CallLogo'
import { StepRow } from './StepRow'

/** The line that heads a card or a fold of steps, and the one that brings back a long card's earlier steps. */
export function FoldRow({ session, item }: { session: string; item: Exclude<Item, { kind: 'row' | 'agents' }> }) {
  if (item.kind === 'earlier')
    return (
      <button type="button" onClick={() => showEarlier(session, item.card)} className="focus-ring flex h-7 items-center rounded-sm text-sm text-muted-foreground hover:text-foreground">
        Show {item.count} earlier {item.count === 1 ? 'step' : 'steps'}
      </button>
    )
  return (
    <StepRow open={item.open} onPress={() => setFold(session, item.key, !item.open)}>
      {item.marks && (
        <span className="flex shrink-0 gap-1">
          {item.marks.split('\n').map((service) => (
            <CallLogo key={service} service={service} />
          ))}
        </span>
      )}
      <span className="min-w-0 truncate">{item.label}</span>
      {item.facts && <span className={cn('ml-auto shrink-0 text-xs', item.failed ? 'text-destructive' : 'text-faint')}>{item.facts}</span>}
    </StepRow>
  )
}
