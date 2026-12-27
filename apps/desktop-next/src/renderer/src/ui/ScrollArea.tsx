import * as S from '@radix-ui/react-scroll-area'
import type { ComponentProps, ReactNode } from 'react'
import { cn } from '@/lib/cn'

// A scroll box with thin overlay scrollbars that show on hover. Plain `.scroll-y` is fine for most lists; use this
// where a native bar would shift layout.

/** `viewport` goes to the box that scrolls. */
export function ScrollArea({ children, className, viewport }: { children: ReactNode; className?: string; viewport?: ComponentProps<typeof S.Viewport> }) {
  return (
    <S.Root type="hover" className={cn('relative overflow-hidden', className)}>
      <S.Viewport {...viewport} className={cn('size-full', viewport?.className)}>
        {children}
      </S.Viewport>
      <S.Scrollbar orientation="vertical" className="flex w-2.5 touch-none p-0.5 select-none">
        <S.Thumb className="relative flex-1 rounded-full bg-[var(--scrollbar-thumb)] hover:bg-[var(--scrollbar-thumb-hover)]" />
      </S.Scrollbar>
    </S.Root>
  )
}
