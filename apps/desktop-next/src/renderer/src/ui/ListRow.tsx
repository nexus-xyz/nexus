import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from 'react'
import { cn } from '@/lib/cn'
import { Icon, type IconType } from './Icon'

// The row of the sidebar and of its lists. Icons stand in one column and words in the next, also without an icon: 8 px,
// 16 for the icon (it is 18, and 1 px goes over on each side), 8 px more. A row is a button; what is at its end goes in `trailing`.

/** Where the words of a row begin, for what has no icon. */
export const ROW_TEXT = 32

export interface ListRowProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'children'> {
  icon?: IconType
  /** A custom lead slot (status mark, avatar) instead of an icon. */
  lead?: ReactNode
  label: ReactNode
  trailing?: ReactNode
  selected?: boolean
  /** Left padding in px, for nested rows: ROW_TEXT, and 14 more a level. */
  indent?: number
  emphasis?: boolean
  /** One step behind the rows around it, and a little lower: a session under its project. */
  quiet?: boolean
}

export const ListRow = forwardRef<HTMLButtonElement, ListRowProps>(function ListRow({ icon, lead, label, trailing, selected, indent, emphasis, quiet, className, style, ...rest }, ref) {
  return (
    <button
      ref={ref}
      type="button"
      aria-current={selected || undefined}
      className={cn(
        'group/row transition-state flex w-full min-w-0 items-center rounded-control px-2 text-left text-row select-none hover:text-foreground active:bg-pressed disabled:opacity-50',
        quiet ? 'h-line gap-1.5' : 'h-row gap-2',
        selected ? 'bg-selected text-foreground' : cn('hover:bg-hover', emphasis ? 'text-foreground' : quiet ? 'text-muted-foreground' : 'text-secondary'),
        className,
      )}
      style={indent ? { paddingLeft: indent, ...style } : style}
      {...rest}
    >
      {lead ?? (icon && <Icon icon={icon} size={18} className="-mx-px text-icon" />)}
      <span className={cn('fade-end min-w-0 flex-1', emphasis && 'font-medium')}>{label}</span>
      {/* No room in the row: it keeps the words apart for what reads its text. */}
      {trailing ? ' ' : null}
      {trailing}
    </button>
  )
})

/** A section head above rows: 12 px `faint`. */
export function ListHead({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex h-7 items-center pr-0.5 pl-2 text-xs text-faint">
      <span className="flex-1">{children}</span>
      {action}
    </div>
  )
}
