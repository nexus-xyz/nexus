import { LoaderCircle } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { Turning } from './Turning'

/** A turning loader in `working` (900 ms per turn). */
export function Spinner({ size = 16, className }: { size?: number; className?: string }) {
  return (
    <Turning className={cn('text-working', className)}>
      <Icon icon={LoaderCircle} size={size} />
    </Turning>
  )
}
