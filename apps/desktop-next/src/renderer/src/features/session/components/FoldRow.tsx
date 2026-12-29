import { cn } from '@/lib/cn'
import { useCalm } from '@/lib/useCalm'
import { Swap } from '@/ui'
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
    <StepRow row={item.key.slice(item.key.indexOf(':') + 1)} fold open={item.open} onPress={() => setFold(session, item.key, !item.open)}>
      <Did label={item.label} marks={item.marks} />
      {item.facts && <span className={cn('ml-auto shrink-0 text-xs', item.failed ? 'text-destructive' : 'text-faint')}>{item.facts}</span>}
    </StepRow>
  )
}

/** A count stays this long at least, in ms, so that each one is seen while many quick steps come in. */
const LEAST = 250

/** What the steps did, behind the logos of the services they used. Only a number that changes moves, and all of it when the words do. */
function Did({ label, marks = '' }: { label: string; marks?: string }) {
  const [said, ...services] = useCalm([label, ...(marks ? marks.split('\n') : [])].join('\n'), LEAST).split('\n')
  const words = said!.replace(/\d+/g, '#') + services.join()
  return (
    <Swap of={words} line className="gap-2">
      {services.length > 0 && (
        <span className="flex shrink-0 gap-1">
          {services.map((service) => (
            <CallLogo key={service} service={service} />
          ))}
        </span>
      )}
      <span key={words} className="min-w-0 truncate">
        {said!.split(/(\d+)/).map((part, at) =>
          at % 2 ? (
            <Swap key={at} of={part} className="tabular-nums">
              {part}
            </Swap>
          ) : (
            part
          ),
        )}
      </span>
    </Swap>
  )
}
