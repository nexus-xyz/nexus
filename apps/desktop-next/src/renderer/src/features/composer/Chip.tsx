import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Icon, type IconType } from '@/ui'

/** A choice about the next message or session, in the tray under the message box. It opens a menu. */
export const Chip = forwardRef<HTMLButtonElement, ButtonHTMLAttributes<HTMLButtonElement> & { icon?: IconType; mark?: ReactNode; after?: ReactNode; /** In a narrow box only the icon stands: its words are a hint then. */ spare?: boolean }>(function Chip({ icon, mark, after, spare, children, className, ...rest }, ref) {
  return (
    <button
      ref={ref}
      type="button"
      title={spare && typeof children === 'string' ? children : undefined}
      className={cn('touch transition-state press flex h-7 max-w-60 min-w-0 shrink items-center gap-1.5 rounded-control px-2 text-sm text-muted-foreground hover:bg-hover hover:text-foreground active:bg-pressed disabled:opacity-50 data-[state=open]:bg-hover data-[state=open]:text-foreground', className)}
      {...rest}
    >
      {mark}
      {icon && <Icon icon={icon} size={15} className="text-icon" />}
      {/* New session has a place picker beside the project and branch, so it needs more room. */}
      <span className={cn('fade-end', spare && '@max-[420px]:sr-only @max-[600px]:in-[[data-strip]:has([data-place])]:sr-only')}>{children}</span>
      {after}
    </button>
  )
})
