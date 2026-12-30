import type { MachineSize } from '@shared/rest/cloud'
import { cn } from '@/lib/cn'
import { Tooltip } from '@/ui'
import { shapeOf, sizeName } from './sizes'

const LIT: Record<string, number> = { small: 1, default: 2, large: 3, xlarge: 4 }

/** How big a machine is, as bars: one for small, two for medium. */
export function SizeMark({ size, sizes }: { size: string; sizes: readonly MachineSize[] }) {
  const shape = sizes.find((one) => one.id === size)
  const words = [sizeName(size), shape && shapeOf(shape)].filter(Boolean).join(', ')
  return (
    <Tooltip label={words}>
      <span role="img" aria-label={words} className="flex size-8 shrink-0 items-end justify-center gap-0.5 rounded-sm bg-hover pb-2">
        {['h-1.5', 'h-2.5', 'h-3.5'].map((height, at) => (
          <span key={height} className={cn('block w-1 rounded-full', height, at < (LIT[size] ?? 2) ? 'bg-icon' : 'bg-track')} />
        ))}
      </span>
    </Tooltip>
  )
}
