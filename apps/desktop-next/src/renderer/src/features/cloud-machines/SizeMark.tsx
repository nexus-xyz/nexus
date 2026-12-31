import type { MachineSize } from '@shared/rest/cloud'
import { cn } from '@/lib/cn'
import { Tooltip } from '@/ui'
import { shapeOf, sizeName } from './sizes'

const BLOCKS: Record<string, number> = { small: 1, default: 2, large: 4, xlarge: 8 }

/** A machine drawn as blocks: each is 2 CPUs and 4 GB. Auto shows the ones it may add. `mini`: for a row, at most four in a line. */
export function Blocks({ size, mini }: { size: string; mini?: boolean }) {
  const auto = size === 'auto'
  const count = auto ? 4 : (BLOCKS[size] ?? 2)
  return (
    <span aria-hidden className={cn('flex items-center justify-center', mini ? 'max-w-5.5 flex-wrap gap-0.5' : 'gap-1')}>
      {Array.from({ length: count }, (_, at) => (
        <span key={at} className={cn('block', mini ? 'h-3 w-1 rounded-xs' : 'h-7 w-2.5 rounded-xs', auto && at > 1 ? 'border border-dashed border-icon' : 'bg-icon')} />
      ))}
    </span>
  )
}

/** How big a machine is, with the same blocks as its card under "Size". */
export function SizeMark({ size, sizes }: { size: string; sizes: readonly MachineSize[] }) {
  const shape = sizes.find((one) => one.id === size)
  const words = [sizeName(size), shape && shapeOf(shape)].filter(Boolean).join(', ')
  return (
    <Tooltip label={words}>
      <span role="img" aria-label={words} className="flex size-8 shrink-0 items-center justify-center rounded-sm bg-hover">
        <Blocks size={size} mini />
      </span>
    </Tooltip>
  )
}
