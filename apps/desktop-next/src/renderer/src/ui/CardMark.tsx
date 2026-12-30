import { CreditCard } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'

// The marks of payment cards. Each is a trademark of its owner: see NOTICE. Imported from here, not from `ui`: they are no
// part of the first load.

const FILES = import.meta.glob<string>('./assets/cards/*.svg', { query: '?url&no-inline', import: 'default', eager: true })

/** A card's mark, on white in both themes as on the card itself. `of`: Stripe's name for the brand. It stands before the name, so it says nothing by itself. */
export function CardMark({ of, className }: { of?: string; className?: string }) {
  const src = of && FILES[`./assets/cards/${of}.svg`]
  return (
    <span aria-hidden className={cn('flex h-6.5 w-10 shrink-0 items-center justify-center rounded-xs shadow-raised', src ? 'bg-paper' : 'bg-control text-icon', className)}>
      {src ? <img src={src} alt="" draggable={false} className={cn('object-contain', of === 'amex' ? 'size-full rounded-xs object-cover' : 'max-h-4 max-w-7')} /> : <Icon icon={CreditCard} size={15} />}
    </span>
  )
}
